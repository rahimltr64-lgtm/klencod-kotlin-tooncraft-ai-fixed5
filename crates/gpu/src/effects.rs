//! Effects run on the GPU over a symbol frame's composite (see `tooncraft_engine::nested`): the
//! frame is composited as any other, then each of its effects is a pass from its texture into a
//! second one or back, the last into its own. They do the processor's sums on the same bytes, so
//! what they make is what the processor's effects make of the frame drawn, within a level.
//!
//! Adjustments works pixel by pixel. Pixelate works over the box round what the frame paints (its
//! cells are laid from that box), which two small passes find first, without reading anything
//! back: each row's painted span into a texture one pixel wide, then the box of the spans into one
//! of two pixels, which the pixelate's pass reads.
//!
//! A perspective or a warp draws the frame's picture through the processor's triangles, laid over
//! that same box (their corners are kept in fractions of it, and placed where the box is found to
//! be): each pixel taken from where its triangle's map says, mixed from the four pixels round
//! there as the processor mixes it.

use std::num::NonZeroU64;

use tooncraft_engine::effects::EffectKind;
use tooncraft_engine::effects::bend::{self, Tri};
use tooncraft_engine::effects::render::{self, FullWork};

use crate::{CANVAS_FORMAT, PARAMS_STRIDE, extent, pipeline, texture_entry, uniform_entry};

/// A pass's numbers, as the shader reads them.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Fx {
    a: [f32; 4],
    size: [f32; 4],
}

/// A corner of a triangle a bend draws the picture through: where it shows, in fractions of the
/// box round what is painted, and its triangle's map from there to where the picture is taken
/// from (across and down, in fractions of the box too: each `x · a + y · b + c`).
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct BendVertex {
    to: [f32; 2],
    across: [f32; 3],
    down: [f32; 3],
}

/// The triangles `tris` (laid over a box one by one) as the bend's pass draws them: back to front
/// as the processor lays them, each corner with its triangle's map; a triangle without an area,
/// or with a corner that isn't a number, left out.
fn bend_vertices(mut tris: Vec<Tri>) -> Vec<BendVertex> {
    tris.retain(|t| t.from.iter().chain(&t.to).all(|p| p.is_finite()));
    tris.sort_by(|a, b| b.depth.total_cmp(&a.depth));
    let mut out = Vec::with_capacity(tris.len() * 3);
    for t in &tris {
        let [t0, t1, t2] = t.to.map(|p| (f64::from(p.x), f64::from(p.y)));
        let [f0, f1, f2] = t.from.map(|p| (f64::from(p.x), f64::from(p.y)));
        let (ux, uy, vx, vy) = (t1.0 - t0.0, t1.1 - t0.1, t2.0 - t0.0, t2.1 - t0.1);
        let det = ux * vy - uy * vx;
        if !det.is_finite() || det.abs() < 1e-12 {
            continue;
        }
        // one of the picture's coordinates (`a0` at the first corner, `a1` and `a2` at the others)
        // as a sum over where the pixel shows
        let row = |a0: f64, a1: f64, a2: f64| {
            let (d1, d2) = (a1 - a0, a2 - a0);
            let a = (d1 * vy - d2 * uy) / det;
            let b = (d2 * ux - d1 * vx) / det;
            [a as f32, b as f32, (a0 - a * t0.0 - b * t0.1) as f32]
        };
        let (across, down) = (row(f0.0, f1.0, f2.0), row(f0.1, f1.1, f2.1));
        out.extend(t.to.map(|p| BendVertex { to: [p.x, p.y], across, down }));
    }
    out
}

/// An effect's pass, with its numbers (a bend's: its triangles' corners).
#[derive(Clone)]
enum Step {
    Pixelate([f32; 4]),
    Adjust([f32; 4]),
    Bend(Vec<BendVertex>),
}

