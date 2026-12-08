//! Frames: the session is held only to take what a frame's heavy pictures are made from and to
//! gather it, never while its pictures are made, sent and drawn (those on a real device skipped
//! where there is none).

use std::time::{Duration, Instant};

use tooncraft_engine::effects::{Effect, GAUSSIAN_BLUR};
use tooncraft_engine::layered::Layered;
use tooncraft_engine::project::{Drawing, Project};
use tooncraft_engine::projfile::EditState;
use tooncraft_engine::raster::Raster;
use tooncraft_gpu::{Gpu, Renderer, wgpu};

use crate::editor::Tool;
use crate::render_turns::turn_over;
use crate::{Gathered, Session, gather, gather_away, paint};

/// A whole layer of one colour.
fn painted(side: u32, shade: u8) -> Raster {
    let mut r = Raster::new(side, side);
    let (cols, rows) = r.grid();
    for ty in 0..rows {
        for tx in 0..cols {
            if let Some(t) = r.tile_mut(tx, ty) {
                for px in t.px.as_chunks_mut::<4>().0 {
                    px.copy_from_slice(&[shade, shade / 2, 0, 255]);
                }
            }
        }
    }
    r
}

/// A `side`² project of `rows` rows, each with a drawing of a whole painted layer on frames 1 and 2.
fn project(side: u32, rows: u8) -> Project {
    let mut p = Project::new("frames", side, side, 24);
    let mut made = Vec::new();
    for i in 0..rows {
        let mut row = p.new_animation_layer(&format!("Row {i}"));
        let drawings: Vec<Drawing> = (1..=2u8)
            .map(|frame| {
                let mut d = p.new_drawing(u32::from(frame), 1);
                d.layers[0].pixels = painted(side, 40 * i + 20 * frame);
                d
            })
            .collect();
        row.drawings = drawings;
        made.push(row);
    }
    p.scenes[0].layers = made;
    p
}

fn target(gpu: &Gpu, side: u32) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("test target"),
        size: wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    })
}

/// The longest the session kept a question from another thread waiting while `paint` ran on
/// this one, and how long `paint` took.
fn waits_while(s: &Session, paint: impl FnOnce()) -> (Duration, Duration) {
    let done = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|scope| {
        let asker = scope.spawn(|| {
            let mut longest = Duration::ZERO;
            while !done.load(std::sync::atomic::Ordering::Acquire) {
                let asked = Instant::now();
                let _ = s.revision();
                longest = longest.max(asked.elapsed());
                std::thread::sleep(Duration::from_micros(200));
            }
            longest
        });
        // the asker under way first
        std::thread::sleep(Duration::from_millis(5));
        let started = Instant::now();
        paint();
        let took = started.elapsed();
        done.store(true, std::sync::atomic::Ordering::Release);
        (asker.join().unwrap_or(Duration::MAX), took)
    })
}

/// Going to a frame of new drawings sends whole layers to the GPU (four 2048² ones, 64 MB). Drawn
/// with the session held, as the render thread did, the app's thread waited for all of it; now it
/// waits only for the frame to be gathered.
#[test]
fn a_frame_holds_the_session_to_gather_its_pictures_not_to_send_them() {
    let gpu = match Gpu::headless() {
        Ok(g) => g,
        Err(e) => {
            eprintln!("skipped: {e}");
            return;
        }
    };
    let side = 2048;
    let s = Session::new();
    s.with(|st| st.editor.open(project(side, 4), &EditState::default()));
    let mut r = Renderer::new(&gpu.device, wgpu::TextureFormat::Rgba8Unorm);
    let out = target(&gpu, 1024);
    let view = out.create_view(&wgpu::TextureViewDescriptor::default());
    let draw = |r: &mut Renderer, held: bool| {
        let g = gather(&mut s.shared.state.lock(), 0.0);
        let gathered_in = g.took;
        let (longest, took) = waits_while(&s, || {
            // before: the session held through the whole frame
            let _held = held.then(|| s.shared.state.lock());
            let commands = paint(&g, r, &gpu.device, &gpu.queue, &view, (1024, 1024));
            gpu.queue.submit([commands]);
            let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        });
        (gathered_in, longest, took, g.pictures())
    };
    // frame 1 first: the pipelines made, its layers sent
    s.edit(|e| e.go_to_frame(1));
    draw(&mut r, false);
    // frame 2's new layers, held as before, then frame 1's again as now
    s.edit(|e| e.go_to_frame(2));
    let (_, before, before_took, pictures) = draw(&mut r, true);
    s.edit(|e| e.go_to_frame(1));
    let mut fresh = Renderer::new(&gpu.device, wgpu::TextureFormat::Rgba8Unorm);
    draw(&mut fresh, false);
    s.edit(|e| e.go_to_frame(2));
    let (gathered_in, after, after_took, _) = draw(&mut fresh, false);
    println!(
        "{pictures} pictures of {side}²: gathered in {} µs; the app's thread waited up to {} ms while the frame was \
         sent and drawn ({} ms) holding the session, {} µs not holding it ({} ms)",
        gathered_in.as_micros(),
        before.as_millis(),
        before_took.as_millis(),
        after.as_micros(),
        after_took.as_millis()
    );
    assert_eq!(pictures, 4);
    assert!(gathered_in < Duration::from_millis(20), "{gathered_in:?}");
    // held, it waited for most of the frame; let go, for no more than a sliver of it
    assert!(before >= before_took / 2, "{before:?} of {before_took:?}");
    assert!(after * 3 < before.max(Duration::from_millis(30)), "{after:?} against {before:?}");
}

