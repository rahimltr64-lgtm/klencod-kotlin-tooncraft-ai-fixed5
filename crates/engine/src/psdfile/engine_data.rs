//! Reading the text engine data a type layer keeps its text and styles in: dictionaries
//! (`<< /Key value >>`), lists (`[ … ]`), numbers, names, booleans and strings (in brackets, UTF-16
//! after a byte order mark, with `\`, `(` and `)` escaped).

/// One value of the engine data.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Dict(Vec<(String, Node)>),
    List(Vec<Node>),
    Number(f64),
    Bool(bool),
    Text(String),
    Name(String),
}

impl Node {
    pub fn get(&self, key: &str) -> Option<&Node> {
        match self {
            Node::Dict(items) => items.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// The value down `path` of keys.
    pub fn at(&self, path: &[&str]) -> Option<&Node> {
        path.iter().try_fold(self, |n, k| n.get(k))
    }

    pub fn number(&self) -> Option<f64> {
        match self {
            Node::Number(v) => Some(*v),
            _ => None,
        }
    }

    pub fn text(&self) -> Option<&str> {
        match self {
            Node::Text(t) => Some(t),
            _ => None,
        }
    }

    pub fn list(&self) -> Option<&[Node]> {
        match self {
            Node::List(l) => Some(l),
            _ => None,
        }
    }

    pub fn bool(&self) -> Option<bool> {
        match self {
            Node::Bool(b) => Some(*b),
            _ => None,
        }
    }

    /// A list's numbers.
    pub fn numbers(&self) -> Vec<f64> {
        self.list().map(|l| l.iter().filter_map(Node::number).collect()).unwrap_or_default()
    }
}

/// How deep the data may nest.
const MOST_DEPTH: usize = 128;

struct Parser<'a> {
    b: &'a [u8],
    at: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.b.get(self.at).copied()
    }

    fn skip_space(&mut self) {
        while self.peek().is_some_and(|c| c.is_ascii_whitespace() || c == 0) {
            self.at += 1;
        }
    }

    fn starts(&self, s: &[u8]) -> bool {
        self.b.get(self.at..self.at + s.len()) == Some(s)
    }

    fn word(&mut self) -> &[u8] {
        let start = self.at;
        while self.peek().is_some_and(|c| !c.is_ascii_whitespace() && !b"<>[]()/".contains(&c)) {
            self.at += 1;
        }
        self.b.get(start..self.at).unwrap_or_default()
    }

    fn value(&mut self, depth: usize) -> Option<Node> {
        if depth > MOST_DEPTH {
            return None;
        }
        self.skip_space();
        if self.starts(b"<<") {
            self.at += 2;
            return Some(Node::Dict(self.entries(depth + 1)));
        }
        match self.peek()? {
            b'[' => {
                self.at += 1;
                let mut items = Vec::new();
                loop {
                    self.skip_space();
                    match self.peek() {
                        None => break,
                        Some(b']') => {
                            self.at += 1;
                            break;
                        }
                        Some(_) => match self.value(depth + 1) {
                            Some(v) => items.push(v),
                            None => break,
                        },
                    }
                }
                Some(Node::List(items))
            }
            b'(' => {
                self.at += 1;
                Some(Node::Text(self.string()))
            }
            b'/' => {
                self.at += 1;
                Some(Node::Name(String::from_utf8_lossy(self.word()).into_owned()))
            }
            _ => {
                let w = self.word();
                match w {
                    b"true" => Some(Node::Bool(true)),
                    b"false" => Some(Node::Bool(false)),
                    [] => None,
                    _ => {
                        let s = std::str::from_utf8(w).ok()?;
                        // ".5" and "-.5" are numbers
                        Some(Node::Number(s.parse::<f64>().ok()?))
                    }
                }
            }
        }
    }

    /// A dictionary's entries up to its `>>`.
    fn entries(&mut self, depth: usize) -> Vec<(String, Node)> {
        let mut items = Vec::new();
        loop {
            self.skip_space();
            if self.starts(b">>") {
                self.at += 2;
                break;
            }
            match self.peek() {
                Some(b'/') => {
                    self.at += 1;
                    let key = String::from_utf8_lossy(self.word()).into_owned();
                    match self.value(depth) {
                        Some(v) => items.push((key, v)),
                        None => break,
                    }
                }
                _ => break,
            }
        }
        items
    }

    /// A string's bytes up to its unescaped `)`, as text.
    fn string(&mut self) -> String {
        let mut bytes = Vec::new();
        while let Some(c) = self.peek() {
            self.at += 1;
            match c {
                b'\\' => {
                    if let Some(n) = self.peek() {
                        self.at += 1;
                        bytes.push(n);
                    }
                }
                b')' => break,
                _ => bytes.push(c),
            }
        }
        decode(&bytes)
    }
}

/// A string's bytes: UTF-16 big-endian after FE FF (or little after FF FE), else Latin-1.
fn decode(bytes: &[u8]) -> String {
    let units = |data: &[u8], big: bool| -> Vec<u16> {
        data.as_chunks::<2>()
            .0
            .iter()
            .map(|&p| if big { u16::from_be_bytes(p) } else { u16::from_le_bytes(p) })
            .collect()
    };
    match bytes {
        [0xFE, 0xFF, rest @ ..] => String::from_utf16_lossy(&units(rest, true)),
        [0xFF, 0xFE, rest @ ..] => String::from_utf16_lossy(&units(rest, false)),
        _ => bytes.iter().map(|&b| char::from(b)).collect(),
    }
}

/// The engine data `bytes` hold: their top dictionary (its entries, whether or not it is in
/// `<< >>`); none when nothing can be read.
pub fn parse(bytes: &[u8]) -> Option<Node> {
    let mut p = Parser { b: bytes, at: 0 };
    p.skip_space();
    if p.starts(b"<<") {
        p.at += 2;
    }
    let items = p.entries(0);
    (!items.is_empty()).then_some(Node::Dict(items))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dictionaries_lists_numbers_names_and_strings_read() {
        let mut data = b"\n\n<<\n\t/EngineDict\n\t<<\n\t\t/Editor << /Text (".to_vec();
        data.extend_from_slice(&[0xFE, 0xFF, 0, b'H', 0, b'(', 0, b'\\', b')', 0, b'\r']);
        data.extend_from_slice(b") >>\n\t\t/Runs [ 3 .5 -.25 ]\n\t\t/On true /Kind /Roman\n\t>>\n>>");
        let n = parse(&data).unwrap();
        assert_eq!(n.at(&["EngineDict", "Editor", "Text"]).and_then(Node::text), Some("H()\r"));
        assert_eq!(n.at(&["EngineDict", "Runs"]).unwrap().numbers(), [3.0, 0.5, -0.25]);
        assert_eq!(n.at(&["EngineDict", "On"]).and_then(Node::bool), Some(true));
        assert_eq!(n.at(&["EngineDict", "Kind"]), Some(&Node::Name("Roman".into())));
        assert!(parse(b"").is_none());
        // cut short: what was read stays
        assert!(parse(b"<< /A 1 /B [ 2").unwrap().get("A").is_some());
    }
}
