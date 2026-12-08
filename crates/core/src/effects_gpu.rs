//! The effects' blurs (the Gaussian Blur effect's and the drop shadow's) run on the GPU the canvas
//! draws with, where it can: the processor's pixels within a level, many times quicker on large
//! pictures (a row's keyed blur is made again on every frame it plays). So do large batches of
//! brush stamps: the processor's mask within a level.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tooncraft_engine::effects::render::{Img, set_blurrer};
use tooncraft_engine::paint::{StampJob, set_stamper};
use tooncraft_gpu::Gpu;
use tooncraft_gpu::blur::Blur;
use tooncraft_gpu::stamps::Stamps;

use crate::render_turns::Holder;

/// A blur the GPU refused was told to the log.
static TOLD: AtomicBool = AtomicBool::new(false);

/// The effects' blurs run on `gpu` from now on (on the processor when it has no compute shaders,
/// and for any blur it can't run).
pub fn blur_effects_on(gpu: &Gpu) {
    let Some(blur) = Blur::new(gpu) else {
        set_blurrer(None);
        log::info!("the effects' blurs on the processor (the GPU has no compute shaders)");
        return;
    };
    let blur = Arc::new(blur);
    set_blurrer(Some(Arc::new(move |img: &mut Img, weights: &[f32], times: u32| {
        match blur.run(&mut img.px, (img.w, img.h), weights, times) {
            Ok(()) => true,
            Err(e) => {
                if !TOLD.swap(true, Ordering::Relaxed) {
                    log::warn!("an effect's blur on the processor instead of the GPU: {e}");
                }
                false
            }
        }
    })));
}

/// The effects' blurs back on the processor (the GPU lost or gone).
pub fn blur_effects_off() {
    set_blurrer(None);
}

/// A batch of stamps the GPU refused was told to the log.
static STAMPS_TOLD: AtomicBool = AtomicBool::new(false);

/// Large batches of brush stamps are laid on `gpu` from now on (see
/// `tooncraft_engine::paint::GPU_FROM`; on the processor when it has no compute shaders, and for
/// any batch it can't lay): big brushes keep up with the pen.
pub fn stamps_on(gpu: &Gpu) {
    let Some(stamps) = Stamps::new(gpu) else {
        set_stamper(None);
        log::info!("brush stamps on the processor (the GPU has no compute shaders)");
        return;
    };
    let stamps = Arc::new(stamps);
    set_stamper(Some(Arc::new(move |job: &mut StampJob| match stamps.run(job) {
        Ok(()) => true,
        Err(e) => {
            if !STAMPS_TOLD.swap(true, Ordering::Relaxed) {
                log::warn!("brush stamps on the processor instead of the GPU: {e}");
            }
            false
        }
    })));
}

/// Brush stamps back on the processor (the GPU lost or gone).
pub fn stamps_off() {
    set_stamper(None);
}

/// The render thread (by its window's turn) whose GPU the effects' blurs and the brush stamps run
/// on.
static HOLDER: Holder = Holder::new();

/// The effects' blurs and large batches of brush stamps on `gpu` from now on, the render thread of
/// `turn` drawing with it (unless a newer render thread has put them on its own).
pub fn gpu_work_on(gpu: &Gpu, turn: u64) {
    HOLDER.take(turn, || {
        blur_effects_on(gpu);
        stamps_on(gpu);
    });
}

/// The effects' blurs and the brush stamps back on the processor as the render thread of `turn`
/// lets go of its GPU, unless a newer render thread has put them on its own since.
pub fn gpu_work_off(turn: u64) {
    HOLDER.give_back(turn, || {
        blur_effects_off();
        stamps_off();
    });
}