/// A `side`² project whose row holds a drawing four frames long of a whole painted layer, with a
/// Gaussian blur of radius 40 on it.
fn blurred(side: u32) -> Project {
    let mut p = Project::new("blurred", side, side, 24);
    let id = p.new_id();
    let d = &mut p.scenes[0].layers[0].drawings[0];
    d.length = 4;
    d.layers[0].pixels = painted(side, 90);
    let mut blur = Effect::new(id, GAUSSIAN_BLUR);
    blur.kind = tooncraft_engine::effects::EffectKind::GaussianBlur { radius: 40.0, clip_to_bounds: false };
    d.layers[0].effects.push(blur);
    p
}

/// A session on `p`, the transform tool in hand (it shows effects).
fn session_on(p: Project) -> std::sync::Arc<Session> {
    let s = Session::new();
    s.with(|st| {
        st.editor.open(p, &EditState::default());
        st.editor.tap_tool(Tool::Pointer);
    });
    s
}

/// A slow frame's line names each effect it made with what it ran on, whichever way its pictures
/// were made (with the session held, or away from it); a frame that made none names none.
#[test]
fn a_slow_frame_names_the_effects_it_made() {
    let mut p = blurred(64);
    p.scenes[0].layers[0].drawings[0].layers[0].name = "Ink".into();
    let s = session_on(p);
    let slow = Duration::from_millis(150);
    let away = gather_away(&s.shared, 0.0, |_| true).unwrap().0;
    let line = crate::SlowFrames::default().look(slow, Duration::ZERO, &away).unwrap();
    assert!(line.contains("; effects made: Gaussian Blur on layer \"Ink\" "), "{line}");
    // made already: nothing to name
    let again = gather(&mut s.shared.state.lock(), 0.0);
    let line = crate::SlowFrames::default().look(slow, Duration::ZERO, &again).unwrap();
    assert!(!line.contains("effects made"), "{line}");
    // painted again, made with the session held
    touch_first_layer(&s, 7);
    let held = gather(&mut s.shared.state.lock(), 0.0);
    let line = crate::SlowFrames::default().look(slow, Duration::ZERO, &held).unwrap();
    assert!(line.contains("; effects made: Gaussian Blur on layer \"Ink\" "), "{line}");
}

/// What a gathered frame shows, in order: each picture (a symbol's frame laid out for the GPU by
/// its number: its picture is drawn only when read).
fn pictures(g: &Gathered) -> Vec<(u64, Shown)> {
    g.layers.iter().flat_map(Layered::leaves).map(|l| (l.id, shown(&l.pixels, l.nested.as_deref()))).collect()
}

/// A picture, or a symbol's frame laid out by its number.
#[derive(Debug, PartialEq)]
enum Shown {
    Picture(Raster),
    Laid(u64),
}

