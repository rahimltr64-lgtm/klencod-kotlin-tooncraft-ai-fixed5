//! The effects' Gaussian blur (the Gaussian Blur effect's and the drop shadow's) on the GPU the
//! canvas draws with: the picture sent once, each Gaussian run across its rows then down its
//! columns as often as asked (the edge pixels repeated past its edges, each output the sum from
//! zero in the weights' order, as the processor sums it), then read back. A picture larger than the
//! device takes in one buffer, or a device without compute, is left to the processor.

use std::num::NonZeroU64;

use crate::{Gpu, WAIT_LONGEST, wait_for};

/// One pass's numbers, as the shader reads them.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Pass {
    width: u32,
    height: u32,
    reach: u32,
    across: u32,
}

/// The blur's pipeline on a device.
pub struct Blur {
    gpu: Gpu,
    pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
}

/// Pixels a row of a dispatch's workgroup takes.
const GROUP: u32 = 64;

impl Blur {
    /// The pipeline on `gpu`; none when its device has no compute shaders.
    pub fn new(gpu: &Gpu) -> Option<Blur> {
        let flags = gpu.adapter.get_downlevel_capabilities().flags;
        if !flags.contains(wgpu::DownlevelFlags::COMPUTE_SHADERS) {
            return None;
        }
        let device = &gpu.device;
        let storage = |binding: u32, read_only: bool| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("blur"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: NonZeroU64::new(size_of::<Pass>() as u64),
                    },
                    count: None,
                },
                storage(1, true),
                storage(2, true),
                storage(3, false),
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("blur"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/blur.wgsl").into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("blur"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("blur"),
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: Some("blur"),
            compilation_options: Default::default(),
            cache: None,
        });
        Some(Blur { gpu: gpu.clone(), pipeline, layout })
    }

    /// Whether a picture `w` × `h` fits the device's buffers.
    pub fn fits(&self, w: usize, h: usize) -> bool {
        let limits = self.gpu.device.limits();
        let bytes = (w as u64).saturating_mul(h as u64).saturating_mul(16);
        w > 0
            && h > 0
            && h <= limits.max_compute_workgroups_per_dimension as usize
            && w.div_ceil(GROUP as usize) <= limits.max_compute_workgroups_per_dimension as usize
            && bytes <= limits.max_storage_buffer_binding_size
            && bytes <= limits.max_buffer_size
    }

    /// `px` (`w` × `h` premultiplied RGBA, row by row) blurred `times` times by the Gaussian of
    /// `weights` (an odd count, reaching half of them less one each way), in place.
    pub fn run(&self, px: &mut [[f32; 4]], (w, h): (usize, usize), weights: &[f32], times: u32) -> Result<(), String> {
        if px.len() != w * h || !self.fits(w, h) {
            return Err(format!("a {w} × {h} picture doesn't fit the GPU's buffers"));
        }
        if weights.is_empty() || weights.len().is_multiple_of(2) || times == 0 {
            return Ok(());
        }
        let device = &self.gpu.device;
        let bytes: &[u8] = bytemuck::cast_slice(px);
        let size = bytes.len() as u64;
        let usage = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST;
        let a = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("blur a"),
            size,
            usage,
            mapped_at_creation: false,
        });
        let b = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("blur b"),
            size,
            usage,
            mapped_at_creation: false,
        });
        self.gpu.queue.write_buffer(&a, 0, bytes);
        let taps = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("blur weights"),
            size: (weights.len() * 4) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.gpu.queue.write_buffer(&taps, 0, bytemuck::cast_slice(weights));
        let reach = (weights.len() / 2) as u32;
        let pass = |across: u32| {
            let p = Pass { width: w as u32, height: h as u32, reach, across };
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("blur pass"),
                size: size_of::<Pass>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.gpu.queue.write_buffer(&buffer, 0, bytemuck::bytes_of(&p));
            buffer
        };
        let (across, down) = (pass(1), pass(0));
        let group = |params: &wgpu::Buffer, from: &wgpu::Buffer, to: &wgpu::Buffer| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("blur"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: params.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: taps.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 2, resource: from.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 3, resource: to.as_entire_binding() },
                ],
            })
        };
        // across from a into b, then down from b back into a
        let (rows, columns) = (group(&across, &a, &b), group(&down, &b, &a));
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("blur readback"),
            size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("blur") });
        {
            let mut cp = encoder
                .begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("blur"), timestamp_writes: None });
            cp.set_pipeline(&self.pipeline);
            for _ in 0..times {
                for g in [&rows, &columns] {
                    cp.set_bind_group(0, g, &[]);
                    cp.dispatch_workgroups((w as u32).div_ceil(GROUP), h as u32, 1);
                }
            }
        }
        encoder.copy_buffer_to_buffer(&a, 0, &readback, 0, size);
        let done = self.gpu.queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        readback.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        let watch = self.gpu.watch.clone();
        wait_for(device, done, WAIT_LONGEST, move || watch.is_lost())?;
        rx.recv_timeout(crate::WAIT_SLICE).map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
        let view = readback.slice(..).get_mapped_range().map_err(|e| e.to_string())?;
        let out: &mut [u8] = bytemuck::cast_slice_mut(px);
        out.copy_from_slice(&view);
        drop(view);
        readback.unmap();
        Ok(())
    }
}
