//! Reading SQLite 3 databases, as the file format is documented: the schema table on the first
//! page, each table's b-tree of pages (with payloads spilling onto overflow pages), indexes'
//! b-trees, and records. Enough to list a table's rows; damage ends a table where it is.

/// A value in a row.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Int(i64),
    Real(f64),
    Text(String),
    Blob(Vec<u8>),
}

impl Value {
    pub fn as_int(&self) -> Option<i64> {
        match self {
            Value::Int(v) => Some(*v),
            Value::Real(v) if v.is_finite() => Some(*v as i64),
            // a number kept as text
            Value::Text(t) => t.trim().parse().ok(),
            _ => None,
        }
    }

    pub fn as_real(&self) -> Option<f64> {
        match self {
            Value::Real(v) => Some(*v),
            Value::Int(v) => Some(*v as f64),
            Value::Text(t) => t.trim().parse().ok(),
            _ => None,
        }
    }

    pub fn as_text(&self) -> Option<&str> {
        match self {
            Value::Text(t) => Some(t),
            _ => None,
        }
    }

    /// The bytes of a blob, or of text.
    pub fn as_bytes(&self) -> Option<&[u8]> {
        match self {
            Value::Blob(b) => Some(b),
            Value::Text(t) => Some(t.as_bytes()),
            _ => None,
        }
    }
}

/// A table's columns (as its schema names them) and rows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Value>>,
}

impl Table {
    /// The value of column `name` (any case) in `row`.
    pub fn get<'a>(&self, row: &'a [Value], name: &str) -> Option<&'a Value> {
        let at = self.columns.iter().position(|c| c.eq_ignore_ascii_case(name))?;
        row.get(at)
    }
}

/// An open database.
pub struct Database<'a> {
    bytes: &'a [u8],
    page_size: usize,
    usable: usize,
    utf16: Option<bool>,
}

/// The most rows read from a table, and the most bytes a payload may have.
const MOST_ROWS: usize = 1_000_000;
const MOST_PAYLOAD: usize = 64 << 20;
/// The deepest b-tree followed.
const MOST_DEPTH: usize = 40;

/// Whether `bytes` start as a database does.
pub fn is_database(bytes: &[u8]) -> bool {
    bytes.get(..16) == Some(b"SQLite format 3\0")
}

/// The database in `bytes`; none if it isn't one.
pub fn open(bytes: &[u8]) -> Option<Database<'_>> {
    if !is_database(bytes) {
        return None;
    }
    let size = u16::from_be_bytes([*bytes.get(16)?, *bytes.get(17)?]);
    let page_size = if size == 1 { 65536 } else { usize::from(size) };
    if page_size < 512 || !page_size.is_power_of_two() {
        return None;
    }
    let reserved = usize::from(*bytes.get(20)?);
    let usable = page_size.checked_sub(reserved).filter(|u| *u >= 480)?;
    // text: UTF-8, or UTF-16 little- or big-endian
    let utf16 = match u32::from_be_bytes(bytes.get(56..60)?.try_into().ok()?) {
        2 => Some(false),
        3 => Some(true),
        _ => None,
    };
    Some(Database { bytes, page_size, usable, utf16 })
}

/// A b-tree's kind: a table's (cells keyed by row id) or an index's (cells that are records).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tree {
    Table,
    Index,
}