fn shown(pixels: &Raster, nested: Option<&tooncraft_engine::nested::Nested>) -> Shown {
    nested.map_or_else(|| Shown::Picture(pixels.clone()), |n| Shown::Laid(n.key))
}

/// The first layer of the open scene's first row's drawing changed (its first tile), as a stroke
/// would: its effects are made again for the next frame.
fn touch_first_layer(s: &Session, shade: u8) {
    s.with(|st| {
        if let Some(t) = st.editor.project.scenes[0].layers[0].drawings[0].layers[0].pixels.tile_mut(0, 0) {
            t.px.fill(shade);
        }
        st.editor.changed();
    });
}

/// A blur over a whole 2048² layer takes a while on the processor. Made while the frame was
/// gathered holding the session, as it was, the app's thread waited for all of it; now it is made
/// with the session let go, and the frame shows the same pictures.
#[test]
fn a_frames_effects_are_made_with_the_session_let_go() {
    let side = 2048;
    let s = session_on(blurred(side));
    // the first frame: every picture made
    let _ = gather(&mut s.shared.state.lock(), 0.0);
    touch_first_layer(&s, 10);
    let (before, before_took) = waits_while(&s, || {
        let _ = gather(&mut s.shared.state.lock(), 0.0);
    });
    touch_first_layer(&s, 20);
    let mut away = None;
    let (after, after_took) = waits_while(&s, || away = gather_away(&s.shared, 0.0, |_| true));
    let (g, current) = away.expect("gathered");
    // the same frame, drawn holding a session of its own
    let copy = s.with(|st| st.editor.project.clone());
    let held = gather(&mut session_on(copy).shared.state.lock(), 0.0);
    println!(
        "a blur of radius 40 over a {side}² layer: the app's thread waited up to {} ms while the frame was made \
         holding the session ({} ms), {} µs while it was made away from it ({} ms: {} µs holding the session, {} ms \
         making its pictures)",
        before.as_millis(),
        before_took.as_millis(),
        after.as_micros(),
        after_took.as_millis(),
        g.took.as_micros(),
        g.worked.as_millis()
    );
    assert!(current);
    assert_eq!(pictures(&g), pictures(&held));
    // the blur is the frame's heavy part, and it no longer holds the session
    assert!(before >= Duration::from_millis(30), "{before:?}");
    assert!(g.worked >= before / 2, "{:?} of {before:?}", g.worked);
    assert!(g.took < Duration::from_millis(20), "{:?}", g.took);
    assert!(after * 4 < before, "{after:?} against {before:?}");
}

/// A render thread's frame whose turn at the window ends while its pictures are made (the window
/// let go of during a slow blur) gathers nothing, so nothing is drawn into the window, and leaves
/// the revision drawn as it was: the next thread's first frame draws whatever shows.
#[test]
fn a_frame_whose_turn_ends_while_it_is_made_gathers_nothing() {
    let s = session_on(blurred(2048));
    let turn = s.with(|st| {
        st.render_turn += 1;
        st.render_turn
    });
    // the first frame: every picture made
    assert!(gather_away(&s.shared, 0.0, |st| !turn_over(st, turn)).is_some());
    touch_first_layer(&s, 10);
    let drawn = s.with(|st| st.drawn);
    let (tell_taken, taken) = std::sync::mpsc::channel();
    let shared = &s.shared;
    let (gathered, took) = std::thread::scope(|scope| {
        let frame = scope.spawn(move || {
            let started = Instant::now();
            let g = gather_away(shared, 0.0, |st| {
                let _ = tell_taken.send(());
                !turn_over(st, turn)
            });
            (g, started.elapsed())
        });
        // the window let go of (as `detach_window` does) once the frame has taken what its blur is
        // made from: it is let go of while the blur is made
        taken.recv().expect("the frame looked at its turn");
        s.with(|st| st.render_turn += 1);
        frame.join().expect("the frame ended")
    });
    println!("a frame let go of while its blur was made ended after {} ms, gathering nothing", took.as_millis());
    assert!(gathered.is_none());
    assert_eq!(s.with(|st| st.drawn), drawn);
    // the next thread's turn draws the change
    let next = s.with(|st| st.render_turn);
    let (_, current) = gather_away(&s.shared, 0.0, |st| !turn_over(st, next)).expect("gathered");
    assert!(current);
    assert_ne!(s.with(|st| st.drawn), drawn);
}

