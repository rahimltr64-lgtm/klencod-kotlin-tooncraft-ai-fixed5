//! Shape layers: a record's vector mask (`vmsk` or `vsms`: its path's parts and points), its fill
//! (`SoCo`, `GdFl`, or `vscg`: a colour or a gradient) and its stroke (`vstk`).

use super::descriptor::{Descriptor, Value, versioned};
use super::{Cursor, Record};

/// A point of a path: the control before it, the point, the control after it (canvas pixels).
pub type Knot = [[f64; 2]; 3];

/// A path's parts: each closed or not, with its points.
pub type Parts = Vec<(bool, Vec<Knot>)>;

/// A shape layer's path and style.
#[derive(Clone, Debug, PartialEq)]
pub struct PsdShapeProps {
    /// Each part: whether it is closed, and its points.
    pub subpaths: Parts,
    /// The fill (none: not filled, or a paint of another kind).
    pub fill: Option<PsdPaintProps>,
    pub stroke: Option<PsdStrokeProps>,
    /// The mask is turned off.
    pub disabled: bool,
}

/// A shape's stroke.
#[derive(Clone, Debug, PartialEq)]
pub struct PsdStrokeProps {
    pub paint: PsdPaintProps,
    /// 0..1, for a colour (a gradient's stops are their own).
    pub opacity: f64,
    pub width: f64,
    /// `strokeStyleButtCap`, `strokeStyleRoundJoin`, `strokeStyleAlignInside`…
    pub cap: String,
    pub join: String,
    pub align: String,
}

/// What a fill or a stroke lays: one colour (0..1 a part) or a gradient.
#[derive(Clone, Debug, PartialEq)]
pub enum PsdPaintProps {
    Colour([f64; 3]),
    Gradient(PsdGradientProps),
}

/// A gradient fill's settings as read.
#[derive(Clone, Debug, PartialEq)]
pub struct PsdGradientProps {
    pub radial: bool,
    /// Its turn on the page (radians, y down): `Angl`'s degrees (counterclockwise) turned round; 0
    /// without an angle in degrees.
    pub turn: f32,
    /// Its length over its path's reach along it, 0..1: `Scl `'s per cent cut at 100; 1 without one.
    pub scale: f32,
    /// Its colour stops in the file's order: red, green, blue and alpha 0..1, and the place 0..1.
    pub stops: Vec<([f32; 4], f32)>,
}

impl PsdGradientProps {
    /// Its line for a path whose bounds are `origin` and `size` (the path's own pixels): through the
    /// middle of the bounds along its turn, as far each way as the bounds reach that way times its
    /// scale (linear), or from the middle out that far (radial).
    pub fn line(&self, origin: [f32; 2], size: [f32; 2]) -> ([f32; 2], [f32; 2]) {
        let reach = crate::export::psd::half_extent(self.turn, size) * self.scale;
        let (sin, cos) = self.turn.sin_cos();
        let (cx, cy) = (origin[0] + size[0] * 0.5, origin[1] + size[1] * 0.5);
        let (dx, dy) = (cos * reach, sin * reach);
        let at = |x: f32, y: f32| if x.is_finite() && y.is_finite() { [x, y] } else { [cx, cy] };
        if self.radial { (at(cx, cy), at(cx + dx, cy + dy)) } else { (at(cx - dx, cy - dy), at(cx + dx, cy + dy)) }
    }
}

/// A descriptor's colour (`Clr `: red, green and blue 0..255) as 0..1.
fn colour(d: &Descriptor) -> Option<[f64; 3]> {
    let c = d.object("Clr ")?;
    let part = |k: &str| c.number(k).map(|v| (v / 255.0).clamp(0.0, 1.0));
    Some([part("Rd  ")?, part("Grn ")?, part("Bl  ")?])
}

/// The paint a fill's or a stroke content's descriptor holds: its colour (`Clr `), else its
/// gradient (`Grad`).
pub fn paint(d: &Descriptor) -> Option<PsdPaintProps> {
    if d.object("Clr ").is_some() {
        return colour(d).map(PsdPaintProps::Colour);
    }
    let g = d.object("Grdn").or_else(|| d.object("Grad"))?;
    Some(PsdPaintProps::Gradient(gradient(d, g)))
}

