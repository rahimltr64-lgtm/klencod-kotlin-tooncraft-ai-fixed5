//! Live text: a type layer's record (`TySh`): where its text sits, the text, its bounds, and its
//! text engine data (the string with its paragraph and character style, laid out as point text).

use super::engine_data::{Node, write};
use super::{Value, classed, put16, put32};
use crate::text::TextAlign;

/// A text layer as a PSD keeps it live.
#[derive(Clone, Debug, PartialEq)]
pub struct PsdText {
    /// Where the text sits: x across, y across, x down, y down, then the anchor (its first
    /// baseline at the alignment's side), canvas pixels.
    pub transform: [f32; 6],
    /// The text shown (line breaks as returns).
    pub text: String,
    /// The box the text is laid out in and the box round its ink, from the anchor: left, top,
    /// right, bottom, points.
    pub bounds: [f32; 4],
    pub bounding_box: [f32; 4],
    pub style: PsdTextStyle,
}

/// The style a text layer's engine data keeps.
#[derive(Clone, Debug, PartialEq)]
pub struct PsdTextStyle {
    pub font: String,
    /// The font size and one line's height (ascent, descent and gap), pixels.
    pub size: f32,
    pub line_height: f32,
    /// The step from line to line as a share of a line's height.
    pub line_spacing: f32,
    /// After each character, ems.
    pub letter_spacing: f32,
    pub align: TextAlign,
    /// Red, green, blue and alpha, 0..1.
    pub colour: [f32; 4],
    pub stroke_colour: [f32; 4],
    /// The stroke's width as a share of the font size.
    pub stroke_width: f32,
    /// Each line's length in UTF-16 units, the last counting the return that ends the text.
    pub runs: Vec<usize>,
}

/// Pixels as points: through 72 an inch and back, in single precision.
fn points(v: f32) -> f32 {
    (v / 72.0) * 72.0
}

/// A colour's values: alpha, red, green, blue, each with a fraction.
fn colour(c: [f32; 4]) -> Node {
    let [r, g, b, a] = c;
    Node::Dict(vec![
        ("Type".to_owned(), Node::num(1.0)),
        ("Values".to_owned(), Node::List([a, r, g, b].iter().map(|&v| Node::frac(f64::from(v))).collect())),
    ])
}

/// The paragraph style: the alignment and the defaults.
fn paragraph(align: TextAlign) -> Node {
    let justification = match align {
        TextAlign::Left => 0.0,
        TextAlign::Center => 2.0,
        TextAlign::Right => 1.0,
    };
    Node::dict([
        ("Justification", Node::num(justification)),
        ("FirstLineIndent", Node::num(0.0)),
        ("StartIndent", Node::num(0.0)),
        ("EndIndent", Node::num(0.0)),
        ("SpaceBefore", Node::num(0.0)),
        ("SpaceAfter", Node::num(0.0)),
        ("AutoHyphenate", Node::Bool(false)),
        ("HyphenatedWordSize", Node::num(6.0)),
        ("PreHyphen", Node::num(2.0)),
        ("PostHyphen", Node::num(2.0)),
        ("ConsecutiveHyphens", Node::num(8.0)),
        ("Zone", Node::num(36.0)),
        ("WordSpacing", Node::nums(&[0.8, 1.0, 1.33])),
        ("LetterSpacing", Node::nums(&[0.0, 0.0, 0.0])),
        ("GlyphSpacing", Node::nums(&[1.0, 1.0, 1.0])),
        ("AutoLeading", Node::num(1.2)),
        ("LeadingType", Node::num(0.0)),
        ("Hanging", Node::Bool(false)),
        ("Burasagari", Node::Bool(false)),
        ("KinsokuOrder", Node::num(0.0)),
        ("EveryLineComposer", Node::Bool(false)),
    ])
}