/// The passes `effects` take, in order (an effect the GPU doesn't run is never laid out for it:
/// see `tooncraft_engine::nested::chain_runs_on_gpu`).
fn steps(effects: &[EffectKind]) -> Vec<Step> {
    const UNIT: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
    effects
        .iter()
        .filter_map(|kind| match kind {
            EffectKind::Pixelate { cell_size, pivot } => {
                Some(Step::Pixelate([(*cell_size).clamp(1, 1 << 20) as f32, pivot.x, pivot.y, 0.0]))
            }
            EffectKind::Adjustments { hue, saturation, brightness, contrast } => {
                Some(Step::Adjust([*hue, *saturation, *brightness, *contrast]))
            }
            EffectKind::Perspective(p) => Some(Step::Bend(bend_vertices(bend::perspective_tris(p, UNIT)))),
            EffectKind::Warp(warp) => Some(Step::Bend(bend_vertices(bend::warp_tris(warp, UNIT)))),
            _ => None,
        })
        .collect()
}

/// Textures the passes share grow in steps of this many pixels a side.
const GROW: u32 = 256;

/// The shared textures are let go of once no frame with effects was composited for this many
/// renders.
const KEPT_RENDERS: u64 = 120;

struct Tex {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
}

fn tex(device: &wgpu::Device, label: &str, (w, h): (u32, u32), copied_into: bool) -> Tex {
    let mut usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
    if copied_into {
        usage |= wgpu::TextureUsages::COPY_DST;
    }
    tex_of(device, label, (w, h), CANVAS_FORMAT, usage)
}

/// The format of the textures a picture worked on at full size goes through: sums kept as they
/// come out between passes (see `run_full`).
const WORK_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

