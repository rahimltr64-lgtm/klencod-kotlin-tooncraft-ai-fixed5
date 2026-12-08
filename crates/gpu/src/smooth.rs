//! The export's smoothing on the GPU: a frame's passes (each a whole frame laid out, see
//! `tooncraft_engine::export::render::smoothing_layout`) composited as symbol frames are, with the
//! processor's sums, each added to running sums of bytes, then the sums' nearest whole share of
//! the passes taken and read back: the processor's drawings averaged, within a level.

use std::num::NonZeroU64;
use std::sync::Arc;

use tooncraft_engine::brush::BlendMode;
use tooncraft_engine::layered::Layered;
use tooncraft_engine::nested::Nested;
use tooncraft_engine::raster::Raster;

use crate::{
    CANVAS_FORMAT, Frame, FrameLayer, Renderer, UNMOVED, WAIT_SLICE, extent, pipeline, uniform_entry, wait_for,
};

/// The sums' format: whole numbers a channel (33 passes of 255 fit many times over).
const SUMS_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Uint;
/// The average's format: bytes, read back as they are.
const MEAN_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Uint;

/// The longest a frame's smoothing is waited for before it is given up on (the processor draws it).
const LONGEST: std::time::Duration = std::time::Duration::from_secs(20);

/// How many passes may be sent ahead of the GPU's drawing (each holds a frame's composite until
/// it is drawn).
const AHEAD: usize = 2;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct SmoothParams {
    offset: [i32; 2],
    first: u32,
    count: u32,
}

/// What smooths frames on a device: its own renderer (the passes' pictures' textures and their
/// groups' composites kept between frames, within its budgets) and the averaging passes.
pub struct Smoother {
    renderer: Renderer,
    layout: wgpu::BindGroupLayout,
    add: wgpu::RenderPipeline,
    mean: wgpu::RenderPipeline,
    /// A pixel standing in for a pass where the averaging reads none.
    none: wgpu::TextureView,
}

impl std::fmt::Debug for Smoother {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Smoother")
    }
}