/// The character style: font (the first of the font set), size, leading and tracking in points,
/// fill and stroke, and the defaults.
fn character(s: &PsdTextStyle) -> Node {
    let stroked = s.stroke_width > 0.0 && s.stroke_colour[3] > 0.0;
    Node::dict([
        ("Font", Node::num(0.0)),
        ("FontSize", Node::num(f64::from(points(s.size)))),
        ("FauxBold", Node::Bool(false)),
        ("FauxItalic", Node::Bool(false)),
        ("AutoLeading", Node::Bool(false)),
        ("Leading", Node::num(f64::from(points(s.line_height * s.line_spacing)))),
        ("HorizontalScale", Node::frac(1.0)),
        ("VerticalScale", Node::frac(1.0)),
        ("Tracking", Node::num(f64::from(s.letter_spacing * 1000.0))),
        ("AutoKerning", Node::Bool(true)),
        ("Kerning", Node::num(0.0)),
        ("BaselineShift", Node::num(0.0)),
        ("FontCaps", Node::num(0.0)),
        ("FontBaseline", Node::num(0.0)),
        ("Underline", Node::Bool(false)),
        ("Strikethrough", Node::Bool(false)),
        ("Ligatures", Node::Bool(true)),
        ("DLigatures", Node::Bool(false)),
        ("BaselineDirection", Node::num(1.0)),
        ("Tsume", Node::num(0.0)),
        ("StyleRunAlignment", Node::num(2.0)),
        ("Language", Node::num(14.0)),
        ("NoBreak", Node::Bool(false)),
        ("FillColor", colour(s.colour)),
        ("StrokeColor", colour(s.stroke_colour)),
        ("FillFlag", Node::Bool(s.colour[3] > 0.0)),
        ("StrokeFlag", Node::Bool(stroked)),
        ("FillFirst", Node::Bool(true)),
        ("OutlineWidth", Node::num(f64::from(s.stroke_width))),
        ("YUnderline", Node::num(1.0)),
        ("HindiNumbers", Node::Bool(false)),
        ("Kashida", Node::num(1.0)),
        ("DiacriticPos", Node::num(2.0)),
    ])
}

fn adjustments() -> Node {
    Node::dict([("Axis", Node::nums(&[1.0, 0.0, 1.0])), ("XY", Node::nums(&[0.0, 0.0]))])
}

/// The run lengths: each line's.
fn run_lengths(runs: &[usize]) -> Node {
    Node::List(runs.iter().map(|&n| Node::num(n as f64)).collect())
}

/// The font set: the text's font, then two the engine keeps.
fn font_set(font: &str) -> Node {
    let face = |name: &str, kind: f64| {
        Node::dict([
            ("Name", Node::Text(name.to_owned())),
            ("Script", Node::num(0.0)),
            ("FontType", Node::num(kind)),
            ("Synthetic", Node::num(0.0)),
        ])
    };
    Node::List(vec![face(font, 1.0), face("AdobeInvisFont", 0.0), face("MyriadPro-Regular", 0.0)])
}

