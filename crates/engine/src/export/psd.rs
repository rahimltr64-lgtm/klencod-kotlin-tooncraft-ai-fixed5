//! Writing a layered PSD: RGB, 8 bits a channel, version 1. Each layer's pixels go R, G, B and
//! alpha, straight (not premultiplied), cropped to what is painted and packed row by row
//! (PackBits); folders are a start and an end record round what they hold; the flattened picture
//! comes last. Every layer record carries its id, its name in full and a zero reference point;
//! every block of extra information is padded with one to four zero bytes. A frame animation or
//! a video timeline adds its resources and each record's time (as Photoshop's descriptors).
//! Text kept live carries its type tool data beside its pixels, with the file's text engine data
//! after the layers; a smart object carries its placement, the PSD it shows kept once among the
//! file's linked files.

mod engine_data;
mod global_text;
mod placed;
mod type_tool;

pub use placed::{PsdLinked, PsdPlaced};
pub use type_tool::{PsdText, PsdTextStyle};

use crate::brush::{BlendMode, LineCap, LineJoin};
use crate::raster::Raster;
use crate::vector::StrokeAlign;

/// The resolution written, pixels an inch both ways.
pub const DPI: u32 = 72;
/// A folder's end record's name.
pub const GROUP_END_NAME: &str = "</Layer group>";
/// The most records a file holds (its count is a signed 16-bit number).
pub const MAX_RECORDS: usize = 32_767;

/// One layer as a PSD shows it.
pub struct PsdLayer<'a> {
    pub name: &'a str,
    pub kind: PsdKind<'a>,
    pub opacity: f32,
    pub visible: bool,
    /// None: Pass Through (a folder's own; written as Normal on anything else).
    pub blend: Option<BlendMode>,
    /// Clipped to the layer under it.
    pub clipped: bool,
    /// Its transparency kept (only what is painted takes colour).
    pub alpha_locked: bool,
    /// When it shows, in a frame animation or a video timeline.
    pub timing: Option<Timing>,
}

/// A shape as a PSD keeps it: its path (canvas pixels) and how it is filled and stroked.
#[derive(Clone, Debug, PartialEq)]
pub struct PsdShape {
    /// Each part of the path: whether it is closed, and its points, each as the control point
    /// before it, the point, and the control point after it.
    pub subpaths: Vec<(bool, Vec<[[f32; 2]; 3]>)>,
    /// The fill as written (a clear colour's colour, a gradient whatever its stops), none when
    /// there is no paint at all.
    pub fill: Option<PsdPaint>,
    /// Whether the fill shows anything: a colour above 0 alpha, or a gradient with a stop above it.
    pub filled: bool,
    /// The stroke, none when it shows nothing or has no width.
    pub stroke: Option<PsdStroke>,
    /// The width and height of the path's bounds (canvas pixels): what a gradient's scale is
    /// measured against.
    pub size: [f32; 2],
}

/// What a fill or a stroke lays: one colour (0..255 a part) or a gradient.
#[derive(Clone, Debug, PartialEq)]
pub enum PsdPaint {
    Solid([f32; 3]),
    Gradient(PsdGradient),
}

/// A gradient as the PSD gets it: linear or radial, its stops (straight colours, 0..1 a part, and
/// places, in their order) and its line (canvas pixels).
#[derive(Clone, Debug, PartialEq)]
pub struct PsdGradient {
    pub radial: bool,
    pub stops: Vec<([f32; 4], f32)>,
    pub start: [f32; 2],
    pub end: [f32; 2],
}

/// A shape's stroke.
#[derive(Clone, Debug, PartialEq)]
pub struct PsdStroke {
    /// What it lays, and its opacity, 0..1 (a gradient's stops carry their own).
    pub paint: PsdPaint,
    pub opacity: f32,
    /// Its full width, canvas pixels.
    pub width: f32,
    pub cap: LineCap,
    pub join: LineJoin,
    pub align: StrokeAlign,
}

/// When a record shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Timing {
    /// In a frame animation of `count` frames: on its own frame `own` (from 1) only, if `shown`.
    Frame { own: u32, count: u32, shown: bool },
    /// In a video timeline at `fps`: from frame `start` (from 0) for `length` frames.
    Span { start: u32, length: u32, fps: u32 },
}

/// The time a file holds besides its layers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PsdTimeline {
    /// A still picture.
    #[default]
    Still,
    /// A frame animation of `count` frames at `fps`, the last one active.
    Frames { count: u32, fps: u32 },
    /// A video timeline of `total` frames at `fps`.
    Video { total: u32, fps: u32 },
}

