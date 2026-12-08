use super::*;
use crate::brush::BlendMode;
use crate::export::psd::{PsdFile, PsdKind, PsdLayer, PsdTimeline, psd_file};
use crate::raster::Raster;

pub(crate) fn layer<'a>(name: &'a str, kind: PsdKind<'a>) -> PsdLayer<'a> {
    PsdLayer {
        name,
        kind,
        opacity: 1.0,
        visible: true,
        blend: Some(BlendMode::Normal),
        clipped: false,
        alpha_locked: false,
        timing: None,
    }
}

#[test]
fn our_own_psd_reads_back_record_by_record() {
    let (w, h) = (6u32, 4u32);
    let mut red = Raster::new(w, h);
    // a half-covering red at (2, 1), premultiplied
    red.paste(2, 1, 1, 1, &[128, 0, 0, 128]);
    let mut blue = Raster::new(w, h);
    blue.paste(0, 0, w, h, &[0, 0, 255, 255].repeat((w * h) as usize));
    let layers = [
        PsdLayer {
            opacity: 0.5,
            blend: Some(BlendMode::Multiply),
            clipped: true,
            ..layer("Rot ä", PsdKind::Pixels(&red))
        },
        layer("Group", PsdKind::GroupStart { open: false, scene: false }),
        PsdLayer { visible: false, alpha_locked: true, ..layer("Blue", PsdKind::Pixels(&blue)) },
        layer("", PsdKind::GroupEnd),
        layer("Paper", PsdKind::Solid([250, 240, 230])),
    ];
    let composite = vec![255u8; (w * h * 4) as usize];
    let bytes = psd_file(&PsdFile {
        width: w,
        height: h,
        app: "Test",
        layers: &layers,
        composite: Some(&composite),
        timeline: PsdTimeline::Still,
        linked: &[],
    });
    let psd = Psd::read(&bytes).unwrap();
    assert_eq!(
        (psd.width, psd.height, psd.depth, psd.channels, psd.mode, psd.big),
        (6, 4, 8, 4, ColourMode::Rgb, false)
    );
    assert!(psd.has_merged_flag());
    assert_eq!(psd.resource(1005).map(<[u8]>::len), Some(16));
    // bottom first
    let names: Vec<&str> = psd.records.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["Paper", "</Layer group>", "Blue", "Group", "Rot ä"]);
    let [paper, end, blue_r, group, red_r] = psd.records.as_slice() else { panic!() };
    assert_eq!(end.divider(), Some(Divider::End));
    assert_eq!(group.divider(), Some(Divider::Start { open: false, blend: Some(*b"norm"), sub: 0 }));
    assert!(blue_r.hidden() && blue_r.flags & 1 == 1 && !red_r.hidden());
    assert_eq!((red_r.opacity, red_r.clipping, &red_r.blend), (127, true, b"mul "));
    assert_eq!(red_r.rect, [1, 2, 2, 3]);
    // every record takes an id, folder ends too
    assert_eq!(red_r.layer_id(), Some(5));
    // straight colour back
    assert_eq!(psd.layer_pixels(red_r).unwrap().unwrap(), [255, 0, 0, 128]);
    let p = psd.layer_pixels(paper).unwrap().unwrap();
    assert_eq!(&p[..4], &[250, 240, 230, 255]);
    assert_eq!(p.len(), (w * h * 4) as usize);
    assert_eq!(psd.layer_pixels(group).unwrap(), None);
    let merged = psd.merged_pixels().unwrap().unwrap();
    assert!(merged.iter().all(|&v| v == 255));
}

#[test]
fn damaged_files_are_refused_and_never_read_past_their_end() {
    assert!(matches!(Psd::read(b""), Err(PsdError::Damaged(_))));
    assert!(matches!(Psd::read(b"8BPS\0\x03"), Err(PsdError::Damaged(_))));
    let mut blue = Raster::new(8, 8);
    blue.paste(0, 0, 8, 8, &[0, 0, 255, 255].repeat(64));
    let layers = [layer("Blue", PsdKind::Pixels(&blue))];
    let bytes = psd_file(&PsdFile {
        width: 8,
        height: 8,
        app: "Test",
        layers: &layers,
        composite: Some(&[0; 256]),
        timeline: PsdTimeline::Still,
        linked: &[],
    });
    // every cut and a flipped byte everywhere: an error or a file, never a crash
    for n in 0..bytes.len() {
        if let Ok(psd) = Psd::read(&bytes[..n]) {
            for r in &psd.records {
                let _ = psd.layer_pixels(r);
            }
            let _ = psd.merged_pixels();
        }
        let mut b = bytes.clone();
        b[n] ^= 0xA5;
        if let Ok(psd) = Psd::read(&b) {
            for r in &psd.records {
                let _ = psd.layer_pixels(r);
                let _ = psd.layer_mask(r);
            }
            let _ = psd.merged_pixels();
        }
    }
}

