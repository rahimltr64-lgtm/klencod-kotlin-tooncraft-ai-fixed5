//! The render thread (Android): owns the window's surface and draws a frame whenever what the
//! canvas shows changes, the window's size changes, or it is told to stop; and every 16 ms while
//! a selection's hatching moves.
//!
//! A GPU device its driver loses (a driver reset, the GPU out of memory) draws nothing more: the
//! thread then lets go of it and of the surface and makes both again on the same window, at once
//! and then less and less often while that fails ([`tooncraft_gpu::remake_after`]). Nothing of
//! the project is lost with it: the pictures live on the CPU and the new renderer sends them all
//! again.
//!
//! The thread draws only while its turn at the window is the current one (see `render_turns`): a
//! window let go of while a slow frame is made is drawn into no more, and the thread ends as soon
//! as the frame is done.

use std::sync::Arc;
use std::time::{Duration, Instant};

use ndk::native_window::NativeWindow;
use tooncraft_gpu::{Gpu, Renderer, wgpu};

use crate::Shared;
use crate::render_turns::turn_over;

/// A device and the surface on the window it draws into.
struct Device {
    gpu: Gpu,
    surface: wgpu::Surface<'static>,
}

impl Device {
    /// A new instance, surface and device on `window`, for the render thread of `turn`.
    fn make(window: &NativeWindow, turn: u64) -> Result<Device, String> {
        // (the GPU start record says how far it got: a driver that takes the app down leaves it)
        crate::applog::gpu_start(crate::applog::GpuStart::Trying, None);
        let instance = wgpu::Instance::default();
        let surface =
            crate::window::create_surface(&instance, window).map_err(|e| format!("the window's surface: {e}"))?;
        let gpu = Gpu::for_surface(instance, &surface)?;
        crate::applog::gpu_start(crate::applog::GpuStart::Made, Some(&gpu));
        // the effects' blurs and large batches of brush stamps on it too
        crate::effects_gpu::gpu_work_on(&gpu, turn);
        Ok(Device { gpu, surface })
    }
}

/// Why drawing on a device ended.
enum Ended {
    /// The thread was told to stop.
    Stopped,
    /// The device was lost: make another.
    Lost,
}

pub(crate) fn run(shared: Arc<Shared>, window: NativeWindow, turn: u64) {
    let mut failed = 0u32;
    let mut losses = 0u32;
    loop {
        let device = match Device::make(&window, turn) {
            Ok(d) => d,
            Err(e) => {
                failed += 1;
                let wait = tooncraft_gpu::remake_after(failed);
                // (the first tries, then about once a minute)
                if failed <= 3 || failed.is_multiple_of(12) {
                    log::error!("{e} (try {failed}; again in {} ms)", wait.as_millis());
                }
                if stopped_within(&shared, wait, turn) {
                    break;
                }
                continue;
            }
        };
        if losses > 0 {
            log::warn!("drawing again on a new GPU device after {losses} lost (tries {})", failed + 1);
        }
        failed = 0;
        let ended = draw_until_lost(&shared, &device, turn);
        // (exports smooth on this device only while the canvas draws on it; a newer thread's own
        // device stays)
        {
            let mut export = shared.export_gpu.lock();
            if export.as_ref().is_some_and(|e| e.device == device.gpu.device) {
                *export = None;
            }
        }
        // (the effects' blurs let go of the device with the canvas, unless a newer thread's took
        // them)
        crate::effects_gpu::gpu_work_off(turn);
        // the surface goes before the device it was configured on
        let Device { gpu, surface } = device;
        drop(surface);
        drop(gpu);
        match ended {
            Ended::Stopped => break,
            Ended::Lost => {
                losses += 1;
                // the new device's first frame draws whatever shows
                shared.state.lock().drawn = 0;
            }
        }
    }
    drop(window);
}