/// A symbol layer's frames and a blurred layer's picture, made away from the session, are the
/// pictures made holding it; a frame whose clip moved on while they were made shows the frame they
/// were made for and owes the next, which shows its own.
#[test]
fn a_frame_made_away_from_the_session_shows_what_one_made_holding_it_does() {
    let mut p = blurred(256);
    // a second row of four drawings, a frame each, made a symbol showing them
    let mut row = p.new_animation_layer("Row 2");
    row.drawings = (1..=4u32)
        .map(|f| {
            let mut d = p.new_drawing(f, 1);
            d.layers[0].pixels.paste(20 * f as i32, 30, 50, 40, &[0, 90, 200, 255].repeat(50 * 40));
            d
        })
        .collect();
    p.scenes[0].layers.push(row);
    let s = session_on(p);
    s.with(|st| {
        let e = &mut st.editor;
        e.select_layer(1);
        assert!(e.create_symbol_from_rows(1));
        e.tap_tool(Tool::Pointer);
        e.go_to_frame(3);
    });
    let same_as_held = |g: &Gathered| {
        let (copy, frame) = s.with(|st| (st.editor.project.clone(), st.editor.frame()));
        let fresh = session_on(copy);
        fresh.with(|st| st.editor.go_to_frame(frame));
        let held = gather(&mut fresh.shared.state.lock(), 0.0);
        assert_eq!(pictures(g), pictures(&held));
    };
    let (g, current) = gather_away(&s.shared, 0.0, |_| true).expect("gathered");
    assert!(current);
    assert_eq!(pictures(&g).len(), 2);
    same_as_held(&g);
    // the clip moves on to frame 4 while frame 3's pictures are made
    touch_first_layer(&s, 30);
    let mut work = s.with(|st| st.editor.frame_work());
    work.run();
    s.with(|st| st.editor.go_to_frame(4));
    let (frame, current) = s.with(|st| {
        let (f, current) = st.editor.frame_after(work);
        let seen: Vec<Shown> =
            f.layers.iter().flat_map(Layered::leaves).map(|l| shown(l.pixels, l.nested.map(|n| &**n))).collect();
        (seen, current)
    });
    assert!(!current);
    s.with(|st| st.editor.go_to_frame(3));
    let three = gather(&mut s.shared.state.lock(), 0.0);
    assert_eq!(frame, pictures(&three).into_iter().map(|(_, r)| r).collect::<Vec<_>>());
    // (frames 3 and 4 differ: the symbol shows another drawing)
    s.with(|st| st.editor.go_to_frame(4));
    let four = gather(&mut s.shared.state.lock(), 0.0);
    assert_ne!(pictures(&three), pictures(&four));
    // the frame owed: frame 4's own
    s.with(|st| st.editor.go_to_frame(4));
    let (g, current) = gather_away(&s.shared, 0.0, |_| true).expect("gathered");
    assert!(current);
    same_as_held(&g);
    let drawn = s.with(|st| (st.drawn, st.editor.revision()));
    assert_eq!(drawn.0, drawn.1);
}

