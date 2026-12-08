//! A type layer's text engine data: the tree of dictionaries, lists, strings, flags and numbers a
//! PSD keeps a layer's text and style in, written as text. Keys are written in sorted order; laid
//! out one entry a line with tabs, or all on one line.

/// A value in the text engine's data.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    /// Keys and values, written sorted by key.
    Dict(Vec<(String, Node)>),
    List(Vec<Node>),
    Text(String),
    /// A string given as its bytes (written as they are).
    Bytes(Vec<u8>),
    /// A name: `/` and its letters.
    Prop(String),
    Bool(bool),
    Num(f64, Hint),
}

/// How a number is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hint {
    /// A whole number without a fraction, any other with one.
    Auto,
    /// Always with a fraction.
    Fraction,
}

impl Node {
    /// A number written without a fraction when it is whole.
    pub fn num(v: f64) -> Node {
        Node::Num(v, Hint::Auto)
    }

    /// A number always written with a fraction.
    pub fn frac(v: f64) -> Node {
        Node::Num(v, Hint::Fraction)
    }

    /// A list of numbers written without a fraction when whole.
    pub fn nums(vs: &[f64]) -> Node {
        Node::List(vs.iter().map(|&v| Node::num(v)).collect())
    }

    /// A dictionary of `items`.
    pub fn dict<const N: usize>(items: [(&str, Node); N]) -> Node {
        Node::Dict(items.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
    }
}

/// `root`'s entries written out: in `<<` and `>>` one entry a line (`compact` false), or bare and
/// on one line (`compact` true).
pub fn write(root: &[(String, Node)], compact: bool) -> Vec<u8> {
    let mut out = Vec::new();
    dict(&mut out, root, 0, !compact, compact);
    out
}

fn tabs(out: &mut Vec<u8>, n: usize) {
    out.extend(std::iter::repeat_n(b'\t', n));
}

/// A line break, unless the last byte is one.
fn end_line(out: &mut Vec<u8>) {
    if out.last() != Some(&b'\n') {
        out.push(b'\n');
    }
}

/// A space, unless the last byte is one.
fn space(out: &mut Vec<u8>) {
    if out.last() != Some(&b' ') {
        out.push(b' ');
    }
}

/// A dictionary at `depth`: its entries one a line a tab deeper, or spaced on one line.
fn dict(out: &mut Vec<u8>, items: &[(String, Node)], depth: usize, braces: bool, compact: bool) {
    if braces {
        out.extend_from_slice(b"<<");
        out.push(if compact { b' ' } else { b'\n' });
    } else {
        out.push(b' ');
    }
    let mut sorted: Vec<&(String, Node)> = items.iter().collect();
    sorted.sort_by(|a, b| key_order(&a.0, &b.0));
    for (key, v) in sorted {
        if compact {
            space(out);
        } else {
            tabs(out, depth + 1);
        }
        out.push(b'/');
        out.extend_from_slice(key.as_bytes());
        if matches!(v, Node::Dict(_)) && !compact {
            end_line(out);
            tabs(out, depth + 1);
        } else {
            out.push(b' ');
        }
        value(out, v, depth + 1, compact);
        if !compact {
            end_line(out);
        }
    }
    if braces {
        if compact {
            space(out);
        } else {
            end_line(out);
            tabs(out, depth);
        }
        out.extend_from_slice(b">>");
    } else {
        out.push(b' ');
    }
}

fn value(out: &mut Vec<u8>, v: &Node, depth: usize, compact: bool) {
    match v {
        Node::Dict(items) => dict(out, items, depth, true, compact),
        Node::List(items) => list(out, items, depth, compact),
        Node::Text(s) => text(out, s, compact),
        Node::Bytes(b) => {
            out.extend_from_slice(&[b'(', 0xFE, 0xFF]);
            out.extend_from_slice(b);
            out.push(b')');
            if !compact {
                out.push(b'\n');
            }
        }
        Node::Prop(name) => {
            out.push(b'/');
            out.extend_from_slice(name.as_bytes());
        }
        Node::Bool(b) => out.extend_from_slice(if *b { b"true" } else { b"false" }),
        Node::Num(n, hint) => out.extend_from_slice(number(*n, *hint).as_bytes()),
    }
}

/// The order keys are written in: `98` and `99` first, then the rest with runs of digits compared
/// as numbers.
fn key_order(a: &str, b: &str) -> std::cmp::Ordering {
    let first = |k: &str| matches!(k, "98" | "99");
    match (first(a), first(b)) {
        (true, false) => return std::cmp::Ordering::Less,
        (false, true) => return std::cmp::Ordering::Greater,
        _ => {}
    }
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, Some(_)) => return std::cmp::Ordering::Less,
            (Some(_), None) => return std::cmp::Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let run = |it: &mut std::iter::Peekable<std::str::Chars<'_>>| {
                    let digits: String = std::iter::from_fn(|| it.next_if(char::is_ascii_digit)).collect();
                    digits.trim_start_matches('0').to_owned()
                };
                let (m, n) = (run(&mut x), run(&mut y));
                let o = m.len().cmp(&n.len()).then_with(|| m.cmp(&n));
                if o.is_ne() {
                    return o;
                }
            }
            (Some(c), Some(d)) => {
                if c != d {
                    return c.cmp(&d);
                }
                x.next();
                y.next();
            }
        }
    }
}