/// Waits `wait` unless the turn of `turn` ends meanwhile; whether it did.
fn stopped_within(shared: &Shared, wait: Duration, turn: u64) -> bool {
    let until = Instant::now() + wait;
    let mut st = shared.state.lock();
    while !turn_over(&st, turn) {
        let now = Instant::now();
        if now >= until {
            return false;
        }
        shared.wake.wait_for(&mut st, until - now);
    }
    true
}

fn draw_until_lost(shared: &Shared, device: &Device, turn: u64) -> Ended {
    let Device { gpu, surface } = device;
    let mut renderer: Option<Renderer> = None;
    let mut config: Option<wgpu::SurfaceConfiguration> = None;
    let mut reconfigure = true;
    let mut drew = false;
    loop {
        if gpu.watch.is_lost() {
            return Ended::Lost;
        }
        let (size, total) = {
            let mut st = shared.state.lock();
            // (pointer moves waiting to be taken in: a frame takes them)
            while !turn_over(&st, turn)
                && !st.reconfigure
                && !reconfigure
                && st.drawn == st.editor.revision()
                && !crate::moves_waiting(shared)
            {
                // pictures being unpacked: drawn again as they come (a clear one in each's place
                // until then)
                let unpacked = tooncraft_engine::raster::unpacked_count();
                if tooncraft_engine::unpack::unpacking() || st.unpacked_seen != unpacked {
                    st.unpacked_seen = unpacked;
                    shared.wake.wait_for(&mut st, Duration::from_millis(16));
                    break;
                }
                // symbols' frames the frame owes drawn ahead: drawn again as they come (looked for
                // every 16 ms while it owes them)
                if st.editor.symbols_owed() {
                    let ahead = crate::editor::symbols_ahead::made_count();
                    if st.ahead_seen != ahead {
                        st.ahead_seen = ahead;
                        break;
                    }
                    shared.wake.wait_for(&mut st, Duration::from_millis(16));
                    continue;
                }
                if st.editor.has_selection() {
                    shared.wake.wait_for(&mut st, Duration::from_millis(16));
                    break;
                }
                // (woken now and then to look at the device; every 4 ms while a stroke is laid,
                // should a move have come as it began to wait)
                let painting = crate::moves_wait_for_frames(shared);
                shared.wake.wait_for(&mut st, Duration::from_millis(if painting { 4 } else { 500 }));
                if gpu.watch.is_lost() {
                    break;
                }
            }
            if turn_over(&st, turn) {
                return Ended::Stopped;
            }
            reconfigure |= std::mem::replace(&mut st.reconfigure, false);
            (st.window_size, st.memory.gpu_total())
        };
        if gpu.watch.is_lost() {
            return Ended::Lost;
        }
        if reconfigure || config.is_none() {
            // refused (the GPU busy), the next frame tries again
            config = configure(gpu, surface, size);
            reconfigure = config.is_none();
            if let Some(c) = config.as_ref()
                && renderer.as_ref().is_none_or(|r| r.format() != c.format)
            {
                renderer = Some(Renderer::new(&gpu.device, c.format));
            }
        }
        let (Some(c), Some(r)) = (config.as_ref(), renderer.as_mut()) else {
            std::thread::sleep(Duration::from_millis(16));
            continue;
        };
        // the GPU shares the device's memory: its pictures' textures and its symbol frames'
        // composites within shares of it (as the device's memory is told now)
        r.set_layer_budget(tooncraft_gpu::layer_budget_for(total));
        r.set_nested_budget(tooncraft_gpu::nested_budget_for(total));
        let frame = match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f) => f,
            wgpu::CurrentSurfaceTexture::Suboptimal(f) => {
                reconfigure = true;
                f
            }
            // (an unconfigured surface says Validation: configured again, never waited on for good)
            got @ (wgpu::CurrentSurfaceTexture::Outdated
            | wgpu::CurrentSurfaceTexture::Lost
            | wgpu::CurrentSurfaceTexture::Validation) => {
                let said = crate::applog::surface_said(&got);
                crate::applog::surface_trouble(&format!("{said} at {}\u{d7}{}: set up again", c.width, c.height));
                reconfigure = true;
                std::thread::sleep(Duration::from_millis(4));
                continue;
            }
            got @ wgpu::CurrentSurfaceTexture::Timeout => {
                crate::applog::surface_trouble(&format!("{}: tried again", crate::applog::surface_said(&got)));
                std::thread::sleep(Duration::from_millis(4));
                continue;
            }
            wgpu::CurrentSurfaceTexture::Occluded => {
                std::thread::sleep(Duration::from_millis(4));
                continue;
            }
        };
        // (the window's image taken before the frame is gathered, so the pen's moves it takes in
        // are the latest when the image comes: waiting for one after them would show them older)
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
        // the session held only to take what the frame's heavy pictures are made from and to
        // gather the frame: its pictures are made, sent and its commands made with it let go, so
        // the app's thread never waits on them
        let time = shared.started.elapsed().as_secs_f32();
        let gathered = crate::gather_away(shared, time, |st| st.window_size == size && !turn_over(st, turn));
        let Some((gathered, _)) = gathered.filter(|_| !gpu.watch.is_lost()) else {
            // the window resized or let go of, or the device lost, while the frame was made:
            // nothing drawn into its image (the loop's top sets up again, stops or makes another)
            drop(view);
            let_go(gpu, frame);
            continue;
        };
        let started = Instant::now();
        let commands = crate::paint(&gathered, r, &gpu.device, &gpu.queue, &view, (c.width, c.height));
        gpu.queue.submit([commands]);
        // exports smooth their frames on this device while it lasts
        if shared.export_gpu.lock().is_none() {
            let watch = Some(gpu.watch.clone());
            *shared.export_gpu.lock() =
                Some(crate::export_frames::ExportGpu { device: gpu.device.clone(), queue: gpu.queue.clone(), watch });
        }
        gpu.queue.present(frame);
        shared.frame_took(&gathered, started.elapsed());
        shared.gpu_memory_look(r, &gpu.device);
        if !drew {
            drew = true;
            crate::applog::gpu_start(crate::applog::GpuStart::Drew, Some(gpu));
        }
    }
}