fn tex_of(
    device: &wgpu::Device,
    label: &str,
    (w, h): (u32, u32),
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> Tex {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: extent(w.max(1), h.max(1)),
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    Tex { texture, view }
}

/// `have` if it is at least `w` × `h`, else a texture that is (and no smaller than `have` either
/// way).
fn at_least(
    device: &wgpu::Device,
    have: Option<Tex>,
    label: &str,
    (w, h): (u32, u32),
    format: wgpu::TextureFormat,
) -> Tex {
    let (hw, hh) = have.as_ref().map_or((0, 0), |t| (t.texture.width(), t.texture.height()));
    match have {
        Some(t) if hw >= w && hh >= h => t,
        _ => {
            // (what is laid in it is copied from, for the modes that read what is under them)
            let usage = wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC;
            tex_of(device, label, (w.max(hw), h.max(hh)), format, usage)
        }
    }
}

fn bytes_of(t: &Option<Tex>, each: u64) -> u64 {
    t.as_ref().map_or(0, |t| u64::from(t.texture.width()) * u64::from(t.texture.height()) * each)
}

/// The effects' pipelines on a device, and the textures their passes share.
pub(crate) struct EffectPasses {
    layout: wgpu::BindGroupLayout,
    rows: wgpu::RenderPipeline,
    bounds: wgpu::RenderPipeline,
    pixelate: wgpu::RenderPipeline,
    adjust: wgpu::RenderPipeline,
    /// A perspective's or a warp's triangles, each laid over those behind it.
    bend: wgpu::RenderPipeline,
    /// The passes of a picture worked on at full size (see `run_full`).
    shrink: wgpu::RenderPipeline,
    pixelate_map: wgpu::RenderPipeline,
    adjust_work: wgpu::RenderPipeline,
    average_x: wgpu::RenderPipeline,
    average_y: wgpu::RenderPipeline,
    /// What a group worked on at full size lays, drawn that large, and the two textures its
    /// passes go between.
    full: Option<Tex>,
    work: [Option<Tex>; 2],
    /// Every pass's numbers of a render, each in a slot of its own.
    params: wgpu::Buffer,
    capacity: u64,
    next: u64,
    /// The second texture passes draw into and from: at least as large as the frame worked on.
    scratch: Option<Tex>,
    /// Each row's painted span, a pixel wide and at least as tall as the frame.
    spans: Option<Tex>,
    /// The box round what is painted, in two pixels.
    corners: Tex,
    /// The render that last ran effects.
    used: u64,
}

impl EffectPasses {
    pub(crate) fn new(device: &wgpu::Device) -> EffectPasses {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("effects"),
            // (a bend's corners are placed by the box and the picture's size)
            entries: &[
                texture_entry(0),
                wgpu::BindGroupLayoutEntry { visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ..texture_entry(1) },
                uniform_entry(2, wgpu::ShaderStages::VERTEX_FRAGMENT, true, size_of::<Fx>() as u64),
            ],
        });
        let source = include_str!("shaders/effects.wgsl");
        let list = wgpu::PrimitiveTopology::TriangleList;
        let make = |label: &str, fs: &str| {
            pipeline(device, label, source, &layout, ("vs_full", fs), CANVAS_FORMAT, None, list)
        };
        let make_work =
            |label: &str, fs: &str| pipeline(device, label, source, &layout, ("vs_full", fs), WORK_FORMAT, None, list);
        EffectPasses {
            rows: make("effect rows", "fs_rows"),
            bounds: make("effect box", "fs_box"),
            pixelate: make("pixelate", "fs_pixelate"),
            adjust: make("adjustments", "fs_adjust"),
            bend: bend_pipeline(device, &layout, source),
            shrink: make_work("full shrink", "fs_shrink"),
            pixelate_map: make_work("full pixelate", "fs_pixelate_map"),
            adjust_work: make_work("full adjustments", "fs_adjust_work"),
            average_x: make_work("full average across", "fs_average_x"),
            average_y: make("full average down", "fs_average_y"),
            full: None,
            work: [None, None],
            layout,
            params: params(device, 16),
            capacity: 16,
            next: 0,
            scratch: None,
            spans: None,
            corners: tex_of(
                device,
                "effect box",
                (2, 1),
                CANVAS_FORMAT,
                wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC,
            ),
            used: 0,
        }
    }

    /// A render begins: its passes' numbers from the first slot, and the shared textures let go
    /// of when no frame has had effects for a while.
    pub(crate) fn begin(&mut self, renders: u64) {
        self.next = 0;
        if self.used + KEPT_RENDERS < renders {
            self.scratch = None;
            self.spans = None;
            self.full = None;
            self.work = [None, None];
        }
    }

    /// The bytes the shared textures take.
    pub(crate) fn bytes(&self) -> u64 {
        let work: u64 = self.work.iter().map(|t| bytes_of(t, 8)).sum();
        bytes_of(&self.scratch, 4) + bytes_of(&self.spans, 4) + bytes_of(&self.full, 4) + work
    }

    /// One pass through `pipeline` from `src` (with `bounds`) into `dst`, over `area` of it (its
    /// left, top, width and height; the rest cleared), with numbers `fx`.
    fn pass(
        &mut self,
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        encoder: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::RenderPipeline,
        (src, bounds, dst): (&wgpu::TextureView, &wgpu::TextureView, &wgpu::TextureView),
        fx: Fx,
        area: [u32; 4],
    ) {
        queue.write_buffer(&self.params, self.next * PARAMS_STRIDE, bytemuck::bytes_of(&fx));
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("effect"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(src) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(bounds) },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &self.params,
                        offset: 0,
                        size: NonZeroU64::new(size_of::<Fx>() as u64),
                    }),
                },
            ],
        });
        let [x, y, w, h] = area;
        let mut rp = crate::begin(encoder, "effect", dst, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT));
        rp.set_viewport(x as f32, y as f32, w as f32, h as f32, 0.0, 1.0);
        rp.set_scissor_rect(x, y, w, h);
        rp.set_pipeline(pipeline);
        rp.set_bind_group(0, &group, &[(self.next * PARAMS_STRIDE) as u32]);
        rp.draw(0..3, 0..1);
        self.next += 1;
    }

    /// Room for `slots` more passes' numbers.
    fn room(&mut self, device: &wgpu::Device, slots: u64) {
        if self.next + slots > self.capacity {
            // (the passes drawn so far keep the buffer they were given)
            self.capacity = (self.next + slots).next_power_of_two();
            self.params = params(device, self.capacity);
            self.next = 0;
        }
    }

    /// The box round what the picture in `view` (`w` × `h`) paints, in its pixels (none: nothing
    /// painted): found by two passes and read back, what is drawn so far sent to the GPU first.
    pub(crate) fn painted_box(
        &mut self,
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        (w, h): (u32, u32),
        renders: u64,
    ) -> Result<Option<[i32; 4]>, String> {
        self.used = renders;
        self.room(device, 2);
        if self.spans.as_ref().is_none_or(|t| t.texture.height() < h) {
            self.spans = Some(tex(device, "effect rows", (1, h.div_ceil(GROW) * GROW), false));
        }
        let (Some(spans), corners) = (self.spans.as_ref().map(|t| t.view.clone()), self.corners.view.clone()) else {
            return Err("no texture for the rows".into());
        };
        let fx = Fx { a: [0.0; 4], size: [w as f32, h as f32, 0.0, 0.0] };
        let rows = self.rows.clone();
        self.pass((device, queue), encoder, &rows, (view, &corners, &spans), fx, [0, 0, 1, h]);
        let bounds = self.bounds.clone();
        self.pass((device, queue), encoder, &bounds, (&spans, &spans, &corners), fx, [0, 0, 2, 1]);
        crate::submit_so_far(device, queue, encoder);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("effect box"),
            size: u64::from(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut copy = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("effect box") });
        copy.copy_texture_to_buffer(
            self.corners.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT),
                    rows_per_image: Some(1),
                },
            },
            extent(2, 1),
        );
        let done = queue.submit([copy.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        crate::wait_for(device, done, crate::WAIT_LONGEST, || false)?;
        rx.recv_timeout(crate::WAIT_LONGEST).map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
        let read = buffer.slice(..8).get_mapped_range().map_err(|e| e.to_string())?;
        let two = |i: usize| {
            i32::from(read.get(i).copied().unwrap_or(0)) | (i32::from(read.get(i + 1).copied().unwrap_or(0)) << 8)
        };
        let found = [two(0), two(2), two(4), two(6)];
        drop(read);
        buffer.unmap();
        Ok((found[2] > found[0] && found[3] > found[1]).then_some(found))
    }

    /// The texture a group worked on at full size is drawn in made at least `size` big.
    pub(crate) fn full_target(&mut self, device: &wgpu::Device, size: (u32, u32)) {
        self.full = Some(at_least(device, self.full.take(), "effect full", size, CANVAS_FORMAT));
    }

    /// That texture (see [`EffectPasses::full_target`]).
    pub(crate) fn full(&self) -> Option<(&wgpu::Texture, &wgpu::TextureView)> {
        self.full.as_ref().map(|t| (&t.texture, &t.view))
    }

    /// Runs `effects` over a group's picture drawn at full size (in the texture [`full_target`]
    /// gave, as `work` sizes it) with the processor's sums: made that little smaller, each effect
    /// over it there, and the result averaged back into `dst`, the group's own picture, whose
    /// top left corner lies at `corner` of the layer's pixels.
    ///
    /// [`full_target`]: EffectPasses::full_target
    pub(crate) fn run_full(
        &mut self,
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        encoder: &mut wgpu::CommandEncoder,
        work: &FullWork,
        effects: &[EffectKind],
        (dst, corner): (&wgpu::TextureView, (i32, i32)),
        renders: u64,
    ) {
        self.used = renders;
        self.room(device, effects.len() as u64 + 3);
        let (w, h) = work.size;
        let placed = (work.placed.width(), work.placed.height());
        for slot in &mut self.work {
            *slot = Some(at_least(device, slot.take(), "effect work", (w.max(placed.0), h), WORK_FORMAT));
        }
        let [Some(a), Some(b)] = self.work.each_ref().map(|t| t.as_ref().map(|t| t.view.clone())) else { return };
        let Some(full) = self.full.as_ref().map(|t| t.view.clone()) else { return };
        let views = [a, b];
        let corners = self.corners.view.clone();
        let ends = (device, queue);
        let (mut at, whole) = (0, [0, 0, w, h]);
        let view = |i: usize| views.get(i % 2).unwrap_or(&corners);
        let fx = Fx {
            a: [work.drawn.0 as f32 / w as f32, work.drawn.1 as f32 / h as f32, 0.0, 0.0],
            size: [work.drawn.0 as f32, work.drawn.1 as f32, 0.0, 0.0],
        };
        let shrink = self.shrink.clone();
        self.pass(ends, encoder, &shrink, (&full, &corners, view(at)), fx, whole);
        for kind in effects {
            let size = [w as f32, h as f32, 0.0, 0.0];
            match kind {
                EffectKind::Pixelate { cell_size, pivot } => {
                    let cell = *cell_size as f32 * work.scale;
                    let Some((cols, rows)) = render::pixelate_maps((w as usize, h as usize), cell, *pivot) else {
                        continue;
                    };
                    let maps = self.maps(ends, &cols, &rows);
                    let pipeline = self.pixelate_map.clone();
                    self.pass(
                        ends,
                        encoder,
                        &pipeline,
                        (view(at), &maps, view(at + 1)),
                        Fx { a: [0.0; 4], size },
                        whole,
                    );
                }
                EffectKind::Adjustments { hue, saturation, brightness, contrast } => {
                    let a = [*hue, *saturation, *brightness, *contrast];
                    let pipeline = self.adjust_work.clone();
                    self.pass(ends, encoder, &pipeline, (view(at), &corners, view(at + 1)), Fx { a, size }, whole);
                }
                _ => continue,
            }
            at += 1;
        }
        let across = Fx { a: [work.scale, w as f32, 0.0, 0.0], size: [0.0; 4] };
        let pipeline = self.average_x.clone();
        self.pass(ends, encoder, &pipeline, (view(at), &corners, view(at + 1)), across, [0, 0, placed.0, h]);
        let (dx, dy) = ((work.placed.x0 - corner.0).max(0) as u32, (work.placed.y0 - corner.1).max(0) as u32);
        let down = Fx { a: [work.scale, h as f32, 0.0, 0.0], size: [0.0, 0.0, dx as f32, dy as f32] };
        let pipeline = self.average_y.clone();
        self.pass(ends, encoder, &pipeline, (view(at + 1), &corners, dst), down, [dx, dy, placed.0, placed.1]);
    }

    /// A texture of the pixels each column (`cols`, its first row) and each row (`rows`, its
    /// second) shows under a pixelate, each a whole number in two bytes.
    fn maps(
        &self,
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        cols: &[usize],
        rows: &[usize],
    ) -> wgpu::TextureView {
        let n = cols.len().max(rows.len()).max(1);
        let mut bytes = vec![0u8; n * 2 * 4];
        for (line, map) in bytes.chunks_mut(n * 4).zip([cols, rows]) {
            for (px, v) in line.chunks_mut(4).zip(map) {
                if let Some(two) = px.get_mut(..2) {
                    two.copy_from_slice(&[(v & 255) as u8, ((v >> 8) & 255) as u8]);
                }
            }
        }
        let usage = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST;
        let t = tex_of(device, "pixelate maps", (n as u32, 2), CANVAS_FORMAT, usage);
        queue.write_texture(
            t.texture.as_image_copy(),
            &bytes,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(n as u32 * 4), rows_per_image: Some(2) },
            extent(n as u32, 2),
        );
        t.view
    }

    /// The shared textures made large enough for a frame `w` × `h`, and room for `slots` more
    /// passes' numbers.
    fn ready(&mut self, device: &wgpu::Device, (w, h): (u32, u32), slots: u64) {
        let most = device.limits().max_texture_dimension_2d;
        let grown = |v: u32| (v.div_ceil(GROW) * GROW).min(most).max(v);
        let (sw, sh) = self.scratch.as_ref().map_or((0, 0), |t| (t.texture.width(), t.texture.height()));
        if sw < w || sh < h {
            self.scratch = Some(tex(device, "effect scratch", (grown(w).max(sw), grown(h).max(sh)), true));
        }
        if self.spans.as_ref().is_none_or(|t| t.texture.height() < h) {
            self.spans = Some(tex(device, "effect rows", (1, grown(h)), false));
        }
        if self.next + slots > self.capacity {
            // (the passes drawn so far keep the buffer they were given)
            self.capacity = (self.next + slots).next_power_of_two();
            self.params = params(device, self.capacity);
            self.next = 0;
        }
    }

    /// Runs `effects` over the frame composited in `texture` (`view` its view), in place; `renders`
    /// the render's number.
    pub(crate) fn run(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        (texture, view): (&wgpu::Texture, &wgpu::TextureView),
        effects: &[EffectKind],
        renders: u64,
    ) {
        let steps = steps(effects);
        if steps.is_empty() {
            return;
        }
        let (w, h) = (texture.width(), texture.height());
        self.used = renders;
        self.ready(device, (w, h), steps.len() as u64 + 2);
        let (Some(scratch), Some(spans)) = (self.scratch.as_ref(), self.spans.as_ref()) else { return };
        let size = [w as f32, h as f32, 0.0, 0.0];
        let mut next = self.next;
        let mut pass = |encoder: &mut wgpu::CommandEncoder,
                        pipeline: &wgpu::RenderPipeline,
                        (src, bounds, dst): (&wgpu::TextureView, &wgpu::TextureView, &wgpu::TextureView),
                        (a, corners): ([f32; 4], Option<&[BendVertex]>),
                        (pw, ph): (u32, u32)| {
            queue.write_buffer(&self.params, next * PARAMS_STRIDE, bytemuck::bytes_of(&Fx { a, size }));
            // a bend's corners, in a buffer of their own (none where it has no triangle to draw)
            let corners = corners.map(|c| {
                (!c.is_empty()).then(|| {
                    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("bend"),
                        size: size_of_val(c) as u64,
                        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    });
                    queue.write_buffer(&buffer, 0, bytemuck::cast_slice(c));
                    (buffer, c.len() as u32)
                })
            });
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("effect"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(src) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(bounds) },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: &self.params,
                            offset: 0,
                            size: NonZeroU64::new(size_of::<Fx>() as u64),
                        }),
                    },
                ],
            });
            let mut rp = crate::begin(encoder, "effect", dst, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT));
            rp.set_viewport(0.0, 0.0, pw as f32, ph as f32, 0.0, 1.0);
            rp.set_scissor_rect(0, 0, pw, ph);
            rp.set_pipeline(pipeline);
            rp.set_bind_group(0, &group, &[(next * PARAMS_STRIDE) as u32]);
            match &corners {
                Some(Some((buffer, n))) => {
                    rp.set_vertex_buffer(0, buffer.slice(..));
                    rp.draw(0..*n, 0..1);
                }
                // (a bend without a triangle: nothing shows, as the processor draws nothing)
                Some(None) => {}
                None => rp.draw(0..3, 0..1),
            }
            next += 1;
        };
        // the box round what the frame paints, for the effects laid from it
        if steps.iter().any(|s| matches!(s, Step::Pixelate(_) | Step::Bend(_))) {
            pass(encoder, &self.rows, (view, &self.corners.view, &spans.view), ([0.0; 4], None), (1, h));
            pass(encoder, &self.bounds, (&spans.view, &spans.view, &self.corners.view), ([0.0; 4], None), (2, 1));
        }
        // each effect from one texture into the other, the last into the frame's own: an odd
        // count starts from a copy of it
        let mut from_scratch = steps.len() % 2 == 1;
        if from_scratch {
            encoder.copy_texture_to_texture(texture.as_image_copy(), scratch.texture.as_image_copy(), extent(w, h));
        }
        for step in &steps {
            let (src, dst) = if from_scratch { (&scratch.view, view) } else { (view, &scratch.view) };
            let (pipeline, numbers) = match step {
                Step::Pixelate(a) => (&self.pixelate, (*a, None)),
                Step::Adjust(a) => (&self.adjust, (*a, None)),
                Step::Bend(corners) => (&self.bend, ([0.0; 4], Some(corners.as_slice()))),
            };
            pass(encoder, pipeline, (src, &self.corners.view, dst), numbers, (w, h));
            from_scratch = !from_scratch;
        }
        self.next = next;
    }
}

/// The pipeline laying a bend's triangles (see [`BendVertex`]) into a frame's picture, each over
/// those laid before it.
fn bend_pipeline(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, source: &str) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("bend"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("bend"),
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("bend"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_bend"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<BendVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x3, 2 => Float32x3],
            })],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_bend"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: CANVAS_FORMAT,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn params(device: &wgpu::Device, capacity: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("effect params"),
        size: PARAMS_STRIDE * capacity.max(1),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}