/// A move of the view alone (a pinch, a drag of the canvas, a glide) keeps the frame's pictures:
/// the next frame's work copies and makes nothing, its composite is kept (the frame's revision
/// stays) and it shows the same; a change to what it shows makes them again, and so does the
/// next frame of the clip.
#[test]
fn a_move_of_the_view_alone_keeps_the_frames_pictures_and_composite() {
    let mut p = blurred(256);
    let mut row = p.new_animation_layer("Row 2");
    row.drawings = (1..=4u32)
        .map(|f| {
            let mut d = p.new_drawing(f, 1);
            d.layers[0].pixels.paste(20 * f as i32, 30, 50, 40, &[0, 90, 200, 255].repeat(50 * 40));
            d
        })
        .collect();
    p.scenes[0].layers.push(row);
    let s = session_on(p);
    s.with(|st| {
        let e = &mut st.editor;
        e.select_layer(1);
        assert!(e.create_symbol_from_rows(1));
        e.tap_tool(Tool::Pointer);
        e.go_to_frame(3);
    });
    let (first, current) = gather_away(&s.shared, 0.0, |_| true).expect("gathered");
    assert!(current);
    // moved, zoomed and turned: nothing to make, the same pictures and composite
    let revision = s.revision();
    s.move_view(120.0, 80.0, 14.0, -6.0, 1.2, 0.1);
    assert_ne!(s.revision(), revision, "drawn again");
    assert!(!s.with(|st| st.editor.frame_work().makes_pictures()));
    let started = Instant::now();
    let (moved, current) = gather_away(&s.shared, 0.0, |_| true).expect("gathered");
    let took = started.elapsed();
    assert!(current);
    assert_eq!(moved.revision, first.revision, "the composite kept");
    assert_eq!(pictures(&moved), pictures(&first));
    assert_ne!(moved.view, first.view);
    println!("a frame after a move of the view: {took:?} (made in {:?})", moved.worked);
    assert!(s.with(|st| st.drawn == st.editor.revision()));
    // what it shows changed: made again, a new composite
    touch_first_layer(&s, 30);
    assert!(s.with(|st| st.editor.frame_work().makes_pictures()));
    let (changed, current) = gather_away(&s.shared, 0.0, |_| true).expect("gathered");
    assert!(current);
    assert_ne!(changed.revision, first.revision);
    // the clip's next frame: made again
    s.move_view(0.0, 0.0, 3.0, 0.0, 1.0, 0.0);
    assert!(!s.with(|st| st.editor.frame_work().makes_pictures()));
    s.with(|st| st.editor.go_to_frame(4));
    assert!(s.with(|st| st.editor.frame_work().makes_pictures()));
}

/// The library opens the last project again at the next start only once a frame of it was drawn
/// (an open that froze or crashed the app before isn't tried again): the session tells when.
#[test]
fn a_projects_first_frame_drawn_tells_that_its_open_is_over() {
    let s = Session::new();
    assert!(!s.project_shown(), "nothing opened yet");
    let bytes = tooncraft_engine::projfile::write(&project(64, 1), &EditState::default(), 0).unwrap();
    s.open_project_file(bytes.clone()).unwrap();
    assert!(!s.project_shown(), "opened, not drawn");
    // a frame gathered before the next open and drawn after it doesn't count for it
    let before = gather(&mut s.shared.state.lock(), 0.0);
    s.open_project_file(bytes).unwrap();
    s.shared.frame_took(&before, Duration::ZERO);
    assert!(!s.project_shown());
    let g = gather(&mut s.shared.state.lock(), 0.0);
    s.shared.frame_took(&g, Duration::ZERO);
    assert!(s.project_shown());
}

/// A `side`² picture of soft discs over a gradient band: many different sums when placed between
/// pixels.
fn discs(side: u32, seed: u32) -> Raster {
    let mut r = Raster::new(side, side);
    let s = side as f32;
    let centres = [(0.3, 0.35, 0.18), (0.62, 0.4, 0.22), (0.45, 0.7, 0.15)];
    let (cols, rows) = r.grid();
    for ty in 0..rows {
        for tx in 0..cols {
            let Some(t) = r.tile_mut(tx, ty) else { continue };
            for (i, px) in t.px.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let x = (tx * 64 + i as u32 % 64) as f32;
                let y = (ty * 64 + i as u32 / 64) as f32;
                let mut c = [0.0f32; 4];
                if (y - s / 2.0).abs() < 5.0 {
                    let v = x / s;
                    c = [v * 0.7, 0.3, (1.0 - v) * 0.6, 0.75];
                }
                for (k, &(cx, cy, radius)) in centres.iter().enumerate() {
                    let d = ((x - cx * s).powi(2) + (y - cy * s).powi(2)).sqrt();
                    let a = ((radius * s - d) / 2.5).clamp(0.0, 1.0) * (0.5 + 0.15 * (k as f32 + seed as f32 % 3.0));
                    let col = [[0.9, 0.2, 0.1], [0.1, 0.6, 0.9], [0.95, 0.85, 0.2]][k];
                    for ch in 0..3 {
                        c[ch] = col[ch] * a + c[ch] * (1.0 - a);
                    }
                    c[3] = a + c[3] * (1.0 - a);
                }
                *px = c.map(|v| (v * 255.0).round() as u8);
            }
        }
    }
    r.drop_clear_tiles();
    r
}