/// Every PSD and PSB under the folder `TOONCRAFT_PSD_CORPUS` names (files made by other programs,
/// kept outside the repository): read, every layer and the flattened picture decoded. Run with
/// `cargo test -p tooncraft-engine --lib psd_corpus -- --ignored --nocapture`.
#[test]
#[ignore = "needs a folder of PSDs made by other programs"]
fn psd_corpus_reads() {
    let Ok(dir) = std::env::var("TOONCRAFT_PSD_CORPUS") else { return };
    let mut files = Vec::new();
    let mut stack = vec![std::path::PathBuf::from(dir)];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("psd") || x.eq_ignore_ascii_case("psb")) {
                files.push(p);
            }
        }
    }
    files.sort();
    let (mut read, mut failed) = (0, 0);
    for p in &files {
        let bytes = std::fs::read(p).unwrap();
        match Psd::read(&bytes) {
            Ok(psd) => {
                let mut errors = Vec::new();
                for r in &psd.records {
                    if let Err(e) = psd.layer_pixels(r) {
                        errors.push(format!("{}: {e}", r.name));
                    }
                    if let Err(e) = psd.layer_mask(r) {
                        errors.push(format!("{} mask: {e}", r.name));
                    }
                }
                if let Err(e) = psd.merged_pixels() {
                    errors.push(format!("merged: {e}"));
                }
                if errors.is_empty() {
                    read += 1;
                } else {
                    failed += 1;
                }
                println!(
                    "{}: {}x{} {:?} {} bits {} ch, {} records{}{}",
                    p.display(),
                    psd.width,
                    psd.height,
                    psd.mode,
                    psd.depth,
                    psd.channels,
                    psd.records.len(),
                    if psd.big { " PSB" } else { "" },
                    if errors.is_empty() { String::new() } else { format!(" ERRORS {errors:?}") }
                );
                let mut extra = Vec::new();
                for r in &psd.records {
                    if r.block(b"TySh").is_some() {
                        match r.text() {
                            Some(t) => extra.push(format!(
                                "text {:?} {} {} fill {:?} j{} lead {:?} box {:?} t {:?}",
                                t.text, t.font, t.size, t.fill, t.justification, t.leading, t.box_width, t.transform
                            )),
                            None => extra.push("text UNREAD".to_owned()),
                        }
                    }
                    if r.block(b"SoLd").is_some() || r.block(b"PlLd").is_some() || r.block(b"SoLE").is_some() {
                        match r.placed() {
                            Some(p) => extra.push(format!("placed {} {:?}", p.id, p.corners)),
                            None => extra.push("placed UNREAD".to_owned()),
                        }
                    }
                    if r.block(b"vmsk").is_some() || r.block(b"vsms").is_some() {
                        match r.shape(psd.width, psd.height) {
                            Some(s) => extra.push(format!(
                                "shape {} parts fill {:?} stroke {}",
                                s.subpaths.len(),
                                s.fill,
                                s.stroke.is_some()
                            )),
                            None => extra.push(format!(
                                "vector mask {}",
                                r.vector_path(psd.width, psd.height).map_or(0, |p| p.0.len())
                            )),
                        }
                    }
                    if !r.frame_states().is_empty() || r.time_span().is_some() {
                        extra.push(format!("timed {:?} {:?}", r.frame_states().len(), r.time_span()));
                    }
                }
                let files = psd.linked_files();
                if !files.is_empty() {
                    extra.push(format!(
                        "linked {:?}",
                        files
                            .iter()
                            .map(|f| (
                                f.id.clone(),
                                f.name.clone(),
                                String::from_utf8_lossy(&f.kind).into_owned(),
                                f.data.map(<[u8]>::len)
                            ))
                            .collect::<Vec<_>>()
                    ));
                }
                if let Some(a) = psd.frame_animation() {
                    extra.push(format!("frames {:?}", a.frames));
                }
                if let Some(t) = psd.timeline() {
                    extra.push(format!("timeline {:?}", t));
                }
                for e in &extra {
                    println!("    {e}");
                }
            }
            Err(e) => {
                failed += 1;
                println!("{}: NOT READ {e}", p.display());
            }
        }
    }
    println!("{read} read, {failed} failed of {}", files.len());
}

