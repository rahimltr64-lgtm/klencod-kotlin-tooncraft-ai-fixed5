//! A type layer's block (`TySh`): where its text sits, its descriptor, and in it the text engine's
//! data, read into the properties a text layer takes: the text, its first style run's font, size,
//! fill and stroke, its first paragraph's alignment, its leading and tracking, and a box's width.

use super::descriptor::{Value, descriptor};
use super::engine_data::{Node, parse};
use super::{Cursor, Record};

/// What a type layer holds, in the text's own space (points), and where that space sits.
#[derive(Clone, Debug, PartialEq)]
pub struct PsdTextProps {
    /// The text (paragraphs ended by returns, the last one dropped).
    pub text: String,
    /// The PostScript name of its first run's font.
    pub font: String,
    pub size: f64,
    /// Red, green, blue, alpha, 0..1 (none: not filled).
    pub fill: Option<[f64; 4]>,
    /// The stroke's colour and width (none: not stroked).
    pub stroke: Option<([f64; 4], f64)>,
    /// 0 left, 1 right, 2 centre, 3 and up justified.
    pub justification: u32,
    /// The leading (none: automatic, its share of the size in `auto_leading`).
    pub leading: Option<f64>,
    pub auto_leading: f64,
    /// Thousandths of an em after each character.
    pub tracking: f64,
    /// A box's width (paragraph text); none for point text.
    pub box_width: Option<f64>,
    /// From the text's space to the canvas: x across, y across, x down, y down, then the move.
    pub transform: [f64; 6],
    /// The box the text is laid out in, left, top, right, bottom.
    pub bounds: [f64; 4],
    /// Written top to bottom.
    pub vertical: bool,
    /// The capitals setting: 0 none, 1 small capitals, 2 all capitals.
    pub caps: u32,
}

impl Record<'_> {
    /// Its type tool data, if it is a type layer that reads.
    pub fn text(&self) -> Option<PsdTextProps> {
        let data = self.block(b"TySh")?;
        let mut c = Cursor::new(data);
        if c.u16().ok()? != 1 {
            return None;
        }
        let mut t = [0.0; 6];
        for v in &mut t {
            *v = c.f64().ok()?;
        }
        if c.u16().ok()? != 50 || c.u32().ok()? != 16 {
            return None;
        }
        let d = descriptor(&mut c, 0).ok()?;
        let vertical = matches!(d.get("Ornt"), Some(Value::Enum(_, v)) if v == "Vrtc");
        let side = |key: &str| d.object("bounds").and_then(|b| b.number(key)).unwrap_or(0.0);
        let bounds = [side("Left"), side("Top "), side("Rght"), side("Btom")];
        let engine = d.data("EngineData").and_then(parse);
        let raw = engine
            .as_ref()
            .and_then(|e| e.at(&["EngineDict", "Editor", "Text"]))
            .and_then(Node::text)
            .map(str::to_owned)
            .or_else(|| d.text("Txt ").map(str::to_owned))
            .unwrap_or_default();
        let text: String = raw.chars().map(|c| if c == '\r' || c == '\u{3}' { '\n' } else { c }).collect();
        let text = text.strip_suffix('\n').unwrap_or(&text).to_owned();
        let empty = Node::Dict(Vec::new());
        let e = engine.as_ref().unwrap_or(&empty);
        let style = first_run(e, "StyleRun", "StyleSheet", "StyleSheetData");
        let para = first_run(e, "ParagraphRun", "ParagraphSheet", "Properties");
        // what the first run doesn't say, its sheet (the normal one) does
        let normal = e
            .at(&["ResourceDict", "StyleSheetSet"])
            .and_then(Node::list)
            .and_then(|l| {
                l.get(
                    e.at(&["ResourceDict", "TheNormalStyleSheet"])
                        .and_then(Node::number)
                        .map_or(0, |v| v.max(0.0) as usize),
                )
            })
            .and_then(|s| s.get("StyleSheetData"));
        let style_key = |key: &str| style.and_then(|n| n.get(key)).or_else(|| normal.and_then(|n| n.get(key)));
        let num = |n: Option<&Node>, key: &str| n.and_then(|n| n.get(key)).and_then(Node::number);
        let snum = |key: &str| style_key(key).and_then(Node::number);
        let flag = |key: &str| style_key(key).and_then(Node::bool);
        let colour = |key: &str| -> Option<[f64; 4]> {
            let v = style_key(key)?.get("Values")?.numbers();
            // alpha first
            match v.as_slice() {
                [a, r, g, b, ..] => Some([*r, *g, *b, *a]),
                _ => None,
            }
        };
        let font = snum("Font").map_or(0, |v| v.max(0.0) as usize);
        let font = e
            .at(&["ResourceDict", "FontSet"])
            .or_else(|| e.at(&["DocumentResources", "FontSet"]))
            .and_then(Node::list)
            .and_then(|fonts| fonts.get(font))
            .and_then(|f| f.get("Name"))
            .and_then(Node::text)
            .unwrap_or_default()
            .to_owned();
        let fill = if flag("FillFlag").unwrap_or(true) {
            Some(colour("FillColor").unwrap_or([0.0, 0.0, 0.0, 1.0]))
        } else {
            None
        };
        let stroke = if flag("StrokeFlag").unwrap_or(false) {
            colour("StrokeColor").map(|c| (c, snum("OutlineWidth").unwrap_or(1.0)))
        } else {
            None
        };
        let auto = flag("AutoLeading").unwrap_or(true);
        let shape =
            e.at(&["EngineDict", "Rendered", "Shapes", "Children"]).and_then(Node::list).and_then(|c| c.first());
        let box_width = shape
            .filter(|s| s.get("ShapeType").and_then(Node::number) == Some(1.0))
            .and_then(|s| s.at(&["Cookie", "Photoshop", "BoxBounds"]))
            .map(Node::numbers)
            .and_then(|b| match b.as_slice() {
                [l, _, r, _] => Some(r - l),
                _ => None,
            });
        Some(PsdTextProps {
            text,
            font,
            size: snum("FontSize").unwrap_or(12.0),
            fill,
            stroke,
            justification: num(para, "Justification").map_or(0, |v| v.max(0.0) as u32),
            leading: if auto { None } else { snum("Leading") },
            auto_leading: num(para, "AutoLeading").unwrap_or(1.2),
            tracking: snum("Tracking").unwrap_or(0.0),
            box_width,
            transform: t,
            bounds,
            vertical,
            caps: snum("FontCaps").map_or(0, |v| v.max(0.0) as u32),
        })
    }
}

/// The first run's sheet data of `run` (`StyleRun` or `ParagraphRun`), over the run's defaults.
fn first_run<'n>(e: &'n Node, run: &str, sheet: &str, data: &str) -> Option<&'n Node> {
    let runs = e.at(&["EngineDict", run, "RunArray"]).and_then(Node::list)?;
    runs.first()?.at(&[sheet, data])
}