pub enum PsdKind<'a> {
    /// Pixels: premultiplied, the canvas's size.
    Pixels(&'a Raster),
    /// Live text: its pixels (as [`PsdKind::Pixels`]) and its type tool data.
    Text(&'a Raster, &'a PsdText),
    /// A smart object: its pixels (as [`PsdKind::Pixels`]) and its placement.
    Placed(&'a Raster, &'a PsdPlaced),
    /// One opaque colour over the whole canvas (the paper).
    Solid([u8; 3]),
    /// A shape kept as a path, filled and stroked (no pixels).
    Shape(&'a PsdShape),
    /// A path layer kept live: its pixels (as [`PsdKind::Pixels`]) and its path, fill and stroke.
    Shaped(&'a Raster, &'a PsdShape),
    /// The start of a folder: the layers after it, up to its [`PsdKind::GroupEnd`], are in it;
    /// `scene` a video timeline's row of clips.
    GroupStart {
        open: bool,
        scene: bool,
    },
    GroupEnd,
}

/// A layered PSD of a canvas `width` × `height`: `layers` top first (a folder as its start, its
/// layers, then its end) and the flattened picture `composite` (premultiplied RGBA, the canvas's
/// size); `app` names the program that wrote it, `timeline` the time it holds.
pub fn psd(
    width: u32,
    height: u32,
    app: &str,
    layers: &[PsdLayer<'_>],
    composite: &[u8],
    timeline: PsdTimeline,
) -> Vec<u8> {
    psd_file(&PsdFile { width, height, app, layers, composite: Some(composite), timeline, linked: &[] })
}

/// What a PSD holds.
pub struct PsdFile<'a> {
    pub width: u32,
    pub height: u32,
    /// The program that wrote it.
    pub app: &'a str,
    /// Top first: a folder as its start, its layers, then its end.
    pub layers: &'a [PsdLayer<'a>],
    /// The flattened picture: premultiplied RGBA, the canvas's size; none for a PSD a smart object
    /// shows (its picture left out).
    pub composite: Option<&'a [u8]>,
    pub timeline: PsdTimeline,
    /// The PSDs its smart objects show.
    pub linked: &'a [PsdLinked],
}

/// The bytes of PSD `f`.
pub fn psd_file(f: &PsdFile<'_>) -> Vec<u8> {
    let PsdFile { width, height, app, layers, composite, timeline, linked } = *f;
    let mut out = Vec::new();
    out.extend_from_slice(b"8BPS");
    put16(&mut out, 1);
    out.extend_from_slice(&[0; 6]);
    // the flattened picture's channels: RGB and alpha
    put16(&mut out, 4);
    put32(&mut out, height);
    put32(&mut out, width);
    put16(&mut out, 8);
    // RGB, no colour mode data
    put16(&mut out, 3);
    put32(&mut out, 0);

    // image resources: what wrote it, the resolution, the next layer id
    let mut resources = Vec::new();
    let mut version = Vec::new();
    put32(&mut version, 1);
    // a flattened picture: none in a PSD a smart object shows
    version.push(u8::from(composite.is_some()));
    unicode(&mut version, app, true);
    unicode(&mut version, app, true);
    put32(&mut version, 1);
    resource(&mut resources, 1057, &version);
    let mut resolution = Vec::new();
    for _ in 0..2 {
        put32(&mut resolution, DPI << 16);
        put16(&mut resolution, 1);
        put16(&mut resolution, 1);
    }
    resource(&mut resources, 1005, &resolution);
    // the pixels' aspect ratio: version 2, square
    let mut aspect = Vec::new();
    put32(&mut aspect, 2);
    aspect.extend_from_slice(&1.0f64.to_be_bytes());
    resource(&mut resources, 1064, &aspect);
    match timeline {
        PsdTimeline::Still => {}
        PsdTimeline::Frames { count, fps } => resource(&mut resources, 4000, &frame_animation(count, fps)),
        PsdTimeline::Video { total, fps } => {
            resource(&mut resources, 1075, &versioned(&video_timeline(total, fps)));
            resource(&mut resources, 1078, &versioned(&onion_skins()));
        }
    }
    let count = layers.len().min(MAX_RECORDS);
    resource(&mut resources, 1044, &u32::try_from(count + 1).unwrap_or(u32::MAX).to_be_bytes());
    put32(&mut out, len32(&resources));
    out.extend_from_slice(&resources);

    // the layers, bottom first: a folder as its end, its layers, then its start
    let mut records = Vec::new();
    let mut channels = Vec::new();
    let mut id = 0u32;
    let mut texts = Vec::new();
    for layer in layers.iter().take(count).rev() {
        // every record its id, a folder's end too
        id += 1;
        let text_index = u32::try_from(texts.len()).unwrap_or(u32::MAX);
        if let PsdKind::Text(_, t) = layer.kind {
            texts.push((id, t));
        }
        record(&mut records, &mut channels, (width, height), layer, id, text_index);
    }
    let mut info = Vec::new();
    put16(&mut info, u16::try_from(count).unwrap_or(0));
    info.extend_from_slice(&records);
    info.extend_from_slice(&channels);
    if info.len() % 2 == 1 {
        info.push(0);
    }
    let mut section = Vec::new();
    put32(&mut section, len32(&info));
    section.extend_from_slice(&info);
    // no global mask
    put32(&mut section, 0);
    // the text engine's data for the live text, then the files the smart objects show
    if !texts.is_empty() {
        tagged(&mut section, b"Txt2", &global_text::global_engine_data(&texts));
    }
    if !linked.is_empty() {
        // the length a multiple of four, the block padded to it
        let files = placed::linked_files(linked);
        let length = len32(&files).next_multiple_of(4);
        section.extend_from_slice(b"8BIMlnk2");
        put32(&mut section, length);
        section.extend_from_slice(&files);
        section.extend(std::iter::repeat_n(0, length.saturating_sub(len32(&files)) as usize));
    }
    put32(&mut out, len32(&section));
    out.extend_from_slice(&section);

    // the flattened picture: four channels, packed, straight colour; in a PSD a smart object
    // shows, every row empty
    put16(&mut out, 1);
    let Some(composite) = composite else {
        out.extend(std::iter::repeat_n(0, 8 * height as usize));
        return out;
    };
    let straight = unpremultiplied(composite);
    let w = width.max(1) as usize;
    let rows: Vec<Vec<Vec<u8>>> = (0..4).map(|c| plane(&straight, c).chunks(w).map(packbits).collect()).collect();
    for plane in &rows {
        for row in plane {
            put16(&mut out, u16::try_from(row.len()).unwrap_or(u16::MAX));
        }
    }
    for plane in &rows {
        for row in plane {
            out.extend_from_slice(row);
        }
    }
    out
}