#[test]
fn our_live_text_smart_objects_shapes_and_timing_read_back() {
    use crate::export::psd::{PsdLinked, PsdPaint, PsdPlaced, PsdShape, PsdStroke, PsdText, PsdTextStyle, Timing};
    let (w, h) = (40u32, 30u32);
    let ink = Raster::new(w, h);
    let text = PsdText {
        transform: [2.0, 0.0, 0.0, 2.0, 10.0, 20.5],
        text: "Hi (there)\rok".into(),
        bounds: [-15.0, -10.0, 15.0, 4.0],
        bounding_box: [-14.0, -9.0, 14.0, 3.0],
        style: PsdTextStyle {
            font: "Helvetica".into(),
            size: 12.0,
            line_height: 14.0,
            line_spacing: 1.5,
            letter_spacing: 0.1,
            align: crate::text::TextAlign::Center,
            colour: [1.0, 0.5, 0.0, 1.0],
            stroke_colour: [0.0, 0.0, 1.0, 0.5],
            stroke_width: 0.05,
            runs: vec![11, 3],
        },
    };
    let inner = psd_file(&PsdFile {
        width: 10,
        height: 5,
        app: "Test",
        layers: &[layer("Background", PsdKind::Solid([255; 3]))],
        composite: None,
        timeline: PsdTimeline::Still,
        linked: &[],
    });
    let placed = PsdPlaced {
        file: "FILE-ID".into(),
        layer: "LAYER-ID".into(),
        corners: [5.0, 3.0, 25.0, 3.0, 25.0, 13.0, 5.0, 13.0],
        size: (10, 5),
    };
    let linked = [PsdLinked { id: "FILE-ID".into(), name: "Symbol 1.psd".into(), data: inner.clone() }];
    let shape = PsdShape {
        subpaths: vec![(true, vec![[[10.0, 5.0]; 3], [[30.0, 5.0]; 3], [[20.0, 25.0], [20.0, 25.0], [20.0, 25.0]]])],
        fill: Some(PsdPaint::Solid([255.0, 0.0, 51.0])),
        filled: true,
        size: [20.0, 20.0],
        stroke: Some(PsdStroke {
            paint: PsdPaint::Solid([0.0, 0.0, 255.0]),
            opacity: 0.5,
            width: 3.0,
            cap: crate::brush::LineCap::Round,
            join: crate::brush::LineJoin::Bevel,
            align: crate::vector::StrokeAlign::Inside,
        }),
    };
    let layers = [
        PsdLayer {
            timing: Some(Timing::Frame { own: 2, count: 3, shown: true }),
            ..layer("T", PsdKind::Text(&ink, &text))
        },
        layer("S", PsdKind::Placed(&ink, &placed)),
        PsdLayer { timing: Some(Timing::Span { start: 4, length: 6, fps: 12 }), ..layer("V", PsdKind::Shape(&shape)) },
    ];
    let bytes = psd_file(&PsdFile {
        width: w,
        height: h,
        app: "Test",
        layers: &layers,
        composite: Some(&vec![0; (w * h * 4) as usize]),
        timeline: PsdTimeline::Frames { count: 3, fps: 12 },
        linked: &linked,
    });
    let psd = Psd::read(&bytes).unwrap();
    let [v, s, t] = psd.records.as_slice() else { panic!() };
    // text: its words, style and place
    let p = t.text().unwrap();
    assert_eq!(p.text, "Hi (there)\nok");
    assert_eq!((p.font.as_str(), p.size, p.justification), ("Helvetica", 12.0, 2));
    assert_eq!(p.fill, Some([1.0, 0.5, 0.0, 1.0]));
    let (stroke, width) = p.stroke.unwrap();
    assert_eq!((stroke, width), ([0.0, 0.0, 1.0, 0.5], 0.05));
    assert_eq!(p.leading, Some(21.0));
    assert!((p.tracking - 100.0).abs() < 1e-3);
    assert_eq!(p.transform, [2.0, 0.0, 0.0, 2.0, 10.0, 20.5]);
    assert_eq!(p.bounds, [-15.0, -10.0, 15.0, 4.0]);
    assert_eq!(p.box_width, None);
    // the smart object and the file it shows
    let pl = s.placed().unwrap();
    assert_eq!(pl.id, "FILE-ID");
    assert_eq!(pl.corners, [5.0, 3.0, 25.0, 3.0, 25.0, 13.0, 5.0, 13.0]);
    assert_eq!(pl.size, Some((10.0, 5.0)));
    let files = psd.linked_files();
    assert_eq!(files.len(), 1);
    assert_eq!((files[0].id.as_str(), files[0].name.as_str(), &files[0].kind), ("FILE-ID", "Symbol 1.psd", b"8BPB"));
    assert_eq!(files[0].data, Some(inner.as_slice()));
    let nested = Psd::read(files[0].data.unwrap()).unwrap();
    assert!(!nested.has_merged_flag());
    // the shape
    let sh = v.shape(w, h).unwrap();
    assert_eq!(sh.subpaths.len(), 1);
    let (closed, knots) = &sh.subpaths[0];
    assert!(*closed);
    assert_eq!(knots.len(), 3);
    assert!((knots[2][1][0] - 20.0).abs() < 1e-4 && (knots[2][1][1] - 25.0).abs() < 1e-4);
    assert_eq!(sh.fill, Some(shape::PsdPaintProps::Colour([1.0, 0.0, 0.2])));
    let st = sh.stroke.unwrap();
    assert_eq!((st.paint, st.opacity, st.width), (shape::PsdPaintProps::Colour([0.0, 0.0, 1.0]), 0.5, 3.0));
    assert_eq!(
        (st.cap.as_str(), st.join.as_str(), st.align.as_str()),
        ("strokeStyleRoundCap", "strokeStyleBevelJoin", "strokeStyleAlignInside")
    );
    // timing: the frame animation's frames, a record's states and another's span
    let anim = psd.frame_animation().unwrap();
    assert_eq!((anim.frames.as_slice(), anim.active), ([(1, 8), (2, 8), (3, 8)].as_slice(), Some(2)));
    let states = t.frame_states();
    assert_eq!(states.len(), 2);
    assert_eq!((states[0].shown, states[0].frames.as_slice()), (Some(true), [2].as_slice()));
    assert_eq!((states[1].shown, states[1].frames.as_slice()), (Some(false), [1, 3].as_slice()));
    let span = v.time_span().unwrap();
    assert!((span.start * 12.0 - 4.0).abs() < 1e-9 && span.in_time == 0.0 && (span.out_time * 12.0 - 6.0).abs() < 1e-9);
    assert!(psd.timeline().is_none());
}

