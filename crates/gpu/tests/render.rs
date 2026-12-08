//! The renderer on a real device (skipped where there is no GPU): composites read back pixel by
//! pixel.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use tooncraft_engine::brush::BlendMode;
use tooncraft_engine::layered::Layered;
use tooncraft_engine::raster::Raster;
use tooncraft_gpu::{Frame, FrameLayer, FrameSelection, Gpu, Renderer, UNMOVED, read_texture, wgpu};

fn gpu() -> Option<Gpu> {
    match Gpu::headless() {
        Ok(g) => {
            g.device.on_uncaptured_error(std::sync::Arc::new(|e| panic!("GPU error: {e}")));
            Some(g)
        }
        Err(e) => {
            eprintln!("skipped: {e}");
            None
        }
    }
}

fn target(gpu: &Gpu, w: u32, h: u32) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("test target"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

fn fill(r: &mut Raster, x0: u32, y0: u32, x1: u32, y1: u32, px: [u8; 4]) {
    use tooncraft_engine::raster::TILE;
    for y in y0..y1 {
        for x in x0..x1 {
            let tile = r.tile_mut(x / TILE, y / TILE).unwrap();
            let at = (((y % TILE) * TILE + x % TILE) * 4) as usize;
            tile.px[at..at + 4].copy_from_slice(&px);
        }
    }
}

fn at(pixels: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * width + x) * 4) as usize;
    pixels[i..i + 4].try_into().unwrap()
}

fn close(a: [u8; 4], b: [u8; 4]) -> bool {
    a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 2)
}

const IDENTITY: [f32; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

#[test]
fn layers_composite_over_the_paper_with_opacity_and_tint() {
    let Some(gpu) = gpu() else { return };
    let (w, h) = (100, 80);
    let mut ink = Raster::new(w, h);
    fill(&mut ink, 10, 10, 30, 30, [0, 0, 0, 255]);
    let mut ghost = Raster::new(w, h);
    fill(&mut ghost, 50, 10, 70, 30, [0, 0, 0, 255]);
    let mut r = Renderer::new(&gpu.device, wgpu::TextureFormat::Rgba8Unorm);
    let frame = Frame {
        canvas: (w, h),
        paper: Some([1.0, 1.0, 1.0]),
        paper_infinite: false,
        layers: vec![
            Layered::One(FrameLayer {
                nested: None,
                id: 2,
                pixels: &ghost,
                opacity: 0.5,
                tint: Some([1.0, 0.0, 0.0]),
                transform: UNMOVED,
                nearest: false,
                blend: BlendMode::Normal,
            }),
            Layered::One(FrameLayer {
                nested: None,
                id: 1,
                pixels: &ink,
                opacity: 1.0,
                tint: None,
                transform: UNMOVED,
                nearest: false,
                blend: BlendMode::Normal,
            }),
        ],
        selection: None,
        revision: 1,
    };
    let out = target(&gpu, w, h);
    let view = out.create_view(&wgpu::TextureViewDescriptor::default());
    let cmds = r.render(&gpu.device, &gpu.queue, &frame, &view, (w, h), IDENTITY, [0.0, 0.0, 0.0, 1.0]);
    gpu.queue.submit([cmds]);
    let px = r.read_canvas(&gpu).unwrap();
    assert!(close(at(&px, w, 20, 20), [0, 0, 0, 255]));
    // red at half over white
    assert!(close(at(&px, w, 60, 20), [255, 128, 128, 255]), "{:?}", at(&px, w, 60, 20));
    assert!(close(at(&px, w, 90, 70), [255, 255, 255, 255]));
    assert_eq!(r.kept_layers(), 2);
}

#[test]
fn a_masked_group_shows_where_its_base_covers_or_where_it_doesnt_inverted() {
    let Some(gpu) = gpu() else { return };
    let (w, h) = (100, 80);
    // the base: a black square on the left, half transparent at its right column; the member: red
    // all over
    let mut base = Raster::new(w, h);
    fill(&mut base, 10, 10, 39, 40, [0, 0, 0, 255]);
    fill(&mut base, 39, 10, 40, 40, [0, 0, 0, 128]);
    let mut ink = Raster::new(w, h);
    fill(&mut ink, 0, 0, w, h, [255, 0, 0, 255]);
    fn layer(id: u64, pixels: &Raster) -> FrameLayer<'_> {
        FrameLayer {
            nested: None,
            id,
            pixels,
            opacity: 1.0,
            tint: None,
            transform: UNMOVED,
            nearest: false,
            blend: BlendMode::Normal,
        }
    }
    let render = |show_base: bool, inverted: bool| {
        let mut r = Renderer::new(&gpu.device, wgpu::TextureFormat::Rgba8Unorm);
        let frame = Frame {
            canvas: (w, h),
            paper: Some([1.0, 1.0, 1.0]),
            paper_infinite: false,
            layers: vec![Layered::Masked {
                base: vec![Layered::One(layer(1, &base))],
                show_base,
                inverted,
                members: vec![Layered::One(layer(2, &ink))],
                blend: BlendMode::Normal,
            }],
            selection: None,
            revision: 1,
        };
        let out = target(&gpu, w, h);
        let view = out.create_view(&wgpu::TextureViewDescriptor::default());
        gpu.queue.submit([r.render(&gpu.device, &gpu.queue, &frame, &view, (w, h), IDENTITY, [0.0, 0.0, 0.0, 1.0])]);
        r.read_canvas(&gpu).unwrap()
    };
    let (red, white) = ([255, 0, 0, 255], [255, 255, 255, 255]);
    let px = render(false, false);
    assert!(close(at(&px, w, 20, 20), red));
    assert!(close(at(&px, w, 70, 20), white));
    // the soft column: half the red over white
    assert!(close(at(&px, w, 39, 20), [255, 128, 128, 255]), "{:?}", at(&px, w, 39, 20));
    // a shown base under the red changes nothing where the red covers it
    let px = render(true, false);
    assert!(close(at(&px, w, 20, 20), red));
    assert!(close(at(&px, w, 70, 20), white));
    let px = render(false, true);
    assert!(close(at(&px, w, 20, 20), white));
    assert!(close(at(&px, w, 70, 20), red));
}