/// An image resource: its id, an empty name, its size and data (padded to even).
fn resource(out: &mut Vec<u8>, id: u16, data: &[u8]) {
    out.extend_from_slice(b"8BIM");
    put16(out, id);
    put16(out, 0);
    put32(out, len32(data));
    out.extend_from_slice(data);
    if data.len() % 2 == 1 {
        out.push(0);
    }
}

/// The channels of straight RGBA `pixels` (`rect`'s size, row by row), packed, in the order
/// written: R, G, B, then alpha.
fn channel_data(pixels: &[u8], rect: [u32; 4]) -> Vec<(i16, Vec<u8>)> {
    [(0i16, 0usize), (1, 1), (2, 2), (-1, 3)].into_iter().map(|(id, c)| (id, packed(&plane(pixels, c), rect))).collect()
}

/// A layer's record (into `records`) and its channels' pixels (into `channels`) on a canvas
/// `width` × `height`; `id` its layer id, `text_index` its place among the text layers (when it is
/// one).
fn record(
    records: &mut Vec<u8>,
    channels: &mut Vec<u8>,
    (width, height): (u32, u32),
    layer: &PsdLayer<'_>,
    id: u32,
    text_index: u32,
) {
    let end = matches!(layer.kind, PsdKind::GroupEnd);
    let folder = end || matches!(layer.kind, PsdKind::GroupStart { .. });
    let (rect, data): ([u32; 4], Vec<(i16, Vec<u8>)>) = match &layer.kind {
        PsdKind::Pixels(raster)
        | PsdKind::Text(raster, _)
        | PsdKind::Placed(raster, _)
        | PsdKind::Shaped(raster, _) => {
            let r = raster.painted_bounds();
            if r.is_empty() {
                // nothing painted: an empty layer
                ([0; 4], channel_data(&[], [0; 4]))
            } else {
                let rect = [r.x0.max(0) as u32, r.y0.max(0) as u32, r.x1.max(0) as u32, r.y1.max(0) as u32];
                (rect, channel_data(&unpremultiplied(&raster.read_rect(r)), rect))
            }
        }
        // the paper hidden: no pixels
        PsdKind::Solid(_) if !layer.visible => ([0; 4], channel_data(&[], [0; 4])),
        PsdKind::Solid([r, g, b]) => {
            let rect = [0, 0, width, height];
            let pixels = [*r, *g, *b, 255].repeat(width as usize * height as usize);
            (rect, channel_data(&pixels, rect))
        }
        // folders have no channels
        _ => ([0; 4], Vec::new()),
    };
    let [left, top, right, bottom] = rect;
    for v in [top, left, bottom, right] {
        put32(records, v);
    }
    put16(records, u16::try_from(data.len()).unwrap_or(0));
    for (id, bytes) in &data {
        put16(records, *id as u16);
        put32(records, len32(bytes));
    }
    // a folder's end is plain: Normal, whole, shown
    let blend = if end {
        Some(BlendMode::Normal)
    } else if folder {
        layer.blend
    } else {
        Some(layer.blend.unwrap_or(BlendMode::Normal))
    };
    records.extend_from_slice(b"8BIM");
    records.extend_from_slice(blend_key(blend));
    // the opacity cut down to a whole step
    let opacity = if end { 1.0 } else { layer.opacity };
    records.push((opacity.clamp(0.0, 1.0) * 255.0) as u8);
    records.push(u8::from(layer.clipped && !end));
    // bit 3 always; bit 0: transparency kept; bit 1: hidden; bit 4: a folder's or a shape's
    // record, its pixels not what shows
    let shape = matches!(layer.kind, PsdKind::Shape(_) | PsdKind::Shaped(..));
    let mut flags = 8;
    if layer.alpha_locked && !end {
        flags |= 1;
    }
    if !layer.visible {
        flags |= 2;
    }
    if folder || shape {
        flags |= 16;
    }
    records.push(flags);
    records.push(0);
    let mut extra = Vec::new();
    // no mask
    put32(&mut extra, 0);
    // blending ranges: the grey and every channel through, black to white
    put32(&mut extra, u32::try_from((data.len() + 1) * 8).unwrap_or(0));
    for _ in 0..=data.len() {
        extra.extend_from_slice(&[0, 0, 255, 255, 0, 0, 255, 255]);
    }
    let name = if end { GROUP_END_NAME } else { layer.name };
    // the name in UTF-8, cut at 255 bytes, padded so its length byte and it make a multiple of four
    let bytes = name.as_bytes();
    let short = bytes.get(..bytes.len().min(255)).unwrap_or_default();
    extra.push(short.len() as u8);
    extra.extend_from_slice(short);
    while extra.len() % 4 != 0 {
        extra.push(0);
    }
    // every record: its full name, its id and no sheet colour first
    let mut luni = Vec::new();
    unicode(&mut luni, name, false);
    tagged(&mut extra, b"luni", &luni);
    tagged(&mut extra, b"lyid", &id.to_be_bytes());
    if end {
        if let Some(t) = layer.timing {
            tagged(&mut extra, b"shmd", &metadata(t, id));
        }
        tagged(&mut extra, b"lsct", &3u32.to_be_bytes());
        tagged(&mut extra, b"lnsr", b"lset");
        tagged(&mut extra, b"lclr", &[0; 8]);
    } else {
        tagged(&mut extra, b"lclr", &[0; 8]);
        if let PsdKind::Text(_, t) = layer.kind {
            tagged(&mut extra, b"TySh", &type_tool::type_tool(t, text_index));
        }
        if let PsdKind::Placed(_, p) = layer.kind {
            tagged(&mut extra, b"SoLd", &placed::smart_object(p));
            tagged(&mut extra, b"PlLd", &placed::placed_layer(p));
        }
        if let PsdKind::Shape(shape) | PsdKind::Shaped(_, shape) = layer.kind {
            // the fill, then the outline, then the stroke style
            match &shape.fill {
                Some(PsdPaint::Gradient(g)) => {
                    tagged(&mut extra, b"GdFl", &versioned(&descriptor(&gradient_fill(g, shape.size))));
                }
                Some(PsdPaint::Solid(c)) => tagged(&mut extra, b"SoCo", &versioned(&descriptor(&[("Clr ", rgb(*c))]))),
                None => tagged(&mut extra, b"SoCo", &versioned(&descriptor(&[("Clr ", rgb([0.0; 3]))]))),
            }
            tagged(&mut extra, b"vmsk", &vector_mask(shape, width, height));
            // the stroke style only for a stroke that shows (its fill switch then with it)
            if let Some(stroke) = &shape.stroke {
                tagged(&mut extra, b"vstk", &versioned(&stroke_style(shape, stroke)));
            }
        }
        if let Some(t) = layer.timing {
            tagged(&mut extra, b"shmd", &metadata(t, id));
        }
        // what kind of record it is: a folder's start (open or closed), else a layer (its mode;
        // the paper, which has none, the kind alone)
        match layer.kind {
            PsdKind::GroupStart { open, scene } => {
                tagged(&mut extra, b"lsct", &divider(if open { 1 } else { 2 }, blend, scene));
            }
            PsdKind::Solid(_) => tagged(&mut extra, b"lsct", &0u32.to_be_bytes()),
            _ => tagged(&mut extra, b"lsct", &divider(0, blend, false)),
        }
    }
    // the reference point: none
    tagged(&mut extra, b"fxrp", &[0; 16]);
    put32(records, len32(&extra));
    records.extend_from_slice(&extra);
    for (_, bytes) in data {
        channels.extend_from_slice(&bytes);
    }
}