/// A layer of a PSD written plainly for tests: its rectangle (top, left, bottom, right), straight
/// RGBA of its size, and its record's fields.
pub(crate) struct RawLayer {
    pub name: String,
    pub rect: [i32; 4],
    pub rgba: Vec<u8>,
    pub blend: [u8; 4],
    pub opacity: u8,
    pub clipping: bool,
    pub flags: u8,
    /// Its mask: rectangle, value outside, values.
    pub mask: Option<([i32; 4], u8, Vec<u8>)>,
    pub blocks: Vec<([u8; 4], Vec<u8>)>,
    /// A fifth channel (a spot colour's).
    pub extra_channel: bool,
}

impl RawLayer {
    pub fn filled(name: &str, rect: [i32; 4], colour: [u8; 4]) -> RawLayer {
        let n = ((rect[2] - rect[0]) * (rect[3] - rect[1])).max(0) as usize;
        RawLayer {
            name: name.to_owned(),
            rect,
            rgba: colour.repeat(n),
            blend: *b"norm",
            opacity: 255,
            clipping: false,
            flags: 0,
            mask: None,
            blocks: Vec::new(),
            extra_channel: false,
        }
    }
}

#[test]
fn a_gradient_fill_is_read_as_the_reference_reads_it() {
    use crate::export::psd::{Value as V, descriptor};
    use shape::{PsdGradientProps, PsdPaintProps, paint};
    let read = |items: &[(&'static str, V)]| {
        let mut bytes = 16u32.to_be_bytes().to_vec();
        bytes.extend_from_slice(&descriptor(items));
        paint(&descriptor::versioned(&bytes).unwrap())
    };
    let rgb = |r: f64, g: f64, b: f64| {
        V::Class("RGBC", vec![("Rd  ", V::Double(r)), ("Grn ", V::Double(g)), ("Bl  ", V::Double(b))])
    };
    let stop = |c: V, at: V| {
        V::Class("Clrt", vec![("Clr ", c), ("Type", V::Enum("Clry", "UsrS")), ("Lctn", at), ("Mdpn", V::Long(50))])
    };
    let opacity =
        |pc: f64, unit: &'static [u8; 4]| V::Class("TrnS", vec![("Opct", V::Unit(unit, pc)), ("Lctn", V::Long(0))]);
    let colours = || {
        V::List(vec![
            stop(rgb(255.0, 0.0, 51.0), V::Long(0)),
            // another colour model, or a place that isn't a whole number: left out
            stop(V::Class("HSBC", vec![("H   ", V::Unit(b"#Ang", 0.0))]), V::Long(100)),
            stop(rgb(0.0, 0.0, 0.0), V::Double(0.5)),
            stop(rgb(0.0, 153.0, 255.0), V::Long(1024)),
            // past the end: the end
            stop(rgb(255.0, 255.0, 255.0), V::Long(9000)),
        ])
    };
    let grad = |opacities: (&'static str, V), intr: Option<f64>| {
        let mut items = vec![("Nm  ", V::Text("Custom".into())), ("GrdF", V::Enum("GrdF", "CstS"))];
        if let Some(i) = intr {
            items.push(("Intr", V::Double(i)));
        }
        items.push(("Clrs", colours()));
        items.push(opacities);
        V::Named("Custom", "Grdn", items)
    };
    // radial, turned 30 degrees counterclockwise, at 150 % (cut at 100), its opacities under `Trns`
    // (the files' key, never read): every stop opaque
    let half = || V::List(vec![opacity(50.0, b"#Prc"), opacity(100.0, b"#Prc")]);
    let g = read(&[
        ("Dthr", V::Bool(false)),
        ("Angl", V::Unit(b"#Ang", 30.0)),
        ("Type", V::Enum("GrdT", "Rdl ")),
        ("Scl ", V::Unit(b"#Prc", 150.0)),
        ("Grad", grad(("Trns", half()), Some(4096.0))),
    ]);
    let Some(PsdPaintProps::Gradient(g)) = g else { panic!("{g:?}") };
    assert!(g.radial);
    assert!((g.turn + 30.0_f32.to_radians()).abs() < 1e-6, "{}", g.turn);
    assert_eq!(g.scale, 1.0);
    let colour = |r: f64, gr: f64, b: f64, a: f32| [(r / 255.0) as f32, (gr / 255.0) as f32, (b / 255.0) as f32, a];
    assert_eq!(
        g.stops,
        [
            (colour(255.0, 0.0, 51.0, 1.0), 0.0),
            (colour(0.0, 153.0, 255.0, 1.0), 0.25),
            (colour(255.0, 255.0, 255.0, 1.0), 1.0)
        ]
    );
    // a list under `TrnS`: each colour stop in turn takes an opacity over 255 (one in another unit
    // passed over); no `Intr`: places over 4096; another kind of gradient linear; an angle in
    // another unit none; no scale 100 %
    let opacities = V::List(vec![opacity(51.0, b"#Prc"), opacity(10.0, b"#Pxl"), opacity(255.0, b"#Prc")]);
    let g = read(&[
        ("Angl", V::Unit(b"#Pxl", 30.0)),
        ("Type", V::Enum("GrdT", "Dmnd")),
        ("Grad", grad(("TrnS", opacities), None)),
    ]);
    let Some(PsdPaintProps::Gradient(g)) = g else { panic!("{g:?}") };
    assert_eq!((g.radial, g.turn, g.scale), (false, 0.0, 1.0));
    let alphas: Vec<f32> = g.stops.iter().map(|(c, _)| c[3]).collect();
    assert_eq!(alphas, [0.2, 1.0, 1.0]);
    assert_eq!(g.stops[1].1, 0.25);
    // `Intr` 0: every place the last (0 over 0 too); a scale of 0 or less none
    let g = read(&[("Scl ", V::Unit(b"#Prc", -5.0)), ("Grad", grad(("Trns", half()), Some(0.0)))]);
    let Some(PsdPaintProps::Gradient(g)) = g else { panic!("{g:?}") };
    let places: Vec<f32> = g.stops.iter().map(|s| s.1).collect();
    assert_eq!((places, g.scale), (vec![1.0, 1.0, 1.0], 0.0));
    // a colour first: the colour (the stroke content's and the fill's form)
    assert_eq!(read(&[("Clr ", rgb(0.0, 0.0, 255.0))]), Some(PsdPaintProps::Colour([0.0, 0.0, 1.0])));
    assert_eq!(read(&[("Nm  ", V::Text("x".into()))]), None);
    // the line: through the middle of the bounds 8..32 x 6..22, the bounds' reach along it times
    // the scale each way (linear), or out from the middle (radial)
    let line = |radial: bool, deg: f32, scale: f32| {
        PsdGradientProps { radial, turn: -deg.to_radians(), scale, stops: Vec::new() }.line([8.0, 6.0], [24.0, 16.0])
    };
    let close = |(a, b): ([f32; 2], [f32; 2]), (c, d): ([f32; 2], [f32; 2])| {
        [a[0] - c[0], a[1] - c[1], b[0] - d[0], b[1] - d[1]].iter().all(|v| v.abs() < 1e-4)
    };
    assert!(close(line(false, 0.0, 1.0), ([8.0, 14.0], [32.0, 14.0])));
    // up the page (90 degrees counterclockwise), half way: 4 of the 8 up from the middle
    assert!(close(line(true, 90.0, 0.5), ([20.0, 14.0], [20.0, 10.0])));
    // corner to corner: the diagonal's reach
    let diagonal = -(16.0_f32.atan2(24.0)).to_degrees();
    assert!(close(line(false, diagonal, 1.0), ([8.0, 6.0], [32.0, 22.0])));
}

/// A PSD written plainly for tests (raw channels, 8 bits).
pub(crate) struct RawPsd {
    pub width: u32,
    pub height: u32,
    pub channels: u16,
    pub mode: u16,
    /// Bottom first.
    pub layers: Vec<RawLayer>,
    /// The flattened picture, straight RGBA (none: zeros).
    pub merged: Option<Vec<u8>>,
    /// The version resource's flattened-picture flag (none: no resource).
    pub has_merged: Option<bool>,
}

impl RawPsd {
    pub fn new(width: u32, height: u32) -> RawPsd {
        RawPsd { width, height, channels: 4, mode: 3, layers: Vec::new(), merged: None, has_merged: None }
    }

    pub fn bytes(&self) -> Vec<u8> {
        let mut out = b"8BPS".to_vec();
        out.extend_from_slice(&1u16.to_be_bytes());
        out.extend_from_slice(&[0; 6]);
        out.extend_from_slice(&self.channels.to_be_bytes());
        out.extend_from_slice(&self.height.to_be_bytes());
        out.extend_from_slice(&self.width.to_be_bytes());
        out.extend_from_slice(&8u16.to_be_bytes());
        out.extend_from_slice(&self.mode.to_be_bytes());
        out.extend_from_slice(&0u32.to_be_bytes());
        let mut res = Vec::new();
        if let Some(flag) = self.has_merged {
            let mut data = 1u32.to_be_bytes().to_vec();
            data.push(u8::from(flag));
            data.extend_from_slice(&[0; 8]);
            data.extend_from_slice(&1u32.to_be_bytes());
            res.extend_from_slice(b"8BIM");
            res.extend_from_slice(&1057u16.to_be_bytes());
            res.extend_from_slice(&[0, 0]);
            res.extend_from_slice(&(data.len() as u32).to_be_bytes());
            res.extend_from_slice(&data);
        }
        out.extend_from_slice(&(res.len() as u32).to_be_bytes());
        out.extend_from_slice(&res);
        let mut section = Vec::new();
        if !self.layers.is_empty() {
            let mut info = (self.layers.len() as i16).to_be_bytes().to_vec();
            let mut data = Vec::new();
            for l in &self.layers {
                let n = l.rgba.len() / 4;
                let mut channels: Vec<(i16, Vec<u8>)> = (0..4)
                    .map(|c| (if c == 3 { -1 } else { c as i16 }, l.rgba.iter().skip(c).step_by(4).copied().collect()))
                    .collect();
                if let Some((_, _, values)) = &l.mask {
                    channels.push((-2, values.clone()));
                }
                if l.extra_channel {
                    channels.push((3, vec![0; n]));
                }
                for v in l.rect {
                    info.extend_from_slice(&v.to_be_bytes());
                }
                info.extend_from_slice(&(channels.len() as u16).to_be_bytes());
                for (id, px) in &channels {
                    info.extend_from_slice(&id.to_be_bytes());
                    info.extend_from_slice(&(px.len() as u32 + 2).to_be_bytes());
                    data.extend_from_slice(&[0, 0]);
                    data.extend_from_slice(px);
                }
                info.extend_from_slice(b"8BIM");
                info.extend_from_slice(&l.blend);
                info.extend_from_slice(&[l.opacity, u8::from(l.clipping), l.flags, 0]);
                let mut extra = Vec::new();
                match &l.mask {
                    Some((rect, default, _)) => {
                        extra.extend_from_slice(&20u32.to_be_bytes());
                        for v in rect {
                            extra.extend_from_slice(&v.to_be_bytes());
                        }
                        extra.extend_from_slice(&[*default, 0, 0, 0]);
                    }
                    None => extra.extend_from_slice(&0u32.to_be_bytes()),
                }
                extra.extend_from_slice(&0u32.to_be_bytes());
                extra.push(l.name.len() as u8);
                extra.extend_from_slice(l.name.as_bytes());
                while extra.len() % 4 != 0 {
                    extra.push(0);
                }
                for (key, d) in &l.blocks {
                    extra.extend_from_slice(b"8BIM");
                    extra.extend_from_slice(key);
                    let mut d = d.clone();
                    if d.len() % 2 == 1 {
                        d.push(0);
                    }
                    extra.extend_from_slice(&(d.len() as u32).to_be_bytes());
                    extra.extend_from_slice(&d);
                }
                info.extend_from_slice(&(extra.len() as u32).to_be_bytes());
                info.extend_from_slice(&extra);
            }
            info.extend_from_slice(&data);
            if info.len() % 2 == 1 {
                info.push(0);
            }
            section.extend_from_slice(&(info.len() as u32).to_be_bytes());
            section.extend_from_slice(&info);
            section.extend_from_slice(&0u32.to_be_bytes());
        }
        out.extend_from_slice(&(section.len() as u32).to_be_bytes());
        out.extend_from_slice(&section);
        // the flattened picture, raw, by channel
        out.extend_from_slice(&[0, 0]);
        let n = (self.width * self.height) as usize;
        let merged = self.merged.clone().unwrap_or_else(|| vec![0; n * 4]);
        for c in 0..usize::from(self.channels.min(4)) {
            out.extend(merged.iter().skip(c).step_by(4).copied());
        }
        out
    }
}

/// Every PSD under `TOONCRAFT_PSD_CORPUS` made a project, its first frame drawn (its paper hidden)
/// and set against the file's own flattened picture: the largest and mean difference each, and
/// how many come within a mean of 1 and 4 levels. Run with `cargo test -p tooncraft-engine --lib
/// psd_corpus -- --ignored --nocapture`.
#[test]
#[ignore = "needs a folder of PSDs made by other programs"]
fn psd_corpus_composites() {
    use crate::export::render::{self, Resampling};
    let Ok(dir) = std::env::var("TOONCRAFT_PSD_CORPUS") else { return };
    let mut files = Vec::new();
    let mut stack = vec![std::path::PathBuf::from(dir)];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("psd") || x.eq_ignore_ascii_case("psb")) {
                files.push(p);
            }
        }
    }
    files.sort();
    // embedded PNGs read (other pictures left out)
    let pictures = |b: &[u8]| crate::projfile::png::decode(b);
    // files of pixels, folders, masks, modes and opacities only (no shapes, text, smart objects,
    // fills, adjustments, effects, artboards or knockouts, which the import changes or leaves out)
    let plain_keys: [&[u8; 4]; 13] = [
        b"vmsk", b"vsms", b"SoLd", b"PlLd", b"SoLE", b"TySh", b"SoCo", b"GdFl", b"PtFl", b"lrFX", b"artb", b"knko",
        b"vscg",
    ];
    let (mut compared, mut within1, mut within4, mut refused, mut failed) = (0usize, 0usize, 0usize, 0, 0);
    let (mut plain, mut plain1, mut plain4) = (0usize, 0usize, 0usize);
    for p in &files {
        let bytes = std::fs::read(p).unwrap();
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        let Ok(psd) = Psd::read(&bytes) else {
            failed += 1;
            println!("{name}: not read");
            continue;
        };
        if let Err(e) = super::build::check(&psd) {
            refused += 1;
            println!("{name}: refused ({e})");
            continue;
        }
        let merged = if psd.has_merged_flag() { psd.merged_pixels().ok().flatten() } else { None };
        let is_plain = psd.records.iter().all(|r| {
            !r.blocks.iter().any(|b| plain_keys.contains(&&b.key) || super::build::adjustment_key(&b.key))
                && &r.blend != b"diss"
                && r.block(b"lfx2").is_none_or(|_| false)
        });
        match super::build::new_project(&bytes, &name, super::build::PsdOptions::default(), &pictures, 0) {
            Err(e) => {
                failed += 1;
                println!("{name}: FAILED {e}");
            }
            Ok((project, imported)) => {
                // a stand-in picture of one colour (some files are made by tools that write none)
                let stand_in =
                    merged.as_ref().is_some_and(|m| m.as_chunks::<4>().0.iter().all(|p| *p == [255, 0, 255, 255]));
                let Some(merged) = merged.filter(|_| psd.timeline().is_none() && !stand_in) else {
                    println!("{name}: imported ({} rows), no picture to compare", project.scenes[0].layers.len());
                    continue;
                };
                if (project.width, project.height) != (psd.width, psd.height) {
                    println!("{name}: imported, shrunk to {}x{}", project.width, project.height);
                    continue;
                }
                // a picture without transparency was flattened onto white: the paper shows then
                let mut scene = project.scenes[0].clone();
                scene.background_visible = psd.channels == 3;
                let canvas = (project.width, project.height);
                let c = project.with_symbols_at(&scene, 1, canvas);
                let ours = render::frame(&c, &project.file, 1, canvas, canvas.0, canvas.1, Resampling::Standard, 2048);
                let mut theirs = merged;
                // TOONCRAFT_PSD_DUMP=<folder> keeps both pictures side by side
                if let Some(dump) = std::env::var_os("TOONCRAFT_PSD_DUMP") {
                    let (w, h) = canvas;
                    let mut both = vec![0u8; (w * 2 * h * 4) as usize];
                    let straight = |px: &[u8]| -> Vec<u8> {
                        px.as_chunks::<4>()
                            .0
                            .iter()
                            .flat_map(|&[r, g, b, a]| {
                                let a16 = u16::from(a);
                                let c = |v: u8| {
                                    (u16::from(v) * 255 + a16 / 2).checked_div(a16).map_or(0, |q| q.min(255) as u8)
                                };
                                [c(r), c(g), c(b), a]
                            })
                            .collect()
                    };
                    let ours_straight = straight(&ours);
                    for y in 0..h as usize {
                        let row = w as usize * 4;
                        both[y * row * 2..y * row * 2 + row].copy_from_slice(&ours_straight[y * row..(y + 1) * row]);
                        both[y * row * 2 + row..(y + 1) * row * 2].copy_from_slice(&theirs[y * row..(y + 1) * row]);
                    }
                    let png = crate::projfile::png::encode(w * 2, h, &both).unwrap();
                    std::fs::write(std::path::Path::new(&dump).join(format!("{name}.png")), png).unwrap();
                }
                // some programs keep the picture's colours laid over white where it is see-through:
                // set against both, the closer counts
                let mut unmatted = theirs.clone();
                for p in unmatted.as_chunks_mut::<4>().0 {
                    let a = f64::from(p[3]) / 255.0;
                    for c in p.iter_mut().take(3) {
                        *c = if a > 0.0 {
                            ((f64::from(*c) - 255.0 * (1.0 - a)) / a).round().clamp(0.0, 255.0) as u8
                        } else {
                            0
                        };
                    }
                }
                super::canvas::premultiply(&mut theirs);
                super::canvas::premultiply(&mut unmatted);
                let measure = |theirs: &[u8]| {
                    let diffs: Vec<u8> = ours.iter().zip(theirs).map(|(a, b)| a.abs_diff(*b)).collect();
                    let max = diffs.iter().copied().max().unwrap_or(0);
                    let mean = diffs.iter().map(|&d| f64::from(d)).sum::<f64>() / diffs.len().max(1) as f64;
                    (max, mean)
                };
                let (a, b) = (measure(&theirs), measure(&unmatted));
                let (max, mean) = if b.1 < a.1 { b } else { a };
                compared += 1;
                within1 += usize::from(mean < 1.0);
                within4 += usize::from(mean < 4.0);
                if is_plain {
                    plain += 1;
                    plain1 += usize::from(mean < 1.0);
                    plain4 += usize::from(mean < 4.0);
                }
                println!(
                    "{name}: max {max} mean {mean:.3}{}{}",
                    if imported.frames { " (frames)" } else { "" },
                    if is_plain { " plain" } else { "" }
                );
            }
        }
    }
    println!(
        "{} files: {compared} compared, {within1} within a mean of 1, {within4} within 4; {refused} refused, {failed} failed",
        files.len()
    );
    println!("of them plain: {plain}, {plain1} within a mean of 1, {plain4} within 4");
}