#[test]
fn layers_and_groups_with_blend_modes_meet_what_is_under_them() {
    let Some(gpu) = gpu() else { return };
    let (w, h) = (100, 80);
    // red on the left half; grey all over on top
    let mut red = Raster::new(w, h);
    fill(&mut red, 0, 0, 50, h, [255, 0, 0, 255]);
    let mut grey = Raster::new(w, h);
    fill(&mut grey, 0, 0, w, h, [128, 128, 128, 255]);
    let mut soft = Raster::new(w, h);
    fill(&mut soft, 60, 0, 70, h, [64, 0, 0, 128]);
    fn layer(id: u64, pixels: &Raster, opacity: f32, blend: BlendMode) -> FrameLayer<'_> {
        FrameLayer { nested: None, id, pixels, opacity, tint: None, transform: UNMOVED, nearest: false, blend }
    }
    let render = |layers: Vec<Layered<FrameLayer<'_>>>| {
        let mut r = Renderer::new(&gpu.device, wgpu::TextureFormat::Rgba8Unorm);
        let frame = Frame {
            canvas: (w, h),
            paper: Some([1.0, 1.0, 1.0]),
            paper_infinite: false,
            layers,
            selection: None,
            revision: 1,
        };
        let out = target(&gpu, w, h);
        let view = out.create_view(&wgpu::TextureViewDescriptor::default());
        gpu.queue.submit([r.render(&gpu.device, &gpu.queue, &frame, &view, (w, h), IDENTITY, [0.0, 0.0, 0.0, 1.0])]);
        r.read_canvas(&gpu).unwrap()
    };
    // grey multiplied onto red and white: dark red and grey
    let px = render(vec![
        Layered::One(layer(1, &red, 1.0, BlendMode::Normal)),
        Layered::One(layer(2, &grey, 1.0, BlendMode::Multiply)),
    ]);
    assert!(close(at(&px, w, 20, 20), [128, 0, 0, 255]), "{:?}", at(&px, w, 20, 20));
    assert!(close(at(&px, w, 80, 20), [128, 128, 128, 255]));
    // the same two as a group at half: the grey multiplies the red only, then half of that over white
    let px = render(vec![Layered::Group {
        items: vec![
            Layered::One(layer(1, &red, 1.0, BlendMode::Normal)),
            Layered::One(layer(2, &grey, 1.0, BlendMode::Multiply)),
        ],
        opacity: 0.5,
        blend: BlendMode::Normal,
        tint: None,
    }]);
    assert!(close(at(&px, w, 20, 20), [191, 128, 128, 255]), "{:?}", at(&px, w, 20, 20));
    assert!(close(at(&px, w, 80, 20), [191, 191, 191, 255]), "{:?}", at(&px, w, 80, 20));
    // a group in Screen over the red, tinted green: green screened onto red and white
    let px = render(vec![
        Layered::One(layer(1, &red, 1.0, BlendMode::Normal)),
        Layered::Group {
            items: vec![Layered::One(layer(2, &grey, 1.0, BlendMode::Normal))],
            opacity: 1.0,
            blend: BlendMode::Screen,
            tint: Some([0.0, 1.0, 0.0]),
        },
    ]);
    assert!(close(at(&px, w, 20, 20), [255, 255, 0, 255]), "{:?}", at(&px, w, 20, 20));
    // a shown soft base with an empty run comes out as it is
    let plain = render(vec![Layered::One(layer(3, &soft, 1.0, BlendMode::Normal))]);
    let masked = render(vec![Layered::Masked {
        base: vec![Layered::One(layer(3, &soft, 1.0, BlendMode::Normal))],
        show_base: true,
        inverted: false,
        members: Vec::new(),
        blend: BlendMode::Normal,
    }]);
    assert!(
        close(at(&masked, w, 65, 20), at(&plain, w, 65, 20)),
        "{:?} {:?}",
        at(&masked, w, 65, 20),
        at(&plain, w, 65, 20)
    );
}