/// A symbol turned, scaled and moved by parts of a pixel in the scene, holding another turned the
/// other way beside a picture of its own: the canvas composites their frames on the GPU (the
/// symbol layer's picture never drawn on the processor for it, nor for its thumbnails), within a
/// level of the canvas showing the pictures drawn on the processor (as before).
#[test]
fn the_canvas_composites_symbols_frames_on_the_gpu_within_a_level_of_their_pictures() {
    use tooncraft_engine::geom::Vec2;
    let gpu = match Gpu::headless() {
        Ok(g) => g,
        Err(e) => {
            eprintln!("skipped: {e}");
            return;
        }
    };
    let side = 256;
    let mut p = Project::new("rig", side, side, 24);
    let mut inner_row = p.new_animation_layer("Inner");
    let mut d = p.new_drawing(1, 1);
    d.layers[0].pixels = discs(side, 1);
    inner_row.drawings = vec![d];
    let inner = p.new_symbol("Inner", (side, side), 24, vec![inner_row]);
    let mut outer_row = p.new_animation_layer("Outer");
    let mut d = p.new_drawing(1, 1);
    let mut turned = p.new_symbol_layer("Inner", inner, Vec2::new(128.0, 128.0));
    turned.transform.rotation = -0.5;
    turned.transform.scale = Vec2::new(0.8, 1.1);
    turned.transform.position = Vec2::new(140.3, 118.6);
    let mut own = p.new_drawing_layer("Own");
    own.pixels = discs(side, 2);
    own.opacity = 0.6;
    d.layers = vec![turned, own];
    outer_row.drawings = vec![d];
    let outer = p.new_symbol("Outer", (side, side), 24, vec![outer_row]);
    let mut shown = p.new_symbol_layer("Outer", outer, Vec2::new(128.0, 128.0));
    shown.transform.rotation = 0.3;
    shown.transform.scale = Vec2::new(1.2, 1.2);
    shown.transform.position = Vec2::new(127.5, 130.25);
    p.scenes[0].layers[0].drawings[0].layers = vec![shown];
    let screen = |on_gpu: bool| {
        let s = session_on(p.clone());
        s.set_gpu_symbols(on_gpu);
        s.set_viewport(side as f32, side as f32, 1.0, 0.0, 0.0, 0.0, 0.0);
        let mut r = Renderer::new(&gpu.device, wgpu::TextureFormat::Rgba8Unorm);
        let out = target(&gpu, side);
        let view = out.create_view(&wgpu::TextureViewDescriptor::default());
        let commands = s.render(&mut r, &gpu.device, &gpu.queue, &view, (side, side));
        gpu.queue.submit([commands]);
        let canvas = r.read_canvas(&gpu).unwrap();
        // the layers panel's and the timeline's pictures of it
        let thumbs = s.with(|st| {
            let e = &st.editor;
            let id = e.current_drawing_id().unwrap();
            (e.drawing_layer_thumbnail(0, 40, 40).unwrap(), e.drawing_picture(0, id, 0).unwrap().pixels)
        });
        let undrawn = s.with(|st| st.editor.project.scenes[0].layers[0].drawings[0].layers[0].pixels.is_undrawn());
        (canvas, thumbs, undrawn)
    };
    let (cpu, cpu_thumbs, _) = screen(false);
    let (on_gpu, gpu_thumbs, undrawn) = screen(true);
    let (most, count) =
        cpu.iter().zip(&on_gpu).fold((0u8, 0usize), |(m, n), (a, b)| (m.max(a.abs_diff(*b)), n + usize::from(a != b)));
    println!("a rig two deep on the GPU: {most} at most, {count} of {} channels differ", cpu.len());
    assert!(cpu.iter().any(|v| *v > 0));
    assert!(most <= 1, "{most}");
    assert!(count * 100 < cpu.len(), "{count}");
    assert!(undrawn, "its picture wasn't drawn for the canvas nor for its thumbnails");
    // the thumbnails, looked up in the layout (framed by its area, wider than the drawn picture's
    // ink: the turned inner frame's whole box, which may reach past the outer clip's page, as
    // what a clip holds past its canvas shows): as much shows, never nothing
    let inked = |px: &[u8]| px.as_chunks::<4>().0.iter().filter(|p| p[3] > 0).count();
    for (a, b) in [(&cpu_thumbs.0, &gpu_thumbs.0), (&cpu_thumbs.1, &gpu_thumbs.1)] {
        let (a, b) = (inked(a), inked(b));
        println!("a thumbnail: {a} pixels inked from the drawn picture, {b} from the layout");
        assert!(b > 0 && b * 4 > a && b < a * 4, "{a} {b}");
    }
}