/// The resources: line-breaking rules, style sheets, fonts and script sizes.
fn resources(s: &PsdTextStyle) -> Node {
    let kinsoku = |name: &str, no_start: &str, no_end: &str| {
        Node::dict([
            ("Name", Node::Text(name.to_owned())),
            ("NoStart", Node::Text(no_start.to_owned())),
            ("NoEnd", Node::Text(no_end.to_owned())),
            ("Keep", Node::Text("\u{2015}\u{2025}".to_owned())),
            ("Hanging", Node::Text("\u{3001}\u{3002}.,".to_owned())),
        ])
    };
    let hard = kinsoku(
        "PhotoshopKinsokuHard",
        "\u{3001}\u{3002}\u{FF0C}\u{FF0E}\u{30FB}\u{FF1A}\u{FF1B}\u{FF1F}\u{FF01}\u{30FC}\u{2015}\u{2019}\u{201D}\
         \u{FF09}\u{3015}\u{FF3D}\u{FF5D}\u{3009}\u{300B}\u{300D}\u{300F}\u{3011}\u{30FD}\u{30FE}\u{309D}\u{309E}\
         \u{3005}\u{3041}\u{3043}\u{3045}\u{3047}\u{3049}\u{3063}\u{3083}\u{3085}\u{3087}\u{308E}\u{30A1}\u{30A3}\
         \u{30A5}\u{30A7}\u{30A9}\u{30C3}\u{30E3}\u{30E5}\u{30E7}\u{30EE}\u{30F5}\u{30F6}\u{309B}\u{309C}?!)]},.:;\
         \u{2103}\u{2109}\u{00A2}\u{FF05}\u{2030}",
        "\u{2018}\u{201C}\u{FF08}\u{3014}\u{FF3B}\u{FF5B}\u{3008}\u{300A}\u{300C}\u{300E}\u{3010}([{\u{FFE5}\
         \u{FF04}\u{00A3}\u{FF20}\u{00A7}\u{3012}\u{FF03}",
    );
    let soft = kinsoku(
        "PhotoshopKinsokuSoft",
        "\u{3001}\u{3002}\u{FF0C}\u{FF0E}\u{30FB}\u{FF1A}\u{FF1B}\u{FF1F}\u{FF01}\u{2019}\u{201D}\u{FF09}\u{3015}\
         \u{FF3D}\u{FF5D}\u{3009}\u{300B}\u{300D}\u{300F}\u{3011}\u{30FD}\u{30FE}\u{309D}\u{309E}\u{3005}",
        "\u{2018}\u{201C}\u{FF08}\u{3014}\u{FF3B}\u{FF5B}\u{3008}\u{300A}\u{300C}\u{300E}\u{3010}",
    );
    let moji = |n: u32| Node::dict([("InternalName", Node::Text(format!("Photoshop6MojiKumiSet{n}")))]);
    Node::dict([
        ("KinsokuSet", Node::List(vec![hard, soft])),
        ("MojiKumiSet", Node::List((1..=4).map(moji).collect())),
        ("TheNormalStyleSheet", Node::num(0.0)),
        ("TheNormalParagraphSheet", Node::num(0.0)),
        (
            "ParagraphSheetSet",
            Node::List(vec![Node::dict([
                ("Name", Node::Text("Normal RGB".to_owned())),
                ("DefaultStyleSheet", Node::num(0.0)),
                ("Properties", paragraph(s.align)),
            ])]),
        ),
        (
            "StyleSheetSet",
            Node::List(vec![Node::dict([
                ("Name", Node::Text("Normal RGB".to_owned())),
                ("StyleSheetData", character(s)),
            ])]),
        ),
        ("FontSet", font_set(&s.font)),
        ("SuperscriptSize", Node::num(0.583)),
        ("SuperscriptPosition", Node::num(0.333)),
        ("SubscriptSize", Node::num(0.583)),
        ("SubscriptPosition", Node::num(0.333)),
        ("SmallCapSize", Node::num(0.7)),
    ])
}