impl Database<'_> {
    /// The schema's entry of `kind` ("table" or "index") named `name` (any case): its root page
    /// and SQL.
    fn entry(&self, kind: &str, name: &str) -> Option<(u32, String)> {
        let schema = self.rows(1);
        let entry = schema.iter().find(|(_, r)| {
            r.first().and_then(Value::as_text) == Some(kind)
                && r.get(1).and_then(Value::as_text).is_some_and(|n| n.eq_ignore_ascii_case(name))
        })?;
        let root = u32::try_from(entry.1.get(3)?.as_int()?).ok()?;
        let sql = entry.1.get(4).and_then(Value::as_text).unwrap_or_default().to_owned();
        Some((root, sql))
    }

    /// Every table's name and `CREATE TABLE` statement, in the schema's order.
    pub fn tables(&self) -> Vec<(String, String)> {
        self.rows(1)
            .into_iter()
            .filter(|(_, r)| r.first().and_then(Value::as_text) == Some("table"))
            .filter_map(|(_, r)| {
                let name = r.get(1)?.as_text()?.to_owned();
                let sql = r.get(4).and_then(Value::as_text).unwrap_or_default().to_owned();
                Some((name, sql))
            })
            .collect()
    }

    /// The table named `name` (any case); none if there is none.
    pub fn table(&self, name: &str) -> Option<Table> {
        let (root, sql) = self.entry("table", name)?;
        let schema = Schema::of(&sql);
        let width = schema.names.len();
        let rows = if schema.without_rowid {
            // the key's columns come first in each record, then the others in order
            let order: Vec<usize> =
                schema.key.iter().copied().chain((0..width).filter(|c| !schema.key.contains(c))).collect();
            self.index_records(root)
                .into_iter()
                .map(|record| {
                    let mut row = vec![Value::Null; width.max(record.len())];
                    for (value, &column) in record.into_iter().zip(&order) {
                        if let Some(slot) = row.get_mut(column) {
                            *slot = value;
                        }
                    }
                    row
                })
                .collect()
        } else {
            self.rows(root)
                .into_iter()
                .map(|(id, mut row)| {
                    // a column that is the row's id is kept as nothing in the record
                    if let Some(slot) = schema.rowid.and_then(|at| row.get_mut(at)).filter(|v| **v == Value::Null) {
                        *slot = Value::Int(id);
                    }
                    row.resize(width.max(row.len()), Value::Null);
                    row
                })
                .collect()
        };
        Some(Table { columns: schema.names, rows })
    }

    /// The records of index `name` (any case), in its order.
    #[cfg(test)]
    pub fn index(&self, name: &str) -> Option<Vec<Vec<Value>>> {
        let (root, _) = self.entry("index", name)?;
        Some(self.index_records(root))
    }

    fn page(&self, n: u32) -> Option<&[u8]> {
        let start = (n as usize).checked_sub(1)?.checked_mul(self.page_size)?;
        self.bytes.get(start..start.checked_add(self.page_size)?)
    }

    /// The rows of the table whose b-tree starts at page `root`: each its id and values.
    fn rows(&self, root: u32) -> Vec<(i64, Vec<Value>)> {
        let mut out = Vec::new();
        let mut seen = vec![false; self.bytes.len() / self.page_size + 1];
        let mut pending = vec![root];
        // each byte of a table's payloads is in the file once: more than that is cells sharing
        // their bytes (a damaged or crafted file asking for far more memory than it has)
        let mut budget = self.bytes.len();
        while let Some(n) = pending.pop() {
            if out.len() >= MOST_ROWS {
                break;
            }
            match seen.get_mut(n as usize) {
                Some(s) if !*s => *s = true,
                _ => continue,
            }
            let Some(page) = self.page(n) else { continue };
            let h = if n == 1 { 100 } else { 0 };
            let (Some(&kind), Some(count)) = (page.get(h), be16(page, h + 3)) else { continue };
            match kind {
                // interior: the children left to right (pushed so the leftmost comes off first)
                0x05 => {
                    let mut children: Vec<u32> = (0..count)
                        .filter_map(|i| {
                            be16(page, h + 12 + 2 * usize::from(i)).and_then(|at| be32(page, usize::from(at)))
                        })
                        .collect();
                    children.extend(be32(page, h + 8));
                    pending.extend(children.into_iter().rev());
                }
                0x0D => {
                    for i in 0..count {
                        if out.len() >= MOST_ROWS {
                            break;
                        }
                        let Some(at) = be16(page, h + 8 + 2 * usize::from(i)).map(usize::from) else { break };
                        let Some((len, a)) = varint(page, at) else { continue };
                        let Some((id, b)) = varint(page, at + a) else { continue };
                        let payload = self.payload(page, at + a + b, len, Tree::Table, &mut budget);
                        if let Some(row) = payload.and_then(|p| self.record(&p)) {
                            out.push((id, row));
                        }
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// The records of the index b-tree from page `root`, in order.
    fn index_records(&self, root: u32) -> Vec<Vec<Value>> {
        let mut out = Vec::new();
        let mut seen = vec![false; self.bytes.len() / self.page_size + 1];
        let mut budget = self.bytes.len();
        self.walk_index(root, 0, &mut seen, &mut budget, &mut out);
        out
    }

    fn walk_index(&self, n: u32, depth: usize, seen: &mut [bool], budget: &mut usize, out: &mut Vec<Vec<Value>>) {
        if depth > MOST_DEPTH || out.len() >= MOST_ROWS {
            return;
        }
        match seen.get_mut(n as usize) {
            Some(s) if !*s => *s = true,
            _ => return,
        }
        let Some(page) = self.page(n) else { return };
        let h = if n == 1 { 100 } else { 0 };
        let (Some(&kind), Some(count)) = (page.get(h), be16(page, h + 3)) else { return };
        let (interior, pointers) = match kind {
            0x02 => (true, h + 12),
            0x0A => (false, h + 8),
            _ => return,
        };
        for i in 0..count {
            let Some(at) = be16(page, pointers + 2 * usize::from(i)).map(usize::from) else { break };
            let cell = if interior {
                if let Some(child) = be32(page, at) {
                    self.walk_index(child, depth + 1, seen, budget, out);
                }
                at + 4
            } else {
                at
            };
            let Some((len, a)) = varint(page, cell) else { continue };
            if let Some(record) = self.payload(page, cell + a, len, Tree::Index, budget).and_then(|p| self.record(&p)) {
                if out.len() >= MOST_ROWS {
                    return;
                }
                out.push(record);
            }
        }
        if interior && let Some(right) = be32(page, h + 8) {
            self.walk_index(right, depth + 1, seen, budget, out);
        }
    }

    /// A cell's payload of `len` bytes starting at `start` on `page`, gathered from overflow pages
    /// (taken from `budget`, none if more than is left).
    fn payload(&self, page: &[u8], start: usize, len: i64, tree: Tree, budget: &mut usize) -> Option<Vec<u8>> {
        let len = usize::try_from(len).ok().filter(|l| *l <= MOST_PAYLOAD)?;
        *budget = budget.checked_sub(len)?;
        // how much of the payload is on this page (the rest on overflow pages)
        let u = self.usable;
        let most_here = match tree {
            Tree::Table => u - 35,
            Tree::Index => (u - 12) * 64 / 255 - 23,
        };
        let local = if len <= most_here {
            len
        } else {
            let least = (u - 12) * 32 / 255 - 23;
            let k = least + (len - least) % (u - 4);
            if k <= most_here { k } else { least }
        };
        let mut payload = page.get(start..start.checked_add(local)?)?.to_vec();
        let mut next = if local < len { be32(page, start + local)? } else { 0 };
        let mut hops = 0;
        while payload.len() < len && next != 0 && hops < self.bytes.len() / self.page_size {
            let over = self.page(next)?;
            let take = (len - payload.len()).min(u - 4);
            payload.extend_from_slice(over.get(4..4 + take)?);
            next = be32(over, 0)?;
            hops += 1;
        }
        (payload.len() == len).then_some(payload)
    }

    /// A record's values.
    fn record(&self, payload: &[u8]) -> Option<Vec<Value>> {
        let (header, mut at) = varint(payload, 0)?;
        let header = usize::try_from(header).ok()?;
        let mut body = header;
        let mut values = Vec::new();
        while at < header {
            let (kind, n) = varint(payload, at)?;
            at += n;
            let (value, used) = match kind {
                0 => (Value::Null, 0),
                1..=6 => {
                    let size = match kind {
                        5 => 6,
                        6 => 8,
                        k => k as usize,
                    };
                    let bytes = payload.get(body..body.checked_add(size)?)?;
                    // big-endian, signed
                    let mut v: i64 = if bytes.first().is_some_and(|b| b & 0x80 != 0) { -1 } else { 0 };
                    for &b in bytes {
                        v = (v << 8) | i64::from(b);
                    }
                    (Value::Int(v), size)
                }
                7 => (Value::Real(f64::from_be_bytes(payload.get(body..body.checked_add(8)?)?.try_into().ok()?)), 8),
                8 => (Value::Int(0), 0),
                9 => (Value::Int(1), 0),
                k if k >= 12 && k % 2 == 0 => {
                    let size = usize::try_from((k - 12) / 2).ok()?;
                    (Value::Blob(payload.get(body..body.checked_add(size)?)?.to_vec()), size)
                }
                k if k >= 13 => {
                    let size = usize::try_from((k - 13) / 2).ok()?;
                    (Value::Text(self.text(payload.get(body..body.checked_add(size)?)?)), size)
                }
                _ => return None,
            };
            body = body.checked_add(used)?;
            values.push(value);
        }
        Some(values)
    }

    fn text(&self, bytes: &[u8]) -> String {
        match self.utf16 {
            None => String::from_utf8_lossy(bytes).into_owned(),
            Some(big) => {
                let units: Vec<u16> = bytes
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| if big { u16::from_be_bytes(*c) } else { u16::from_le_bytes(*c) })
                    .collect();
                String::from_utf16_lossy(&units)
            }
        }
    }
}

/// What a `CREATE TABLE` statement says of the table's columns.
#[derive(Debug, Default, PartialEq)]
pub struct Schema {
    pub names: Vec<String>,
    /// Each column's declared type (empty for none).
    pub types: Vec<String>,
    /// The column that is the row's id (an `INTEGER PRIMARY KEY`), if one is.
    pub rowid: Option<usize>,
    /// The primary key's columns, in the key's order.
    pub key: Vec<usize>,
    /// Declared `WITHOUT ROWID`: the rows are kept in an index b-tree.
    pub without_rowid: bool,
    /// Has a `UNIQUE` constraint or a `COLLATE` clause: an index SQLite keeps for it, or the key's
    /// order, isn't what a plain key gives.
    pub special: bool,
}

/// Whether `flat` (in capitals) holds `word` as a word of its own.
fn has_word(flat: &str, word: &str) -> bool {
    flat.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).any(|w| w == word)
}

/// The words that end a column's type and start its constraints.
const CONSTRAINTS: [&str; 11] =
    ["CONSTRAINT", "PRIMARY", "NOT", "NULL", "UNIQUE", "CHECK", "DEFAULT", "COLLATE", "REFERENCES", "GENERATED", "AS"];

impl Schema {
    pub fn of(sql: &str) -> Schema {
        let (Some(open), Some(close)) = (sql.find('('), sql.rfind(')')) else {
            return Schema::default();
        };
        let after = sql.get(close + 1..).unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ");
        let without_rowid = after.to_ascii_uppercase().contains("WITHOUT ROWID");
        let inside = sql.get(open + 1..close).unwrap_or_default();
        let mut parts = Vec::new();
        let (mut depth, mut from) = (0i32, 0usize);
        for (i, c) in inside.char_indices() {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                ',' if depth == 0 => {
                    parts.push(inside.get(from..i).unwrap_or_default());
                    from = i + 1;
                }
                _ => {}
            }
        }
        parts.push(inside.get(from..).unwrap_or_default());
        let unquote =
            |s: &str| s.trim().trim_matches(|c| c == '"' || c == '`' || c == '[' || c == ']' || c == '\'').to_owned();
        let mut names = Vec::new();
        let mut types = Vec::new();
        let mut integer = Vec::new();
        let mut special = false;
        // the primary key: a column's own (and whether it is the row's id), or the table's columns
        let mut rowid = None;
        let mut own_key = None;
        let mut table_key = Vec::new();
        for part in parts {
            // the words in capitals, one space apart (as `PRIMARY KEY` may not be)
            let flat = part.split_whitespace().collect::<Vec<_>>().join(" ").to_ascii_uppercase();
            let key = flat.find("PRIMARY KEY").and_then(|at| flat.get(at + "PRIMARY KEY".len()..));
            special |=
                has_word(&flat, "UNIQUE") || has_word(&flat, "COLLATE") || (key.is_some() && has_word(&flat, "DESC"));
            // table constraints, not columns (their keyword may run into a parenthesis)
            let word: String = flat.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
            if ["PRIMARY", "UNIQUE", "CHECK", "FOREIGN", "CONSTRAINT"].contains(&word.as_str()) {
                if let Some(list) =
                    key.and_then(|k| k.split_once('(')).and_then(|(_, l)| l.split_once(')')).map(|(l, _)| l)
                {
                    // in capitals: names are matched in any case
                    table_key =
                        list.split(',').map(|c| unquote(c.split_whitespace().next().unwrap_or_default())).collect();
                }
                continue;
            }
            let mut words = part.split_whitespace();
            let name = unquote(words.next().unwrap_or_default());
            let kind: Vec<&str> =
                words.take_while(|w| !CONSTRAINTS.contains(&w.to_ascii_uppercase().as_str())).collect();
            let is_integer = kind.first().is_some_and(|t| t.eq_ignore_ascii_case("INTEGER"));
            if key.is_some() {
                own_key = Some(names.len());
            }
            // the row's id: an INTEGER PRIMARY KEY, though not one declared DESC there
            if is_integer && key.is_some_and(|k| !k.trim_start().starts_with("DESC")) {
                rowid = Some(names.len());
            }
            names.push(name);
            types.push(kind.join(" "));
            integer.push(is_integer);
        }
        let key: Vec<usize> = match own_key {
            Some(at) => vec![at],
            None => table_key.iter().filter_map(|k| names.iter().position(|n| n.eq_ignore_ascii_case(k))).collect(),
        };
        // a table constraint's lone INTEGER column is the row's id too
        if rowid.is_none()
            && own_key.is_none()
            && let [only] = key.as_slice()
            && integer.get(*only) == Some(&true)
        {
            rowid = Some(*only);
        }
        if without_rowid {
            rowid = None;
        }
        Schema { names, types, rowid, key, without_rowid, special }
    }
}

fn be16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*b.get(at)?, *b.get(at.checked_add(1)?)?]))
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