/// Lets go of the window's image `frame` without drawing into it. On a lost device it is presented:
/// wgpu's discard then refuses and keeps the image held, and letting go of the surface after
/// panics ("a SwapchainAcquireSemaphore still in use"); presenting lets go of it whatever the
/// device's state, and nothing a lost device draws shows anyway.
fn let_go(gpu: &Gpu, frame: wgpu::SurfaceTexture) {
    if gpu.watch.is_lost() {
        gpu.queue.present(frame);
    } else {
        drop(frame);
    }
}

/// Sets the surface up for `size` pixels in a format that isn't sRGB (the canvas's colours are
/// sent as they are), or none while the GPU refuses it.
fn configure(gpu: &Gpu, surface: &wgpu::Surface<'_>, size: (u32, u32)) -> Option<wgpu::SurfaceConfiguration> {
    let caps = surface.get_capabilities(&gpu.adapter);
    let Some(format) = caps.formats.iter().copied().find(|f| !f.is_srgb()).or_else(|| caps.formats.first().copied())
    else {
        crate::applog::surface_trouble("the GPU offers no format to draw it in");
        return None;
    };
    let Some(mut config) = surface.get_default_config(&gpu.adapter, size.0.max(1), size.1.max(1)) else {
        crate::applog::surface_trouble(&format!("no setup the GPU takes for {}\u{d7}{}", size.0, size.1));
        return None;
    };
    config.format = format;
    config.view_formats = Vec::new();
    config.present_mode = wgpu::PresentMode::Fifo;
    if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque) {
        config.alpha_mode = wgpu::CompositeAlphaMode::Opaque;
    }
    tooncraft_gpu::configure_surface(&gpu.device, surface, &config).then_some(config)
}