#[test]
fn moved_turned_and_scaled_layers_show_where_their_transform_puts_them() {
    let Some(gpu) = gpu() else { return };
    let (w, h) = (100, 80);
    let mut ink = Raster::new(w, h);
    fill(&mut ink, 10, 10, 20, 20, [0, 0, 0, 255]);
    let render = |transform: [f32; 6]| {
        let mut r = Renderer::new(&gpu.device, wgpu::TextureFormat::Rgba8Unorm);
        let frame = Frame {
            canvas: (w, h),
            paper: Some([1.0, 1.0, 1.0]),
            paper_infinite: false,
            layers: vec![Layered::One(FrameLayer {
                nested: None,
                id: 1,
                pixels: &ink,
                opacity: 1.0,
                tint: None,
                transform,
                nearest: false,
                blend: BlendMode::Normal,
            })],
            selection: None,
            revision: 1,
        };
        let out = target(&gpu, w, h);
        let view = out.create_view(&wgpu::TextureViewDescriptor::default());
        gpu.queue.submit([r.render(&gpu.device, &gpu.queue, &frame, &view, (w, h), IDENTITY, [0.0, 0.0, 0.0, 1.0])]);
        r.read_canvas(&gpu).unwrap()
    };
    let white = [255, 255, 255, 255];
    let black = [0, 0, 0, 255];
    // moved 50 right and 30 down
    let px = render([1.0, 0.0, 0.0, 1.0, 50.0, 30.0]);
    assert!(close(at(&px, w, 65, 45), black));
    assert!(close(at(&px, w, 15, 15), white));
    // turned a quarter clockwise about the origin and moved on: (x, y) shows at (60 - y, x)
    let px = render([0.0, 1.0, -1.0, 0.0, 60.0, 0.0]);
    assert!(close(at(&px, w, 45, 15), black), "{:?}", at(&px, w, 45, 15));
    assert!(close(at(&px, w, 15, 15), white));
    // three times as large: 30..60 each way, its pixels kept as they are
    let px = render([3.0, 0.0, 0.0, 3.0, 0.0, 0.0]);
    assert!(close(at(&px, w, 31, 31), black));
    assert!(close(at(&px, w, 59, 59), black));
    assert!(close(at(&px, w, 61, 61), white));
    // folded flat: gone
    let px = render([0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    assert!(close(at(&px, w, 15, 15), white));
}

#[test]
fn the_canvas_shows_through_the_view_over_the_surround() {
    let Some(gpu) = gpu() else { return };
    let ink = Raster::new(40, 40);
    let mut r = Renderer::new(&gpu.device, wgpu::TextureFormat::Rgba8Unorm);
    let frame = Frame {
        canvas: (40, 40),
        paper: Some([1.0, 1.0, 1.0]),
        paper_infinite: false,
        layers: vec![Layered::One(FrameLayer {
            nested: None,
            id: 7,
            pixels: &ink,
            opacity: 1.0,
            tint: None,
            transform: UNMOVED,
            nearest: false,
            blend: BlendMode::Normal,
        })],
        selection: None,
        revision: 1,
    };
    let (tw, th) = (100, 100);
    let out = target(&gpu, tw, th);
    let view = out.create_view(&wgpu::TextureViewDescriptor::default());
    // twice the size, its corner at (10, 20)
    let map = [2.0, 0.0, 0.0, 2.0, 10.0, 20.0];
    let surround = [20.0 / 255.0, 20.0 / 255.0, 20.0 / 255.0, 1.0];
    gpu.queue.submit([r.render(&gpu.device, &gpu.queue, &frame, &view, (tw, th), map, surround)]);
    let px = read_texture(&gpu, &out, tw, th).unwrap();
    assert!(close(at(&px, tw, 5, 5), [20, 20, 20, 255]));
    assert!(close(at(&px, tw, 50, 60), [255, 255, 255, 255]));
    assert!(close(at(&px, tw, 89, 99), [255, 255, 255, 255]));
    assert!(close(at(&px, tw, 91, 50), [20, 20, 20, 255]));
}

#[test]
fn only_changed_tiles_go_again_and_a_change_shows_even_at_the_same_revision() {
    let Some(gpu) = gpu() else { return };
    let (w, h) = (130, 70);
    let mut ink = Raster::new(w, h);
    let mut r = Renderer::new(&gpu.device, wgpu::TextureFormat::Rgba8Unorm);
    let out = target(&gpu, w, h);
    let view = out.create_view(&wgpu::TextureViewDescriptor::default());
    let draw = |r: &mut Renderer, ink: &Raster, revision: u64| {
        let frame = Frame {
            canvas: (w, h),
            paper: None,
            paper_infinite: false,
            layers: vec![Layered::One(FrameLayer {
                nested: None,
                id: 1,
                pixels: ink,
                opacity: 1.0,
                tint: None,
                transform: UNMOVED,
                nearest: false,
                blend: BlendMode::Normal,
            })],
            selection: None,
            revision,
        };
        gpu.queue.submit([r.render(&gpu.device, &gpu.queue, &frame, &view, (w, h), IDENTITY, [0.0; 4])]);
        r.read_canvas(&gpu).unwrap()
    };
    let first = draw(&mut r, &ink, 1);
    assert_eq!(at(&first, w, 129, 69), [0, 0, 0, 0]);
    fill(&mut ink, 120, 60, 130, 70, [0, 0, 255, 255]);
    let second = draw(&mut r, &ink, 1);
    assert!(close(at(&second, w, 129, 69), [0, 0, 255, 255]));
    // undone: the tile is gone, its texture cleared
    let cleared = Raster::new(w, h);
    let third = draw(&mut r, &cleared, 1);
    assert_eq!(at(&third, w, 129, 69), [0, 0, 0, 0]);
}

#[test]
fn a_layer_moved_past_the_page_shows_over_the_surround_with_the_paper_on_the_page_only() {
    let Some(gpu) = gpu() else { return };
    let (w, h) = (100, 80);
    let mut ink = Raster::new(w, h);
    fill(&mut ink, 10, 30, 30, 70, [0, 0, 255, 255]);
    // moved 40 down: 70..110, across the bottom edge (80)
    let frame = Frame {
        canvas: (w, h),
        paper: Some([1.0, 1.0, 1.0]),
        paper_infinite: false,
        layers: vec![Layered::One(FrameLayer {
            nested: None,
            id: 1,
            pixels: &ink,
            opacity: 1.0,
            tint: None,
            transform: [1.0, 0.0, 0.0, 1.0, 0.0, 40.0],
            nearest: false,
            blend: BlendMode::Normal,
        })],
        selection: None,
        revision: 1,
    };
    let mut r = Renderer::new(&gpu.device, wgpu::TextureFormat::Rgba8Unorm);
    let (tw, th) = (200, 200);
    let out = target(&gpu, tw, th);
    let view = out.create_view(&wgpu::TextureViewDescriptor::default());
    // the page at (50, 50), at its size
    let map = [1.0, 0.0, 0.0, 1.0, 50.0, 50.0];
    let surround = [20.0 / 255.0, 20.0 / 255.0, 20.0 / 255.0, 1.0];
    gpu.queue.submit([r.render(&gpu.device, &gpu.queue, &frame, &view, (tw, th), map, surround)]);
    // the painted tiles (0..64 by 0..80) moved: down to 120
    let (area, all) = r.read_composite(&gpu).unwrap();
    assert_eq!((area.x, area.y, area.width, area.height), (0, 0, 100, 120));
    // past the edge: the layer alone, no paper under it
    assert!(close(at(&all, area.width, 20, 100), [0, 0, 255, 255]));
    assert_eq!(at(&all, area.width, 50, 100), [0, 0, 0, 0]);
    // the page reads back at its size: the paper, the layer's top part
    let page = r.read_canvas(&gpu).unwrap();
    assert_eq!(page.len(), (w * h * 4) as usize);
    assert!(close(at(&page, w, 50, 60), [255, 255, 255, 255]));
    assert!(close(at(&page, w, 20, 75), [0, 0, 255, 255]));
    // on the screen: the stroke below the page, over the surround beside it
    let px = read_texture(&gpu, &out, tw, th).unwrap();
    assert!(close(at(&px, tw, 70, 150), [0, 0, 255, 255]), "{:?}", at(&px, tw, 70, 150));
    assert!(close(at(&px, tw, 100, 150), [20, 20, 20, 255]));
    assert!(close(at(&px, tw, 100, 100), [255, 255, 255, 255]));
    assert!(close(at(&px, tw, 70, 170), [20, 20, 20, 255]));
    // moved back onto the page: the composite is the page again
    let first = *frame.leaves()[0];
    let frame = Frame {
        layers: vec![Layered::One(FrameLayer { nested: None, transform: UNMOVED, ..first })],
        revision: 2,
        ..frame
    };
    gpu.queue.submit([r.render(&gpu.device, &gpu.queue, &frame, &view, (tw, th), map, surround)]);
    let (area, _) = r.read_composite(&gpu).unwrap();
    assert_eq!((area.x, area.y, area.width, area.height), (0, 0, 100, 80));
    let px = read_texture(&gpu, &out, tw, th).unwrap();
    assert!(close(at(&px, tw, 70, 150), [20, 20, 20, 255]));
    assert!(close(at(&px, tw, 70, 110), [0, 0, 255, 255]));
    // a paper that fills everything: its colour round the page in place of the surround, the
    // composite past the page filled too (the layer moved down again over it)
    let frame = Frame {
        paper: Some([1.0, 0.0, 0.0]),
        paper_infinite: true,
        layers: vec![Layered::One(first)],
        revision: 3,
        ..frame
    };
    gpu.queue.submit([r.render(&gpu.device, &gpu.queue, &frame, &view, (tw, th), map, surround)]);
    let (area, all) = r.read_composite(&gpu).unwrap();
    assert!(close(at(&all, area.width, 50, 100), [255, 0, 0, 255]));
    let px = read_texture(&gpu, &out, tw, th).unwrap();
    assert!(close(at(&px, tw, 10, 10), [255, 0, 0, 255]), "{:?}", at(&px, tw, 10, 10));
    assert!(close(at(&px, tw, 100, 100), [255, 0, 0, 255]));
    assert!(close(at(&px, tw, 70, 150), [0, 0, 255, 255]));
}

/// A camera far off the page (a scene's camera flown thousands of pixels away, which the canvas
/// follows while playing): the layers there show on the screen over the paper that fills
/// everything, not the paper alone (the composite was kept within a page of the page, so nothing
/// that far ever showed); back over the page, the page shows as before.
#[test]
fn layers_far_off_the_page_show_where_the_view_follows_a_camera_there() {
    let Some(gpu) = gpu() else { return };
    let (w, h) = (100, 80);
    let mut car = Raster::new(w, h);
    fill(&mut car, 10, 10, 50, 40, [0, 0, 255, 255]);
    let mut home = Raster::new(w, h);
    fill(&mut home, 40, 30, 60, 50, [0, 255, 0, 255]);
    // the car moved 6000 left and 1500 down; another layer on the page
    let layer = |id, pixels, transform| {
        Layered::One(FrameLayer {
            nested: None,
            id,
            pixels,
            opacity: 1.0,
            tint: None,
            transform,
            nearest: false,
            blend: BlendMode::Normal,
        })
    };
    let frame = Frame {
        canvas: (w, h),
        paper: Some([1.0, 0.5, 0.0]),
        paper_infinite: true,
        layers: vec![layer(1, &car, [1.0, 0.0, 0.0, 1.0, -6000.0, 1500.0]), layer(2, &home, UNMOVED)],
        selection: None,
        revision: 1,
    };
    let mut r = Renderer::new(&gpu.device, wgpu::TextureFormat::Rgba8Unorm);
    let (tw, th) = (200, 200);
    let out = target(&gpu, tw, th);
    let view = out.create_view(&wgpu::TextureViewDescriptor::default());
    let surround = [20.0 / 255.0, 20.0 / 255.0, 20.0 / 255.0, 1.0];
    // the view showing (-6050..-5850, 1450..1650) at 1:1: the car's (−5990..−5950, 1510..1540)
    let camera = [1.0, 0.0, 0.0, 1.0, 6050.0, -1450.0];
    gpu.queue.submit([r.render(&gpu.device, &gpu.queue, &frame, &view, (tw, th), camera, surround)]);
    let px = read_texture(&gpu, &out, tw, th).unwrap();
    // the car at (60..100, 60..90) of the screen; the paper round it
    assert!(close(at(&px, tw, 80, 75), [0, 0, 255, 255]), "the car: {:?}", at(&px, tw, 80, 75));
    assert!(close(at(&px, tw, 150, 150), [255, 128, 0, 255]), "the paper: {:?}", at(&px, tw, 150, 150));
    let (area, _) = r.read_composite(&gpu).unwrap();
    assert!(area.x <= -5990 && area.x + area.width as i32 >= -5950, "{area:?}");
    assert!(area.width <= 3 * w && area.height <= 3 * h, "at most three pages: {area:?}");
    // back over the page: the layer there, and the page reads back
    let map = [1.0, 0.0, 0.0, 1.0, 50.0, 50.0];
    let frame = Frame { revision: 2, ..frame };
    gpu.queue.submit([r.render(&gpu.device, &gpu.queue, &frame, &view, (tw, th), map, surround)]);
    let px = read_texture(&gpu, &out, tw, th).unwrap();
    assert!(close(at(&px, tw, 100, 90), [0, 255, 0, 255]), "{:?}", at(&px, tw, 100, 90));
    assert!(close(at(&px, tw, 60, 60), [255, 128, 0, 255]), "{:?}", at(&px, tw, 60, 60));
    let page = r.read_canvas(&gpu).unwrap();
    assert!(close(at(&page, w, 50, 40), [0, 255, 0, 255]));
}

#[test]
fn the_screen_round_a_selection_is_hatched_and_a_layer_can_take_whole_pixels() {
    let Some(gpu) = gpu() else { return };
    let (w, h) = (100, 80);
    let mut ink = Raster::new(w, h);
    fill(&mut ink, 10, 10, 11, 11, [0, 0, 0, 255]);
    // the left half selected
    let mut mask = Raster::new(w, h);
    fill(&mut mask, 0, 0, 50, 80, [0, 0, 0, 255]);
    let (tw, th) = (300, 200);
    let out = target(&gpu, tw, th);
    let view = out.create_view(&wgpu::TextureViewDescriptor::default());
    let surround = [20.0 / 255.0, 20.0 / 255.0, 20.0 / 255.0, 1.0];
    let render = |selection: Option<FrameSelection<'_>>, nearest: bool| {
        let mut r = Renderer::new(&gpu.device, wgpu::TextureFormat::Rgba8Unorm);
        // half a pixel along: whole pixels, or blended
        let transform = [1.0, 0.0, 0.0, 1.0, 0.5, 0.0];
        let frame = Frame {
            canvas: (w, h),
            paper: Some([1.0, 1.0, 1.0]),
            paper_infinite: false,
            layers: vec![Layered::One(FrameLayer {
                nested: None,
                id: 1,
                pixels: &ink,
                opacity: 1.0,
                tint: None,
                transform,
                nearest,
                blend: BlendMode::Normal,
            })],
            selection,
            revision: 1,
        };
        let map = [1.0, 0.0, 0.0, 1.0, 100.0, 60.0];
        gpu.queue.submit([r.render(&gpu.device, &gpu.queue, &frame, &view, (tw, th), map, surround)]);
        (read_texture(&gpu, &out, tw, th).unwrap(), r.read_canvas(&gpu).unwrap())
    };
    let (plain, page) = render(None, true);
    assert_eq!(at(&page, w, 10, 10), [0, 0, 0, 255]);
    let (_, blended) = render(None, false);
    assert!(at(&blended, w, 10, 10)[0] > 60, "{:?}", at(&blended, w, 10, 10));
    let sel = FrameSelection { id: 9, pixels: &mask, transform: UNMOVED, strength: 1.0, time: 0.0 };
    let (hatched, _) = render(Some(sel), true);
    // inside the selection (the page's left half) nothing changes
    for y in 70..130 {
        for x in 105..145 {
            assert_eq!(at(&hatched, tw, x, y), at(&plain, tw, x, y), "{x}, {y}");
        }
    }
    // outside: stripes, lighter on the dark surround and darker on the white paper
    let row = |x0: u32, x1: u32, y: u32| (x0..x1).map(|x| at(&hatched, tw, x, y)[0]).collect::<Vec<u8>>();
    let surround_row = row(0, 90, 20);
    assert!(surround_row.iter().any(|v| *v > 60) && surround_row.iter().any(|v| *v <= 21), "{surround_row:?}");
    let paper_row = row(160, 195, 100);
    assert!(paper_row.iter().any(|v| *v < 220) && paper_row.iter().any(|v| *v >= 254), "{paper_row:?}");
    // as strong as the setting says: none at all at 0
    let none = FrameSelection { strength: 0.0, ..sel };
    let (faint, _) = render(Some(none), true);
    assert_eq!(at(&faint, tw, 30, 20), at(&plain, tw, 30, 20));
}

/// A layer is sent a run of changed tiles at a time along each row of tiles, not tile by tile: a
/// whole 1000 × 600 layer in 10 writes (it was 160), the right and bottom tiles cut to the
/// picture's edge, every pixel where it belongs; then only the runs changed.
#[test]
fn a_layer_is_sent_a_run_of_changed_tiles_at_a_time() {
    use tooncraft_engine::raster::TILE;
    let Some(gpu) = gpu() else { return };
    let (w, h) = (1000u32, 600u32);
    let shade = |x: u32, y: u32, k: u8| [(x % 251) as u8, (y % 241) as u8, k, 255];
    let mut ink = Raster::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let tile = ink.tile_mut(x / TILE, y / TILE).unwrap();
            let at = (((y % TILE) * TILE + x % TILE) * 4) as usize;
            tile.px[at..at + 4].copy_from_slice(&shade(x, y, 1));
        }
    }
    let mut r = Renderer::new(&gpu.device, wgpu::TextureFormat::Rgba8Unorm);
    let draw = |r: &mut Renderer, ink: &Raster, revision: u64| {
        let frame = Frame {
            canvas: (w, h),
            paper: Some([1.0; 3]),
            paper_infinite: false,
            layers: vec![Layered::One(FrameLayer {
                nested: None,
                id: 1,
                pixels: ink,
                opacity: 1.0,
                tint: None,
                transform: UNMOVED,
                nearest: false,
                blend: BlendMode::Normal,
            })],
            selection: None,
            revision,
        };
        let out = target(&gpu, w, h);
        let view = out.create_view(&wgpu::TextureViewDescriptor::default());
        let cmds = r.render(&gpu.device, &gpu.queue, &frame, &view, (w, h), IDENTITY, [0.0, 0.0, 0.0, 1.0]);
        gpu.queue.submit([cmds]);
        r.read_canvas(&gpu).unwrap()
    };
    let px = draw(&mut r, &ink, 1);
    let tiles = w.div_ceil(TILE) * h.div_ceil(TILE);
    println!("a whole {w}×{h} layer: {} writes ({tiles} tile by tile)", r.writes());
    assert_eq!(r.writes(), h.div_ceil(TILE) as usize);
    for (x, y) in [(0, 0), (63, 0), (64, 0), (500, 300), (999, 0), (999, 599), (0, 599), (959, 575), (960, 576)] {
        assert_eq!(at(&px, w, x, y), shade(x, y, 1), "at {x}, {y}");
    }
    // tiles 2, 5 and 6 of the fourth row changed: two runs
    for tx in [2u32, 5, 6] {
        for y in 3 * TILE..4 * TILE {
            for x in tx * TILE..(tx + 1) * TILE {
                let tile = ink.tile_mut(tx, 3).unwrap();
                let at = (((y % TILE) * TILE + x % TILE) * 4) as usize;
                tile.px[at..at + 4].copy_from_slice(&shade(x, y, 9));
            }
        }
    }
    let px = draw(&mut r, &ink, 2);
    assert_eq!(r.writes(), 2);
    assert_eq!(at(&px, w, 2 * TILE + 5, 3 * TILE + 5), shade(2 * TILE + 5, 3 * TILE + 5, 9));
    assert_eq!(at(&px, w, 7 * TILE - 1, 4 * TILE - 1), shade(7 * TILE - 1, 4 * TILE - 1, 9));
    assert_eq!(at(&px, w, 4 * TILE, 3 * TILE), shade(4 * TILE, 3 * TILE, 1));
    // nothing changed: nothing sent
    draw(&mut r, &ink, 3);
    assert_eq!(r.writes(), 0);
}