/// Adjustments on a symbol layer (a tester's scene: Hue 83 %, Saturation −100 %, Brightness −11 %,
/// Contrast −17 % over a pink drawing): the canvas shows the symbol desaturated to grey, as the
/// same effect on a pixel layer of the same picture does, whether the symbol's frame is laid out
/// for the GPU or drawn on the processor.
#[test]
fn adjustments_on_a_symbol_layer_show_on_the_canvas_as_on_a_pixel_layer() {
    use tooncraft_engine::effects::{ADJUSTMENTS, EffectKind};
    use tooncraft_engine::geom::Vec2;
    let gpu = match Gpu::headless() {
        Ok(g) => g,
        Err(e) => {
            eprintln!("skipped: {e}");
            return;
        }
    };
    let side = 128;
    let pink = {
        let mut r = Raster::new(side, side);
        r.paste(16, 16, 96, 96, &[0xE0, 0x40, 0xA0, 0xFF].repeat(96 * 96));
        r
    };
    let adjust = |p: &mut Project| {
        let mut fx = Effect::new(p.new_id(), ADJUSTMENTS);
        fx.kind = EffectKind::Adjustments { hue: 0.83, saturation: -1.0, brightness: -0.11, contrast: -0.17 };
        fx
    };
    // the picture on a pixel layer with the effect
    let mut plain = Project::new("plain", side, side, 24);
    let fx = adjust(&mut plain);
    plain.scenes[0].layers[0].drawings[0].layers[0].pixels = pink.clone();
    plain.scenes[0].layers[0].drawings[0].layers[0].effects.push(fx);
    // the picture in a symbol, the effect on its symbol layer
    let mut sym = Project::new("symbol", side, side, 24);
    let mut row = sym.new_animation_layer("Art");
    let mut d = sym.new_drawing(1, 1);
    d.layers[0].pixels = pink.clone();
    row.drawings = vec![d];
    let clip = sym.new_symbol("Group", (side, side), 24, vec![row]);
    sym.symbols[0].clip.background_visible = false;
    let mut layer = sym.new_symbol_layer("Group", clip, Vec2::new(64.0, 64.0));
    layer.transform.position = Vec2::new(64.0, 64.0);
    let fx = adjust(&mut sym);
    layer.effects.push(fx);
    sym.scenes[0].layers[0].drawings[0].layers = vec![layer];
    let screen = |p: &Project, on_gpu: bool| {
        let s = session_on(p.clone());
        s.set_gpu_symbols(on_gpu);
        s.set_viewport(side as f32, side as f32, 1.0, 0.0, 0.0, 0.0, 0.0);
        let mut r = Renderer::new(&gpu.device, wgpu::TextureFormat::Rgba8Unorm);
        let out = target(&gpu, side);
        let view = out.create_view(&wgpu::TextureViewDescriptor::default());
        let commands = s.render(&mut r, &gpu.device, &gpu.queue, &view, (side, side));
        gpu.queue.submit([commands]);
        r.read_canvas(&gpu).unwrap()
    };
    let at = |px: &[u8], x: u32, y: u32| -> [u8; 4] {
        let i = ((y * side + x) * 4) as usize;
        px[i..i + 4].try_into().unwrap()
    };
    let want = at(&screen(&plain, false), 64, 64);
    // grey: the saturation took the pink's colour away
    assert!(want[0].abs_diff(want[1]) <= 2 && want[1].abs_diff(want[2]) <= 2 && want[3] == 255, "{want:?}");
    for on_gpu in [true, false] {
        let got = at(&screen(&sym, on_gpu), 64, 64);
        let close = got.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 2);
        assert!(close, "a symbol layer (laid out for the GPU: {on_gpu}) showed {got:?}, a pixel layer {want:?}");
    }
}