/// A folder divider's data: its kind (1 open, 2 closed, 3 the end), its mode and, for a video
/// timeline's row of clips, its sub-kind 1.
fn divider(kind: u32, blend: Option<BlendMode>, scene: bool) -> Vec<u8> {
    let mut out = kind.to_be_bytes().to_vec();
    out.extend_from_slice(b"8BIM");
    out.extend_from_slice(blend_key(blend));
    if scene {
        out.extend_from_slice(&1u32.to_be_bytes());
    }
    out
}

/// A value in a descriptor.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Long(i32),
    Double(f64),
    Bool(bool),
    Text(String),
    /// Raw data (`tdta`): its length, then its bytes.
    Raw(Vec<u8>),
    /// A nested descriptor (class `null`).
    Object(Vec<(&'static str, Value)>),
    /// A nested descriptor of a class.
    Class(&'static str, Vec<(&'static str, Value)>),
    /// A nested descriptor with a name, of a class.
    Named(&'static str, &'static str, Vec<(&'static str, Value)>),
    List(Vec<Value>),
    /// A choice: its type and value.
    Enum(&'static str, &'static str),
    /// A number in a unit (`#Pxl`, `#Prc`, `#Pnt`...).
    Unit(&'static [u8; 4], f64),
}

/// A key: a four-letter one as a zero length and its letters, a longer one as its length and
/// letters.
fn key(out: &mut Vec<u8>, k: &str) {
    put32(out, if k.len() == 4 { 0 } else { u32::try_from(k.len()).unwrap_or(0) });
    out.extend_from_slice(k.as_bytes());
}

/// A value's type and data.
fn value(out: &mut Vec<u8>, v: &Value) {
    match v {
        Value::Long(n) => {
            out.extend_from_slice(b"long");
            out.extend_from_slice(&n.to_be_bytes());
        }
        Value::Double(d) => {
            out.extend_from_slice(b"doub");
            out.extend_from_slice(&d.to_be_bytes());
        }
        Value::Bool(b) => {
            out.extend_from_slice(b"bool");
            out.push(u8::from(*b));
        }
        Value::Text(s) => {
            out.extend_from_slice(b"TEXT");
            unicode(out, s, true);
        }
        Value::Raw(bytes) => {
            out.extend_from_slice(b"tdta");
            put32(out, len32(bytes));
            out.extend_from_slice(bytes);
        }
        Value::Object(items) => {
            out.extend_from_slice(b"Objc");
            out.extend_from_slice(&descriptor(items));
        }
        Value::Class(class, items) => {
            out.extend_from_slice(b"Objc");
            out.extend_from_slice(&classed(class, items));
        }
        Value::Named(name, class, items) => {
            out.extend_from_slice(b"Objc");
            out.extend_from_slice(&named(name, class, items));
        }
        Value::Enum(kind, v) => {
            out.extend_from_slice(b"enum");
            key(out, kind);
            key(out, v);
        }
        Value::Unit(unit, v) => {
            out.extend_from_slice(b"UntF");
            out.extend_from_slice(*unit);
            out.extend_from_slice(&v.to_be_bytes());
        }
        Value::List(items) => {
            out.extend_from_slice(b"VlLs");
            put32(out, u32::try_from(items.len()).unwrap_or(0));
            for item in items {
                value(out, item);
            }
        }
    }
}

/// A descriptor: an empty name (its terminator counted), the class `null`, and its items.
pub fn descriptor(items: &[(&'static str, Value)]) -> Vec<u8> {
    classed("null", items)
}

/// A descriptor of class `class`: an empty name (its terminator counted), the class, and its items.
fn classed(class: &str, items: &[(&'static str, Value)]) -> Vec<u8> {
    named("", class, items)
}

/// A descriptor named `name` (its terminator counted) of class `class`, and its items.
fn named(name: &str, class: &str, items: &[(&'static str, Value)]) -> Vec<u8> {
    let mut out = Vec::new();
    unicode(&mut out, name, true);
    key(&mut out, class);
    put32(&mut out, u32::try_from(items.len()).unwrap_or(0));
    for (k, v) in items {
        key(&mut out, k);
        value(&mut out, v);
    }
    out
}

/// A descriptor with its version (16) first.
fn versioned(descriptor: &[u8]) -> Vec<u8> {
    let mut out = 16u32.to_be_bytes().to_vec();
    out.extend_from_slice(descriptor);
    out
}

/// A time as a fraction of `fps` x 100: `frames` frames.
fn timecode(frames: i64, fps: u32) -> Value {
    let n = i32::try_from(frames.saturating_mul(100)).unwrap_or(i32::MAX);
    let d = i32::try_from(u64::from(fps.max(1)) * 100).unwrap_or(i32::MAX);
    Value::Object(vec![("numerator", Value::Long(n)), ("denominator", Value::Long(d))])
}

/// A colour (0..255 a part) as a descriptor's RGB colour.
fn rgb([r, g, b]: [f32; 3]) -> Value {
    let part = |v: f32| Value::Double(f64::from(v.clamp(0.0, 255.0)));
    Value::Class("RGBC", vec![("Rd  ", part(r)), ("Grn ", part(g)), ("Bl  ", part(b))])
}

/// A shape's path as a vector mask: its version 3, no flags, the fill rule records, then each part's
/// length record and points (each the control before, the point and the control after, as
/// fractions of the canvas's height and width in 8.24 fixed point).
fn vector_mask(shape: &PsdShape, width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::new();
    put32(&mut out, 3);
    put32(&mut out, 0);
    let record = |out: &mut Vec<u8>, selector: u16, data: &[u8]| {
        put16(out, selector);
        out.extend_from_slice(data);
        out.extend(std::iter::repeat_n(0, 24 - data.len().min(24)));
    };
    record(&mut out, 6, &[]);
    record(&mut out, 8, &[]);
    let fixed = |v: f32, side: u32| ((v / side.max(1) as f32) * 16_777_216.0).round() as i32;
    for (closed, points) in &shape.subpaths {
        let count = u16::try_from(points.len()).unwrap_or(u16::MAX);
        record(&mut out, if *closed { 0 } else { 3 }, &count.to_be_bytes());
        for knot in points {
            let mut data = Vec::new();
            for [x, y] in knot {
                data.extend_from_slice(&fixed(*y, height).to_be_bytes());
                data.extend_from_slice(&fixed(*x, width).to_be_bytes());
            }
            // a smooth point (its controls in a line through it) linked, else not
            let [a, p, b] = knot;
            let cross = (a[0] - p[0]) * (b[1] - p[1]) - (a[1] - p[1]) * (b[0] - p[0]);
            let linked = cross.abs() < 1e-3 && a != p && b != p;
            let selector = match (*closed, linked) {
                (true, true) => 1,
                (true, false) => 2,
                (false, true) => 4,
                (false, false) => 5,
            };
            record(&mut out, selector, &data);
        }
    }
    out
}

/// A shape's stroke style for its stroke `s`: stroked, whether it is filled, the stroke's width,
/// ends, corners, side of the path, opacity and colour.
fn stroke_style(shape: &PsdShape, s: &PsdStroke) -> Vec<u8> {
    let cap = match s.cap {
        LineCap::Butt => "strokeStyleButtCap",
        LineCap::Round => "strokeStyleRoundCap",
        LineCap::Square => "strokeStyleSquareCap",
    };
    let join = match s.join {
        LineJoin::Miter => "strokeStyleMiterJoin",
        LineJoin::Round => "strokeStyleRoundJoin",
        LineJoin::Bevel => "strokeStyleBevelJoin",
    };
    let align = match s.align {
        StrokeAlign::Inside => "strokeStyleAlignInside",
        StrokeAlign::Center => "strokeStyleAlignCenter",
        StrokeAlign::Outside => "strokeStyleAlignOutside",
    };
    // a gradient stroke at full opacity, its stops carrying their own
    let (content, opacity) = match &s.paint {
        PsdPaint::Solid(c) => (Value::Class("solidColorLayer", vec![("Clr ", rgb(*c))]), s.opacity.clamp(0.0, 1.0)),
        PsdPaint::Gradient(g) => (Value::Class("gradientLayer", gradient_fill(g, shape.size)), 1.0),
    };
    classed(
        "strokeStyle",
        &[
            ("strokeStyleVersion", Value::Long(2)),
            ("strokeEnabled", Value::Bool(true)),
            ("fillEnabled", Value::Bool(shape.filled)),
            ("strokeStyleLineWidth", Value::Unit(b"#Pxl", f64::from(s.width))),
            ("strokeStyleLineDashOffset", Value::Unit(b"#Pnt", 0.0)),
            ("strokeStyleMiterLimit", Value::Double(10.0)),
            ("strokeStyleLineCapType", Value::Enum("strokeStyleLineCapType", cap)),
            ("strokeStyleLineJoinType", Value::Enum("strokeStyleLineJoinType", join)),
            ("strokeStyleLineAlignment", Value::Enum("strokeStyleLineAlignment", align)),
            ("strokeStyleScaleLock", Value::Bool(false)),
            ("strokeStyleStrokeAdjust", Value::Bool(false)),
            ("strokeStyleLineDashSet", Value::List(Vec::new())),
            ("strokeStyleBlendMode", Value::Enum("BlnM", "Nrml")),
            ("strokeStyleOpacity", Value::Unit(b"#Prc", f64::from(opacity * 100.0))),
            ("strokeStyleContent", content),
            ("strokeStyleResolution", Value::Double(f64::from(DPI))),
        ],
    )
}

/// The half of the extent of a box `size` (width and height) along a line turned `angle` (radians)
/// through its middle: how far from its middle the line meets its edge.
pub(crate) fn half_extent(angle: f32, [w, h]: [f32; 2]) -> f32 {
    use std::f32::consts::{FRAC_PI_2, PI, TAU};
    // the turn folded into the first quarter
    let mut a = angle % TAU;
    if a < 0.0 {
        a += TAU;
    }
    if a > FRAC_PI_2 {
        a = if a <= PI {
            PI - a
        } else if a <= PI + FRAC_PI_2 {
            a - PI
        } else {
            TAU - a
        };
    }
    let across = (w * 0.5) / a.cos().abs();
    let up = (h * 0.5) / a.sin().abs();
    across.min(up)
}

/// A gradient as a gradient fill's settings (`GdFl`, or a stroke's gradient content) for a shape
/// whose path's bounds are `size`: no dither, smooth, its angle (degrees, counterclockwise), linear
/// or radial, aligned with the layer, its scale (its length over the bounds' extent along it: the
/// whole extent for a linear one, half of it for a radial one), and its stops: the colours at 8
/// bits, the opacities, each at its place over 4096, midpoints at 50.
fn gradient_fill(g: &PsdGradient, size: [f32; 2]) -> Vec<(&'static str, Value)> {
    let (dx, dy) = (g.end[0] - g.start[0], g.end[1] - g.start[1]);
    let turn = dy.atan2(dx);
    let angle = if turn.is_finite() { -turn * 180.0 / 3.141_592_5 } else { 0.0 };
    let extent = half_extent(turn, size) * if g.radial { 1.0 } else { 2.0 };
    let scale = dx.hypot(dy) / extent.max(1.192_092_9e-7) * 100.0;
    let byte = |v: f32| -> f64 {
        if v <= 0.0 {
            0.0
        } else if v >= 1.0 {
            255.0
        } else {
            f64::from((v * 255.0).trunc())
        }
    };
    let place = |at: f32| Value::Long((at * 4096.0) as i32);
    let colours = g
        .stops
        .iter()
        .map(|([r, gr, b, _], at)| {
            let clr = vec![
                ("Rd  ", Value::Double(byte(*r))),
                ("Grn ", Value::Double(byte(*gr))),
                ("Bl  ", Value::Double(byte(*b))),
            ];
            Value::Class(
                "Clrt",
                vec![
                    ("Clr ", Value::Class("RGBC", clr)),
                    ("Type", Value::Enum("Clry", "UsrS")),
                    ("Lctn", place(*at)),
                    ("Mdpn", Value::Long(50)),
                ],
            )
        })
        .collect();
    let opacities = g
        .stops
        .iter()
        .map(|([.., a], at)| {
            Value::Class(
                "TrnS",
                vec![
                    ("Opct", Value::Unit(b"#Prc", f64::from(a.clamp(0.0, 1.0) * 100.0))),
                    ("Lctn", place(*at)),
                    ("Mdpn", Value::Long(50)),
                ],
            )
        })
        .collect();
    let finite = |v: f32| if v.is_finite() { f64::from(v) } else { 0.0 };
    vec![
        ("Dthr", Value::Bool(false)),
        ("gradientsInterpolationMethod", Value::Enum("gradientInterpolationMethodType", "Smoo")),
        ("Angl", Value::Unit(b"#Ang", finite(angle))),
        ("Type", Value::Enum("GrdT", if g.radial { "Rdl " } else { "Lnr " })),
        ("Algn", Value::Bool(true)),
        ("Scl ", Value::Unit(b"#Prc", finite(scale))),
        (
            "Grad",
            Value::Named(
                GRADIENT_NAME,
                "Grdn",
                vec![
                    ("Nm  ", Value::Text(GRADIENT_NAME.to_owned())),
                    ("GrdF", Value::Enum("GrdF", "CstS")),
                    ("Intr", Value::Double(4096.0)),
                    ("Clrs", Value::List(colours)),
                    ("Trns", Value::List(opacities)),
                ],
            ),
        ),
    ]
}

/// The name a written gradient goes by.
const GRADIENT_NAME: &str = "Custom";

/// A whole number as a long.
fn long(v: u32) -> Value {
    Value::Long(i32::try_from(v).unwrap_or(i32::MAX))
}

/// A frame animation's resource: its frames (each lasting a whole number of hundredths of a second
/// at `fps`) and its one set of them, the last frame active.
fn frame_animation(count: u32, fps: u32) -> Vec<u8> {
    let delay = 100 / fps.max(1);
    let frames = (1..=count)
        .map(|k| Value::Object(vec![("FrID", long(k)), ("FrDl", long(delay)), ("FrGA", Value::Double(90.0))]))
        .collect();
    let set = Value::Object(vec![
        ("FsID", Value::Long(0)),
        ("AFrm", long(count.saturating_sub(1))),
        ("FsFr", Value::List((1..=count).map(long).collect())),
        ("LCnt", Value::Long(0)),
    ]);
    let anim = versioned(&descriptor(&[
        ("AFSt", Value::Long(0)),
        ("FrIn", Value::List(frames)),
        ("FSts", Value::List(vec![set])),
    ]));
    let mut ands = Vec::new();
    ands.extend_from_slice(b"8BIMAnDs");
    put32(&mut ands, len32(&anim).next_multiple_of(4));
    ands.extend_from_slice(&anim);
    while ands.len() % 4 != 0 {
        ands.push(0);
    }
    let mut out = Vec::new();
    out.extend_from_slice(b"maniIRFR");
    put32(&mut out, len32(&ands));
    out.extend_from_slice(&ands);
    // the roll: eight bytes said, twenty written
    out.extend_from_slice(b"8BIMRoll");
    put32(&mut out, 8);
    out.extend_from_slice(&[0; 20]);
    out
}

/// A video timeline's resource: `total` frames at `fps`, one track.
fn video_timeline(total: u32, fps: u32) -> Vec<u8> {
    let total = i64::from(total);
    let track = Value::Object(vec![
        ("groupID", Value::Long(0)),
        ("muted", Value::Bool(false)),
        ("audioClipList", Value::List(Vec::new())),
    ]);
    descriptor(&[
        ("Vrsn", Value::Long(1)),
        ("enab", Value::Bool(true)),
        ("frameStep", timecode(1, fps)),
        ("frameRate", Value::Double(f64::from(fps))),
        ("time", timecode(0, fps)),
        ("duration", timecode(total, fps)),
        ("workInTime", timecode(0, fps)),
        ("workOutTime", timecode(total, fps)),
        ("LCnt", Value::Long(0)),
        ("globalTrackList", Value::List(vec![track])),
        ("hasMotion", Value::Bool(false)),
    ])
}

/// The onion skin's resource: off, five frames each way.
fn onion_skins() -> Vec<u8> {
    descriptor(&[
        ("Vrsn", Value::Long(1)),
        ("enab", Value::Bool(false)),
        ("numBefore", Value::Long(5)),
        ("numAfter", Value::Long(5)),
        ("Spcn", Value::Long(1)),
        ("minOpacity", Value::Long(25)),
        ("maxOpacity", Value::Long(50)),
        ("BlnM", Value::Long(7)),
    ])
}

/// A record's time (`shmd`): one item, its frames shown and hidden in a frame animation, or its
/// span in a video timeline; `id` the record's layer id.
fn metadata(t: Timing, id: u32) -> Vec<u8> {
    let (tag, d) = match t {
        Timing::Frame { own, count, shown } => {
            let own_state = Value::Object(vec![("enab", Value::Bool(shown)), ("FrLs", Value::List(vec![long(own)]))]);
            let mut states = vec![own_state];
            let others: Vec<Value> = (1..=count).filter(|k| *k != own).map(long).collect();
            if !others.is_empty() {
                states.push(Value::Object(vec![("enab", Value::Bool(false)), ("FrLs", Value::List(others))]));
            }
            (b"mlst", descriptor(&[("LaID", long(id)), ("LaSt", Value::List(states))]))
        }
        Timing::Span { start, length, fps } => {
            let (start, length) = (i64::from(start), i64::from(length));
            let scope = Value::Object(vec![
                ("Vrsn", Value::Long(1)),
                ("Strt", timecode(start, fps)),
                ("duration", timecode(length, fps)),
                ("inTime", timecode(0, fps)),
                ("outTime", timecode(length, fps)),
            ]);
            let items = [
                ("Vrsn", Value::Long(1)),
                ("timeScope", scope),
                ("autoScope", Value::Bool(true)),
                ("audioLevel", Value::Double(1.0)),
                ("LyrI", long(id)),
            ];
            (b"tmln", descriptor(&items))
        }
    };
    let data = versioned(&d);
    let mut out = Vec::new();
    put32(&mut out, 1);
    out.extend_from_slice(b"8BIM");
    out.extend_from_slice(tag);
    // not copied with the sheet, then padding
    out.extend_from_slice(&[0; 4]);
    put32(&mut out, len32(&data));
    out.extend_from_slice(&data);
    out
}

/// A block of extra information: its key, its length and data, then one to four zero bytes (the
/// length counting them).
fn tagged(out: &mut Vec<u8>, key: &[u8; 4], data: &[u8]) {
    let pad = (4 - data.len() % 4) % 4;
    out.extend_from_slice(b"8BIM");
    out.extend_from_slice(key);
    put32(out, u32::try_from(data.len() + pad).unwrap_or(u32::MAX));
    out.extend_from_slice(data);
    out.extend(std::iter::repeat_n(0, pad));
}

/// A string as UTF-16 with its count first (and a terminator when `ended`, counted).
fn unicode(out: &mut Vec<u8>, s: &str, ended: bool) {
    let mut units: Vec<u16> = s.encode_utf16().collect();
    if ended {
        units.push(0);
    }
    put32(out, u32::try_from(units.len()).unwrap_or(0));
    for u in units {
        put16(out, u);
    }
}

/// Premultiplied RGBA made straight, as PSDs keep colour.
fn unpremultiplied(rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rgba.len());
    for &[r, g, b, a] in rgba.as_chunks::<4>().0 {
        let s =
            |v: u8| if a == 0 { 0 } else { ((u32::from(v) * 255 + u32::from(a) / 2) / u32::from(a)).min(255) as u8 };
        out.extend([s(r), s(g), s(b), a]);
    }
    out
}

/// One byte of every pixel.
fn plane(rgba: &[u8], c: usize) -> Vec<u8> {
    rgba.as_chunks::<4>().0.iter().map(|p| p.get(c).copied().unwrap_or(0)).collect()
}

/// A channel's pixels in `rect`, packed row by row with their sizes first.
fn packed(plane: &[u8], [left, top, right, bottom]: [u32; 4]) -> Vec<u8> {
    let w = right.saturating_sub(left) as usize;
    let mut out = Vec::new();
    put16(&mut out, 1);
    if w == 0 || bottom <= top {
        return out;
    }
    let rows: Vec<Vec<u8>> = plane.chunks(w).take((bottom - top) as usize).map(packbits).collect();
    for row in &rows {
        put16(&mut out, u16::try_from(row.len()).unwrap_or(u16::MAX));
    }
    for row in rows {
        out.extend_from_slice(&row);
    }
    out
}

/// PackBits: runs of three or more of a byte repeated, other bytes as they are, at most 128 a
/// packet.
fn packbits(row: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(row.len() + row.len() / 128 + 1);
    let mut i = 0;
    while i < row.len() {
        let Some(&b) = row.get(i) else { break };
        let run = row.get(i..).map_or(1, |rest| rest.iter().take(128).take_while(|&&v| v == b).count());
        if run >= 3 {
            out.push((1 - run as i16) as u8);
            out.push(b);
            i += run;
        } else {
            // up to the next run of three or the packet's limit
            let start = i;
            while i < row.len() && i - start < 128 {
                if row.get(i..i + 3).is_some_and(|w| w.iter().all(|v| Some(v) == w.first())) {
                    break;
                }
                i += 1;
            }
            out.push((i - start - 1) as u8);
            out.extend_from_slice(row.get(start..i).unwrap_or_default());
        }
    }
    out
}

/// The four letters a PSD names a mode by: Pass Through (none) as `pass`; the modes it lacks as
/// Normal.
fn blend_key(mode: Option<BlendMode>) -> &'static [u8; 4] {
    let Some(mode) = mode else { return b"pass" };
    match mode {
        BlendMode::Normal | BlendMode::Height | BlendMode::LinearHeight | BlendMode::Erase => b"norm",
        BlendMode::Darken => b"dark",
        BlendMode::Multiply => b"mul ",
        BlendMode::ColorBurn => b"idiv",
        BlendMode::LinearBurn => b"lbrn",
        BlendMode::DarkerColor => b"dkCl",
        BlendMode::Lighten => b"lite",
        BlendMode::Screen => b"scrn",
        BlendMode::ColorDodge => b"div ",
        BlendMode::Add => b"lddg",
        BlendMode::LighterColor => b"lgCl",
        BlendMode::Overlay => b"over",
        BlendMode::SoftLight => b"sLit",
        BlendMode::HardLight => b"hLit",
        BlendMode::VividLight => b"vLit",
        BlendMode::LinearLight => b"lLit",
        BlendMode::PinLight => b"pLit",
        BlendMode::HardMix => b"hMix",
        BlendMode::Difference => b"diff",
        BlendMode::Exclusion => b"smud",
        BlendMode::Subtract => b"fsub",
        BlendMode::Divide => b"fdiv",
        BlendMode::Hue => b"hue ",
        BlendMode::Saturation => b"sat ",
        BlendMode::Color => b"colr",
        BlendMode::Luminosity => b"lum ",
    }
}

fn len32(b: &[u8]) -> u32 {
    u32::try_from(b.len()).unwrap_or(u32::MAX)
}

fn put16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_be_bytes());
}

fn put32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_be_bytes());
}

#[cfg(test)]
pub(crate) mod tests;