/// Gradient `g` with its settings in `d`: radial for `Rdl `, else linear; its colour stops (each a
/// `Clrt` of red, green and blue numbers, at a whole-number place over `Intr`, 4096 without one),
/// each opaque. The opacity stops are looked for under their items' own name, `TrnS` (files keep
/// them under `Trns`, so they are left out), each giving the next colour stop its opacity over 255.
fn gradient(d: &Descriptor, g: &Descriptor) -> PsdGradientProps {
    let radial = d.enumerated("Type") == Some("Rdl ");
    let turn = match d.get("Angl") {
        Some(Value::Unit([b'#', b'A', b'n', b'g'], deg)) => (*deg as f32) * -3.141_592_5 / 180.0,
        _ => 0.0,
    };
    let scale = match d.get("Scl ") {
        Some(Value::Unit([b'#', b'P', b'r', b'c'], v)) => {
            let v = (*v / 100.0) as f32;
            if v > 0.0 { v.min(1.0) } else { 0.0 }
        }
        _ => 1.0,
    };
    let steps = match g.get("Intr") {
        Some(Value::Double(v)) => *v,
        _ => 4096.0,
    };
    let share = |v: f64| {
        let v = v as f32;
        if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 }
    };
    let mut stops: Vec<([f32; 4], f32)> = Vec::new();
    for item in g.list("Clrs").unwrap_or_default() {
        let Some(o) = item.object().filter(|o| o.class == "Clrt") else { continue };
        let Some(c) = o.object("Clr ") else { continue };
        let part = |k: &str| match c.get(k) {
            Some(Value::Double(v)) => Some(share(*v / 255.0)),
            _ => None,
        };
        let (Some(r), Some(gr), Some(b), Some(Value::Long(at))) =
            (part("Rd  "), part("Grn "), part("Bl  "), o.get("Lctn"))
        else {
            continue;
        };
        // at or under 0 the first place, past 1 (or no number) the last
        let place = (f64::from(*at) / steps) as f32;
        let place = if place <= 0.0 { 0.0 } else { place.min(1.0) };
        if stops.len() < crate::vector::gradient::MOST_STOPS {
            stops.push(([r, gr, b, 1.0], place));
        }
    }
    let mut next = 0;
    for item in g.list("TrnS").unwrap_or_default() {
        let Some(Value::Unit(unit, v)) = item.object().and_then(|o| o.get("Opct")) else { continue };
        if unit != b"#Prc" {
            continue;
        }
        if let Some((c, _)) = stops.get_mut(next) {
            c[3] = share(*v / 255.0);
            next += 1;
        }
    }
    PsdGradientProps { radial, turn, scale, stops }
}

impl Record<'_> {
    /// Its vector mask's path, for a canvas `width` × `height`: each part and its points.
    pub fn vector_path(&self, width: u32, height: u32) -> Option<(Parts, bool)> {
        let data = self.block(b"vmsk").or_else(|| self.block(b"vsms"))?;
        let mut c = Cursor::new(data);
        c.u32().ok()?;
        let flags = c.u32().ok()?;
        let (w, h) = (f64::from(width), f64::from(height));
        let fixed = |v: i32, side: f64| f64::from(v) / 16_777_216.0 * side;
        let mut parts: Parts = Vec::new();
        while c.left() >= 26 {
            let selector = c.u16().ok()?;
            let record = c.take(24).ok()?;
            let mut r = Cursor::new(record);
            match selector {
                0 | 3 => parts.push((selector == 0, Vec::new())),
                1 | 2 | 4 | 5 => {
                    let mut knot = [[0.0; 2]; 3];
                    for p in &mut knot {
                        let y = r.i32().ok()?;
                        let x = r.i32().ok()?;
                        *p = [fixed(x, w), fixed(y, h)];
                    }
                    match parts.last_mut() {
                        Some((_, points)) => points.push(knot),
                        None => parts.push((selector <= 2, vec![knot])),
                    }
                }
                _ => {}
            }
        }
        parts.retain(|(_, p)| !p.is_empty());
        Some((parts, flags & 4 != 0))
    }

    /// Its shape: path, fill and stroke, if it is a shape layer (it has a vector mask and a fill
    /// or a stroke block).
    pub fn shape(&self, width: u32, height: u32) -> Option<PsdShapeProps> {
        let fill_block = self
            .block(b"SoCo")
            .or_else(|| self.block(b"GdFl"))
            .or_else(|| self.block(b"vscg").map(|d| d.get(4..).unwrap_or_default()));
        let stroke_block = self.block(b"vstk");
        if fill_block.is_none() && stroke_block.is_none() {
            return None;
        }
        let (subpaths, disabled) = self.vector_path(width, height)?;
        let stroke_style = stroke_block.and_then(|d| versioned(d).ok());
        let filled = stroke_style.as_ref().and_then(|s| s.bool("fillEnabled")).unwrap_or(true);
        let fill = if filled { fill_block.and_then(|d| versioned(d).ok()).and_then(|d| paint(&d)) } else { None };
        let stroke = stroke_style.filter(|s| s.bool("strokeEnabled").unwrap_or(false)).map(|s| {
            let content = s.object("strokeStyleContent");
            let named = |k: &str| match s.get(k) {
                Some(Value::Enum(_, v)) => v.clone(),
                _ => String::new(),
            };
            PsdStrokeProps {
                paint: content.and_then(paint).unwrap_or(PsdPaintProps::Colour([0.0; 3])),
                opacity: s.number("strokeStyleOpacity").map_or(1.0, |v| (v / 100.0).clamp(0.0, 1.0)),
                width: s.number("strokeStyleLineWidth").unwrap_or(1.0),
                cap: named("strokeStyleLineCapType"),
                join: named("strokeStyleLineJoinType"),
                align: named("strokeStyleLineAlignment"),
            }
        });
        Some(PsdShapeProps { subpaths, fill, stroke, disabled })
    }
}