/// A text layer's engine data: the text (ending in a return), one paragraph run and one style run
/// a line, the grid, and point text rendered from the origin; the resources twice.
pub fn engine_data(text: &str, s: &PsdTextStyle) -> Vec<u8> {
    let black = colour([0.0, 0.0, 0.0, 1.0]);
    let paragraph_runs = Node::dict([
        (
            "DefaultRunData",
            Node::dict([
                ("ParagraphSheet", Node::dict([("DefaultStyleSheet", Node::num(0.0)), ("Properties", Node::dict([]))])),
                ("Adjustments", adjustments()),
            ]),
        ),
        (
            "RunArray",
            Node::List(
                s.runs
                    .iter()
                    .map(|_| {
                        Node::dict([
                            (
                                "ParagraphSheet",
                                Node::dict([("DefaultStyleSheet", Node::num(0.0)), ("Properties", paragraph(s.align))]),
                            ),
                            ("Adjustments", adjustments()),
                        ])
                    })
                    .collect(),
            ),
        ),
        ("RunLengthArray", run_lengths(&s.runs)),
        ("IsJoinable", Node::num(1.0)),
    ]);
    let style_runs = Node::dict([
        ("DefaultRunData", Node::dict([("StyleSheet", Node::dict([("StyleSheetData", Node::dict([]))]))])),
        (
            "RunArray",
            Node::List(
                s.runs
                    .iter()
                    .map(|_| Node::dict([("StyleSheet", Node::dict([("StyleSheetData", character(s))]))]))
                    .collect(),
            ),
        ),
        ("RunLengthArray", run_lengths(&s.runs)),
        ("IsJoinable", Node::num(2.0)),
    ]);
    let grid = Node::dict([
        ("GridIsOn", Node::Bool(false)),
        ("ShowGrid", Node::Bool(false)),
        ("GridSize", Node::num(18.0)),
        ("GridLeading", Node::num(22.0)),
        ("GridColor", black.clone()),
        ("GridLeadingFillColor", black),
        ("AlignLineHeightToGridFlags", Node::Bool(false)),
    ]);
    let point_text = Node::dict([
        ("ShapeType", Node::num(0.0)),
        ("Procession", Node::num(0.0)),
        ("Lines", Node::dict([("WritingDirection", Node::num(0.0)), ("Children", Node::List(Vec::new()))])),
        (
            "Cookie",
            Node::dict([(
                "Photoshop",
                Node::dict([
                    ("ShapeType", Node::num(0.0)),
                    ("PointBase", Node::nums(&[0.0, 0.0])),
                    (
                        "Base",
                        Node::dict([
                            ("ShapeType", Node::num(0.0)),
                            ("TransformPoint0", Node::nums(&[1.0, 0.0])),
                            ("TransformPoint1", Node::nums(&[0.0, 1.0])),
                            ("TransformPoint2", Node::nums(&[0.0, 0.0])),
                        ]),
                    ),
                ]),
            )]),
        ),
    ]);
    let rendered = Node::dict([
        ("Version", Node::num(1.0)),
        ("Shapes", Node::dict([("WritingDirection", Node::num(0.0)), ("Children", Node::List(vec![point_text]))])),
    ]);
    let engine = Node::dict([
        ("Editor", Node::dict([("Text", Node::Text(format!("{text}\r")))])),
        ("ParagraphRun", paragraph_runs),
        ("StyleRun", style_runs),
        ("GridInfo", grid),
        ("AntiAlias", Node::num(4.0)),
        ("UseFractionalGlyphWidths", Node::Bool(true)),
        ("Rendered", rendered),
    ]);
    let res = resources(s);
    let root = vec![
        ("EngineDict".to_owned(), engine),
        ("ResourceDict".to_owned(), res.clone()),
        ("DocumentResources".to_owned(), res),
    ];
    write(&root, false)
}

/// A text layer's `TySh` data: version 1, where it sits, version 50 and its text descriptor (`index`
/// its place among the file's text layers, bottom first), the unwarped warp (version 1), and four
/// zeros.
pub fn type_tool(t: &PsdText, index: u32) -> Vec<u8> {
    let mut out = Vec::new();
    put16(&mut out, 1);
    for v in t.transform {
        out.extend_from_slice(&f64::from(v).to_be_bytes());
    }
    put16(&mut out, 50);
    put32(&mut out, 16);
    let rect = |r: [f32; 4]| {
        let [l, tp, rt, b] = r.map(|v| Value::Unit(b"#Pnt", f64::from(v)));
        vec![("Left", l), ("Top ", tp), ("Rght", rt), ("Btom", b)]
    };
    let text = vec![
        ("Txt ", Value::Text(t.text.clone())),
        ("textGridding", Value::Enum("textGridding", "None")),
        ("Ornt", Value::Enum("Ornt", "Hrzn")),
        ("AntA", Value::Enum("Annt", "antiAliasSharp")),
        ("bounds", Value::Class("bounds", rect(t.bounds))),
        ("boundingBox", Value::Class("boundingBox", rect(t.bounding_box))),
        ("TextIndex", Value::Long(i32::try_from(index).unwrap_or(i32::MAX))),
        ("VAlign", Value::Long(0)),
        ("EngineData", Value::Raw(engine_data(&t.text, &t.style))),
    ];
    out.extend_from_slice(&classed("TxLr", &text));
    put16(&mut out, 1);
    put32(&mut out, 16);
    let warp = vec![
        ("warpStyle", Value::Enum("warpStyle", "warpNone")),
        ("warpValue", Value::Double(0.0)),
        ("warpPerspective", Value::Double(0.0)),
        ("warpPerspectiveOther", Value::Double(0.0)),
        ("warpRotate", Value::Enum("Ornt", "Hrzn")),
    ];
    out.extend_from_slice(&classed("warp", &warp));
    out.extend_from_slice(&[0; 16]);
    out
}