#[cfg(test)]
pub(crate) fn varint_at(b: &[u8], at: usize) -> Option<(i64, usize)> {
    varint(b, at)
}

/// A variable-length number (up to 9 bytes, seven bits each but the ninth's eight) and its length.
fn varint(b: &[u8], at: usize) -> Option<(i64, usize)> {
    let mut v: u64 = 0;
    for i in 0..9 {
        let byte = *b.get(at.checked_add(i)?)?;
        if i == 8 {
            return Some((((v << 8) | u64::from(byte)) as i64, 9));
        }
        v = (v << 7) | u64::from(byte & 0x7F);
        if byte & 0x80 == 0 {
            return Some((v as i64, i + 1));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_and_row_id_columns_are_found_however_written() {
        let s = |sql: &str| {
            let s = Schema::of(sql);
            (s.rowid, s.key, s.without_rowid)
        };
        assert_eq!(s("CREATE TABLE t(id INTEGER PRIMARY KEY, x)"), (Some(0), vec![0], false));
        assert_eq!(s("CREATE TABLE t(x, id integer not null primary\n  key autoincrement)"), (Some(1), vec![1], false));
        assert_eq!(s("CREATE TABLE t(x TEXT, id INTEGER, PRIMARY KEY(id))"), (Some(1), vec![1], false));
        assert_eq!(
            s("CREATE TABLE t(\"id\" INTEGER, CONSTRAINT k PRIMARY KEY (\"ID\" ASC))"),
            (Some(0), vec![0], false)
        );
        assert_eq!(s("CREATE TABLE \"k\" (\"key\" TEXT PRIMARY KEY NOT NULL, \"value\" BLOB)"), (None, vec![0], false));
        assert_eq!(
            s("CREATE TABLE \"o\" (\"ownerId\" TEXT NOT NULL, \"ownerType\" INTEGER NOT NULL, \"x\" INTEGER, \
               PRIMARY KEY (\"ownerId\", \"ownerType\"))"),
            (None, vec![0, 1], false)
        );
        assert_eq!(s("CREATE TABLE w(a TEXT, b TEXT PRIMARY KEY) WITHOUT ROWID"), (None, vec![1], true));
        // not the row's id: another type, the DESC quirk
        assert_eq!(s("CREATE TABLE t(IntegerName TEXT PRIMARY KEY)").0, None);
        assert_eq!(s("CREATE TABLE t(id INTEGER PRIMARY KEY DESC)").0, None);
        assert_eq!(s("CREATE TABLE t(id INT PRIMARY KEY)").0, None);
        assert_eq!(Schema::of("CREATE TABLE t(a, b)").names, ["a", "b"]);
    }

    #[test]
    fn column_types_and_what_needs_more_than_a_plain_key_are_seen() {
        let s = Schema::of("CREATE TABLE f(\"id\" TEXT PRIMARY KEY NOT NULL, n VARCHAR(20) DEFAULT 'x', d, b blob)");
        assert_eq!(s.types, ["TEXT", "VARCHAR(20)", "", "blob"]);
        assert!(!s.special);
        assert!(Schema::of("CREATE TABLE u(a TEXT UNIQUE, b)").special);
        assert!(Schema::of("CREATE TABLE u(a TEXT, b, UNIQUE (a, b))").special);
        assert!(Schema::of("CREATE TABLE u(a TEXT PRIMARY KEY COLLATE NOCASE)").special);
        assert!(Schema::of("CREATE TABLE u(a TEXT, PRIMARY KEY (a DESC))").special);
        // a word that only holds one of those isn't one
        assert!(!Schema::of("CREATE TABLE u(unique_id TEXT, collated INTEGER)").special);
    }

    #[test]
    fn other_files_are_refused() {
        assert!(open(b"not a database").is_none());
        let mut bad = b"SQLite format 3\0".to_vec();
        bad.resize(100, 0);
        // a page size that isn't a power of two
        bad[16] = 0x03;
        assert!(open(&bad).is_none());
    }
}