impl Smoother {
    pub fn new(device: &wgpu::Device) -> Smoother {
        let texture = |binding, sample_type| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type,
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("smooth"),
            entries: &[
                texture(0, wgpu::TextureSampleType::Float { filterable: false }),
                texture(1, wgpu::TextureSampleType::Uint),
                uniform_entry(2, wgpu::ShaderStages::FRAGMENT, false, size_of::<SmoothParams>() as u64),
            ],
        });
        let list = wgpu::PrimitiveTopology::TriangleList;
        let source = include_str!("shaders/smooth.wgsl");
        let add = pipeline(device, "smooth add", source, &layout, ("vs_full", "fs_add"), SUMS_FORMAT, None, list);
        let mean = pipeline(device, "smooth mean", source, &layout, ("vs_full", "fs_mean"), MEAN_FORMAT, None, list);
        let none = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("smoothing none"),
                size: extent(1, 1),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: CANVAS_FORMAT,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default());
        Smoother { renderer: Renderer::new(device, CANVAS_FORMAT), layout, add, mean, none }
    }

    /// Whether frames `size` pixels can be smoothed on `device` (each pass and the sums are
    /// textures of that size).
    pub fn fits(device: &wgpu::Device, size: (u32, u32)) -> bool {
        let most = device.limits().max_texture_dimension_2d;
        size.0 >= 1 && size.1 >= 1 && size.0 <= most && size.1 <= most
    }

    /// The pictures' textures and the groups' composites kept between frames are kept within these
    /// (see [`Renderer::set_layer_budget`], [`Renderer::set_nested_budget`]).
    pub fn set_budgets(&mut self, layers: u64, frames: u64) {
        self.renderer.set_layer_budget(layers);
        self.renderer.set_nested_budget(frames);
    }

    /// The `count` frames `pass` gives (each a whole frame `size` pixels laid out, asked for in
    /// turn as the GPU takes them) composited, averaged and read back: premultiplied RGBA rows, top
    /// first. `lost` says whether the device was lost while it is waited for. Anything the GPU
    /// refuses or runs out of memory for fails it.
    pub fn smoothed(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        count: usize,
        size: (u32, u32),
        pass: impl FnMut(usize) -> Arc<Nested>,
        lost: impl Fn() -> bool,
    ) -> Result<Vec<u8>, String> {
        if count == 0 || !Smoother::fits(device, size) {
            return Err("nothing the GPU can smooth".into());
        }
        let refused = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let short = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let mut keys = Vec::new();
        let made = self.smooth(device, queue, count, size, pass, &mut keys, &lost);
        let short = pollster::block_on(short.pop());
        let refused = pollster::block_on(refused.pop());
        // the passes' own composites go (their groups' are kept for the frames after)
        for key in keys {
            self.renderer.nested.remove(&key);
        }
        match (short, refused) {
            (Some(e), _) => Err(format!("the GPU ran out of memory: {e}")),
            (None, Some(e)) => Err(format!("the GPU refused it: {e}")),
            (None, None) => made,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn smooth(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        count: usize,
        (w, h): (u32, u32),
        mut next: impl FnMut(usize) -> Arc<Nested>,
        keys: &mut Vec<u64>,
        lost: &impl Fn() -> bool,
    ) -> Result<Vec<u8>, String> {
        let target = |label, format| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: extent(w, h),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            })
        };
        let sums = [target("smoothing sums", SUMS_FORMAT), target("smoothing sums", SUMS_FORMAT)];
        let [even, odd] = sums.each_ref().map(|t| t.create_view(&wgpu::TextureViewDescriptor::default()));
        let mean = target("smoothing mean", MEAN_FORMAT);
        let mean_view = mean.create_view(&wgpu::TextureViewDescriptor::default());
        // each pass's parameters (and the average's) at its own aligned place in one buffer
        let step = u64::from(device.limits().min_uniform_buffer_offset_alignment).max(size_of::<SmoothParams>() as u64);
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("smooth"),
            size: step * (count as u64 + 1),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let binds = |pass: &wgpu::TextureView, sums: &wgpu::TextureView, at: u64| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("smooth"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(pass) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(sums) },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: &params,
                            offset: at,
                            size: NonZeroU64::new(size_of::<SmoothParams>() as u64),
                        }),
                    },
                ],
            })
        };
        let n = u32::try_from(count).unwrap_or(u32::MAX);
        let blank = Raster::new(1, 1);
        let mut sent: Vec<wgpu::SubmissionIndex> = Vec::new();
        let mut last = &even;
        for k in 0..count {
            // (a pass's composite held until it is drawn: only a few sent ahead of the drawing)
            if let Some(done) = k.checked_sub(AHEAD).and_then(|i| sent.get(i)) {
                wait_for(device, done.clone(), LONGEST, lost)?;
            }
            let pass = next(k);
            keys.push(pass.key);
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("smooth") });
            // the pass composited as a symbol's frame is (its pictures sent, its groups laid)
            self.renderer.renders += 1;
            let frame = Frame {
                canvas: (w, h),
                paper: None,
                paper_infinite: false,
                layers: vec![Layered::One(FrameLayer {
                    id: pass.key,
                    pixels: &blank,
                    opacity: 1.0,
                    tint: None,
                    transform: UNMOVED,
                    nearest: false,
                    blend: BlendMode::Normal,
                    nested: Some(&pass),
                })],
                selection: None,
                revision: 0,
            };
            let (corners, _) = self.renderer.compose_nested(device, queue, &mut encoder, &frame);
            let (Some(corner), Some(tex)) = (corners.get(&pass.key), self.renderer.nested.get(&pass.key)) else {
                return Err("a smoothing pass wasn't composited".into());
            };
            let p = SmoothParams { offset: [corner[0] as i32, corner[1] as i32], first: u32::from(k == 0), count: n };
            let at = step * k as u64;
            queue.write_buffer(&params, at, bytemuck::bytes_of(&p));
            // read from one of the sums, added into the other (the first pass reads none)
            let (from, into) = if k % 2 == 0 { (&odd, &even) } else { (&even, &odd) };
            full_pass(&mut encoder, into, &self.add, &binds(&tex.view, from, at));
            sent.push(queue.submit([encoder.finish()]));
            self.renderer.nested.remove(&pass.key);
            last = into;
        }
        // the average, from the last sums, read back (rows padded to the copy's alignment)
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("smooth") });
        let at = step * count as u64;
        let p = SmoothParams { offset: [0, 0], first: 0, count: n };
        queue.write_buffer(&params, at, bytemuck::bytes_of(&p));
        full_pass(&mut encoder, &mean_view, &self.mean, &binds(&self.none, last, at));
        let row = w * 4;
        let padded = row.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("smoothing readback"),
            size: u64::from(padded) * u64::from(h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            mean.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(padded), rows_per_image: Some(h) },
            },
            extent(w, h),
        );
        let done = queue.submit([encoder.finish()]);
        let slice = readback.slice(..);
        let (tell, told) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tell.send(r);
        });
        wait_for(device, done, LONGEST, lost)?;
        match told.recv_timeout(WAIT_SLICE) {
            Ok(Ok(())) => {}
            Ok(Err(e)) => return Err(format!("the smoothed frame couldn't be read back: {e}")),
            Err(_) => return Err("the smoothed frame wasn't read back".into()),
        }
        let mut out = Vec::with_capacity(row as usize * h as usize);
        {
            let mapped = slice.get_mapped_range().map_err(|e| e.to_string())?;
            for line in mapped.chunks(padded as usize).take(h as usize) {
                out.extend_from_slice(line.get(..row as usize).unwrap_or_default());
            }
        }
        readback.unmap();
        if out.len() != row as usize * h as usize {
            return Err("the smoothed frame came back short".into());
        }
        Ok(out)
    }
}

/// A pass drawing a triangle over all of `target` with `pipeline` and `binds`.
fn full_pass(
    encoder: &mut wgpu::CommandEncoder,
    target: &wgpu::TextureView,
    pipeline: &wgpu::RenderPipeline,
    binds: &wgpu::BindGroup,
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("smooth"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, binds, &[]);
    pass.draw(0..3, 0..1);
}
