//! Brush stamps laid on the GPU the canvas draws with: a batch of a stroke's stamps (see
//! `tooncraft_engine::paint::StampJob`) laid on its tiles' coverage masks, one invocation a pixel
//! taking the stamps that reach its tile in their order, the processor's steps in the same order
//! (the masks within a level of the processor's). The masks are sent, laid on and read back; the
//! brush's pictures are sent once and kept while the brush draws with them, and the batches'
//! buffers are kept and reused (made larger as a batch needs: a pen sends one a sample). A device
//! without compute shaders, or a batch past its buffers, is left to the processor.

use std::num::NonZeroU64;

use std::sync::{Mutex, PoisonError};
use tooncraft_engine::paint::{STAMP_WORDS, StampJob};
use tooncraft_engine::raster::TILE;

use crate::{Gpu, WAIT_LONGEST, wait_for};

/// The look's words the shader reads (the job's eight, then the tile count and padding).
const LOOK_WORDS: usize = 12;

/// The stamps' pipeline on a device.
pub struct Stamps {
    gpu: Gpu,
    pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
    /// The brush pictures last sent and the buffers kept for the batches.
    kept: Mutex<Kept>,
}

/// What a [`Stamps`] keeps between batches: the brush pictures last sent (where they were, how
/// long) and their buffers, each part of a batch's buffer by its name, and whether the batch at
/// hand made one.
#[derive(Default)]
struct Kept {
    sent: Option<Sent>,
    buffers: Vec<(&'static str, wgpu::Buffer)>,
    made: bool,
}

/// Buffer `b` bound at `binding`.
fn entry(binding: u32, b: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry { binding, resource: b.as_entire_binding() }
}

/// The shape and grain pictures as sent.
struct Sent {
    picture: (usize, usize),
    grain: (usize, usize),
    picture_buffer: wgpu::Buffer,
    grain_buffer: wgpu::Buffer,
}

impl Stamps {
    /// The pipeline on `gpu`; none when its device has no compute shaders.
    pub fn new(gpu: &Gpu) -> Option<Stamps> {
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
            label: Some("stamps"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: NonZeroU64::new((LOOK_WORDS * 4) as u64),
                    },
                    count: None,
                },
                storage(1, true),
                storage(2, true),
                storage(3, true),
                storage(4, true),
                storage(5, false),
                storage(6, true),
                storage(7, true),
                storage(8, true),
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("stamps"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/stamps.wgsl").into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("stamps"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("stamps"),
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: Some("lay"),
            compilation_options: Default::default(),
            cache: None,
        });
        Some(Stamps { gpu: gpu.clone(), pipeline, layout, kept: Mutex::new(Kept::default()) })
    }

    /// A buffer of `bytes` (padded to whole words, one at least).
    fn bytes_buffer(&self, label: &str, bytes: &[u8], usage: wgpu::BufferUsages) -> wgpu::Buffer {
        let size = (bytes.len().div_ceil(4).max(1) * 4) as u64;
        let buffer = self.gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size,
            usage: usage | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let whole = bytes.len() / 4 * 4;
        if whole > 0 {
            self.gpu.queue.write_buffer(&buffer, 0, bytes.get(..whole).unwrap_or_default());
        }
        let rest = bytes.get(whole..).unwrap_or_default();
        if !rest.is_empty() || bytes.is_empty() {
            let mut last = [0u8; 4];
            last.get_mut(..rest.len()).unwrap_or_default().copy_from_slice(rest);
            self.gpu.queue.write_buffer(&buffer, whole as u64, &last);
        }
        buffer
    }

    /// The kept buffer `name` holding at least `len` bytes (made, or made again larger, as needed:
    /// to the next power of two, 4 KB at least), with `bytes` written at its start (padded to whole
    /// words).
    fn kept_buffer(
        &self,
        kept: &mut Kept,
        name: &'static str,
        len: usize,
        bytes: Option<&[u8]>,
        usage: wgpu::BufferUsages,
    ) -> wgpu::Buffer {
        let want = len.div_ceil(4).max(1) as u64 * 4;
        let usage = usage | wgpu::BufferUsages::COPY_DST;
        let found = kept.buffers.iter().find(|(n, b)| *n == name && b.size() >= want).map(|(_, b)| b.clone());
        let buffer = found.unwrap_or_else(|| {
            kept.made = true;
            let size = want.next_power_of_two().max(4096);
            let b = self.gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(name),
                size,
                usage,
                mapped_at_creation: false,
            });
            kept.buffers.retain(|(n, _)| *n != name);
            kept.buffers.push((name, b.clone()));
            b
        });
        if let Some(bytes) = bytes {
            let whole = bytes.len() / 4 * 4;
            if whole > 0 {
                self.gpu.queue.write_buffer(&buffer, 0, bytes.get(..whole).unwrap_or_default());
            }
            let rest = bytes.get(whole..).unwrap_or_default();
            if !rest.is_empty() {
                let mut last = [0u8; 4];
                last.get_mut(..rest.len()).unwrap_or_default().copy_from_slice(rest);
                self.gpu.queue.write_buffer(&buffer, whole as u64, &last);
            }
        }
        buffer
    }

    /// Lays `job`'s stamps on its masks in place.
    pub fn run(&self, job: &mut StampJob) -> Result<(), String> {
        let tiles = job.origins.len();
        let len = (TILE * TILE) as usize;
        if tiles == 0 {
            return Ok(());
        }
        if job.lists.len() != tiles || job.masks.len() != tiles * len || !job.stamps.len().is_multiple_of(STAMP_WORDS) {
            return Err("a batch of stamps that doesn't hold together".to_owned());
        }
        let device = &self.gpu.device;
        let limits = device.limits();
        let mask_bytes = (job.masks.len() * 4) as u64;
        let biggest = [
            mask_bytes,
            (job.stamps.len() * 4) as u64,
            job.cells.len() as u64,
            job.picture.len() as u64,
            job.grain.len() as u64,
        ]
        .into_iter()
        .max()
        .unwrap_or(0);
        if tiles > limits.max_compute_workgroups_per_dimension as usize
            || biggest > limits.max_storage_buffer_binding_size
            || biggest > limits.max_buffer_size
        {
            return Err(format!("a batch of {tiles} tiles doesn't fit the GPU's buffers"));
        }
        let storage = wgpu::BufferUsages::STORAGE;
        let mut look = [0u32; LOOK_WORDS];
        look.get_mut(..8).unwrap_or_default().copy_from_slice(&job.look);
        if let Some(t) = look.get_mut(8) {
            *t = tiles as u32;
        }
        // one batch at a time: the kept buffers are its own while it runs
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        kept.made = false;
        let look_buffer = self.bytes_buffer("stamps look", bytemuck::cast_slice(&look), wgpu::BufferUsages::UNIFORM);
        let mut part = |name: &'static str, bytes: &[u8], usage: wgpu::BufferUsages| {
            self.kept_buffer(&mut kept, name, bytes.len(), Some(bytes), usage)
        };
        let stamps = part("stamps", bytemuck::cast_slice(&job.stamps), storage);
        let origins: Vec<i32> = job.origins.iter().flatten().copied().collect();
        let origins = part("stamps origins", bytemuck::cast_slice(&origins), storage);
        let lists: Vec<u32> = job.lists.iter().flatten().copied().collect();
        let lists = part("stamps lists", bytemuck::cast_slice(&lists), storage);
        let order = part("stamps order", bytemuck::cast_slice(&job.order), storage);
        let masks = part("stamps masks", bytemuck::cast_slice(&job.masks), storage | wgpu::BufferUsages::COPY_SRC);
        let cells = part("stamps cells", &job.cells, storage);
        let readback =
            self.kept_buffer(&mut kept, "stamps readback", mask_bytes as usize, None, wgpu::BufferUsages::MAP_READ);
        // the brush's pictures, sent again only when they change
        let key = |b: &[u8]| (b.as_ptr() as usize, b.len());
        let fresh = kept.sent.as_ref().is_none_or(|s| s.picture != key(job.picture) || s.grain != key(job.grain));
        if fresh {
            kept.sent = Some(Sent {
                picture: key(job.picture),
                grain: key(job.grain),
                picture_buffer: self.bytes_buffer("stamps picture", job.picture, storage),
                grain_buffer: self.bytes_buffer("stamps grain", job.grain, storage),
            });
        }
        // (a batch that sent the pictures or made a buffer: its time holds a cost paid once)
        job.warming = fresh || kept.made;
        let Some(pictures) = kept.sent.as_ref() else { return Err("the brush's pictures weren't sent".to_owned()) };
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("stamps"),
            layout: &self.layout,
            entries: &[
                entry(0, &look_buffer),
                entry(1, &stamps),
                entry(2, &origins),
                entry(3, &lists),
                entry(4, &order),
                entry(5, &masks),
                entry(6, &pictures.picture_buffer),
                entry(7, &pictures.grain_buffer),
                entry(8, &cells),
            ],
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("stamps") });
        {
            let mut cp = encoder
                .begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("stamps"), timestamp_writes: None });
            cp.set_pipeline(&self.pipeline);
            cp.set_bind_group(0, &group, &[]);
            cp.dispatch_workgroups(tiles as u32, TILE, 1);
        }
        encoder.copy_buffer_to_buffer(&masks, 0, &readback, 0, mask_bytes);
        let done = self.gpu.queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        let slice = readback.slice(..mask_bytes);
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        let watch = self.gpu.watch.clone();
        let waited = wait_for(device, done, WAIT_LONGEST, move || watch.is_lost())
            .and_then(|_| rx.recv_timeout(crate::WAIT_SLICE).map_err(|e| e.to_string()))
            .and_then(|r| r.map_err(|e| e.to_string()));
        if let Err(e) = waited {
            // (a buffer left waiting on its mapping is made afresh next time)
            kept.buffers.clear();
            return Err(e);
        }
        let read = slice.get_mapped_range().map(|view| {
            let out: &mut [u8] = bytemuck::cast_slice_mut(&mut job.masks);
            out.copy_from_slice(&view);
        });
        readback.unmap();
        read.map_err(|e| e.to_string())
    }
}