/// A list: of numbers (or anything, on one line) between spaced brackets; of anything else one
/// item a line.
fn list(out: &mut Vec<u8>, items: &[Node], depth: usize, compact: bool) {
    let simple = compact || items.iter().all(|i| matches!(i, Node::Num(..)));
    out.push(b'[');
    if simple {
        out.push(b' ');
    } else {
        out.push(b'\n');
        tabs(out, depth);
    }
    for item in items {
        value(out, item, depth, compact);
        if simple {
            out.push(b' ');
        } else {
            end_line(out);
            tabs(out, depth);
        }
    }
    if simple {
        space(out);
    }
    out.push(b']');
}

/// A string: UTF-16 big-endian after its byte-order mark, line feeds made returns, `\`, `(` and
/// `)` each after a `\` byte; a line break after it unless `compact`.
fn text(out: &mut Vec<u8>, s: &str, compact: bool) {
    out.extend_from_slice(&[b'(', 0xFE, 0xFF]);
    let mut units = [0u16; 2];
    for c in s.chars().map(|c| if c == '\n' { '\r' } else { c }) {
        if matches!(c, '\\' | '(' | ')') {
            out.extend_from_slice(&[0, b'\\', c as u8]);
            continue;
        }
        for u in c.encode_utf16(&mut units) {
            out.extend_from_slice(&u.to_be_bytes());
        }
    }
    out.push(b')');
    if !compact {
        out.push(b'\n');
    }
}

/// A number as the text engine data writes it: whole numbers (unless asked for a fraction) as
/// integers; others from their single-precision value with one to five decimals, rounded half to
/// even, no leading zero below one.
pub fn number(v: f64, hint: Hint) -> String {
    if !v.is_finite() {
        return "0".to_owned();
    }
    if hint == Hint::Auto && v.fract() == 0.0 && v.abs() < 9.2e18 {
        return format!("{}", v as i64);
    }
    let f = f64::from(v as f32);
    let mut s = format!("{:.5}", f);
    // one to five decimals
    while s.ends_with('0') && !s.ends_with(".0") {
        s.pop();
    }
    if f.abs() < 1.0 && f != 0.0 {
        s = s.replacen("0.", ".", 1);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_written_whole_or_with_one_to_five_decimals_and_no_leading_zero() {
        let n = |v: f64| number(v, Hint::Auto);
        let f = |v: f64| number(v, Hint::Fraction);
        assert_eq!([n(0.0), n(6.0), n(-3.0), n(14.0), n(1.0)], ["0", "6", "-3", "14", "1"]);
        assert_eq!([n(0.8), n(1.33), n(1.2), n(0.583), n(0.333), n(0.7)], [".8", "1.33", "1.2", ".583", ".333", ".7"]);
        assert_eq!([f(1.0), f(0.0), f(12.0), f(0.5), f(-0.25)], ["1.0", "0.0", "12.0", ".5", "-.25"]);
        // from the single-precision value, five decimals at most
        assert_eq!([n(99.999_992_370_605_47), n(2.0 / 3.0), n(1.0e-7)], ["99.99999", ".66667", ".0"]);
    }

    #[test]
    fn strings_are_utf16_after_a_byte_order_mark_with_brackets_and_backslashes_escaped() {
        let mut out = Vec::new();
        text(&mut out, "a(b)\\\né", true);
        let want: Vec<u8> = [b'(', 0xFE, 0xFF, 0, b'a', 0, b'\\', b'(', 0, b'b', 0, b'\\', b')', 0, b'\\', b'\\']
            .into_iter()
            .chain([0, 0x0D, 0, 0xE9, b')'])
            .collect();
        assert_eq!(out, want);
        // a surrogate pair for a character past the first plane
        let mut out = Vec::new();
        text(&mut out, "😀", false);
        assert_eq!(out, [b'(', 0xFE, 0xFF, 0xD8, 0x3D, 0xDE, 0x00, b')', b'\n']);
    }

    #[test]
    fn keys_go_98_and_99_first_then_by_their_numbers() {
        let mut keys = vec!["10", "2", "99", "0", "1", "33", "98", "TransformPoint10", "TransformPoint2", "Alpha"];
        keys.sort_by(|a, b| key_order(a, b));
        assert_eq!(keys, ["98", "99", "0", "1", "2", "10", "33", "Alpha", "TransformPoint2", "TransformPoint10"]);
    }

    #[test]
    fn dictionaries_are_sorted_one_entry_a_line_or_spaced_on_one() {
        let root = vec![
            ("Zed".to_owned(), Node::Bool(true)),
            ("Alpha".to_owned(), Node::dict([("B", Node::nums(&[1.0, 0.5])), ("A", Node::Text("x".into()))])),
            ("Runs".to_owned(), Node::List(vec![Node::dict([("N", Node::num(2.0))])])),
            ("Empty".to_owned(), Node::List(Vec::new())),
        ];
        let pretty = String::from_utf8_lossy(&write(&root, false)).into_owned();
        let want = "<<\n\t/Alpha\n\t<<\n\t\t/A (\u{FFFD}\u{FFFD}\0x)\n\t\t/B [ 1 .5 ]\n\t>>\n\t/Empty [ ]\n\t/Runs [\n\t<<\n\t\t/N 2\n\t>>\n\t]\n\t/Zed true\n>>";
        assert_eq!(pretty, want);
        let compact = String::from_utf8_lossy(&write(&root, true)).into_owned();
        let want = " /Alpha << /A (\u{FFFD}\u{FFFD}\0x) /B [ 1 .5 ] >> /Empty [ ] /Runs [ << /N 2 >> ] /Zed true ";
        assert_eq!(compact, want);
    }
}
