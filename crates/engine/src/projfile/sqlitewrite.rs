//! Writing SQLite 3 databases whole, as the file format is documented: 4096-byte pages, the
//! schema table rooted on the first page, each table a b-tree keyed by row id, and each primary
//! key the unique index SQLite itself would keep for it. Payloads too long for a page spill onto
//! overflow pages. No free pages, no journal: a fresh file, as if every row went in at once.

use std::cmp::Ordering;

use super::sqlite::Value;

const PAGE: usize = 4096;
/// Bytes usable on a page (none reserved).
const USABLE: usize = PAGE;

/// A table to write: its name, columns (name and declared type) and rows.
pub struct NewTable<'a> {
    pub name: &'a str,
    pub columns: &'a [(&'a str, &'a str)],
    /// The primary key's columns, as indices into `columns`; empty for none. Not a lone INTEGER
    /// column (that would be the row's id: see `rowid`).
    pub key: &'a [usize],
    pub rows: Vec<Vec<Value>>,
    /// The table's own `CREATE TABLE` statement, in place of one made from `columns` and `key`
    /// (which then only say where the key is).
    pub sql: Option<&'a str>,
    /// The column that is the row's id (an `INTEGER PRIMARY KEY`): its whole numbers number the
    /// rows, and the records keep nothing there.
    pub rowid: Option<usize>,
}

impl<'a> NewTable<'a> {
    /// A table of ours: every column NOT NULL, the key `key`.
    pub fn new(
        name: &'a str,
        columns: &'a [(&'a str, &'a str)],
        key: &'a [usize],
        rows: Vec<Vec<Value>>,
    ) -> NewTable<'a> {
        NewTable { name, columns, key, rows, sql: None, rowid: None }
    }

    fn create(&self) -> String {
        if let Some(sql) = self.sql {
            return sql.to_owned();
        }
        let quote = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
        let mut parts: Vec<String> =
            self.columns.iter().map(|(name, kind)| format!("{} {kind} NOT NULL", quote(name))).collect();
        if !self.key.is_empty() {
            let names: Vec<String> =
                self.key.iter().filter_map(|&k| self.columns.get(k)).map(|(name, _)| quote(name)).collect();
            parts.push(format!("PRIMARY KEY ({})", names.join(", ")));
        }
        format!("CREATE TABLE {} ({})", quote(self.name), parts.join(", "))
    }
}

/// The database holding `tables`. Rows whose key repeats an earlier row's are left out (the key
/// is unique).
pub fn write(tables: &[NewTable]) -> Vec<u8> {
    let mut pager = Pager { pages: vec![vec![0; PAGE]] };
    let mut schema: Vec<Vec<Value>> = Vec::new();
    for table in tables {
        let mut keys: Vec<(Vec<Value>, i64)> = Vec::new();
        let mut records = Vec::new();
        let mut seen = std::collections::HashSet::new();
        // rows numbered by a column of their own: in its order, once each; rows without a whole
        // number there numbered after the others
        let rows: Vec<(Option<i64>, &Vec<Value>)> = match table.rowid {
            Some(at) => {
                let own = |row: &Vec<Value>| match row.get(at) {
                    Some(Value::Int(i)) => Some(*i),
                    _ => None,
                };
                let mut numbered: Vec<(Option<i64>, &Vec<Value>)> =
                    table.rows.iter().filter_map(|r| own(r).map(|i| (Some(i), r))).collect();
                numbered.sort_by_key(|(i, _)| *i);
                numbered.dedup_by_key(|(i, _)| *i);
                let mut next = numbered.last().and_then(|(i, _)| *i).map_or(1, |i| i.saturating_add(1));
                for r in table.rows.iter().filter(|r| own(r).is_none()) {
                    numbered.push((Some(next), r));
                    next = next.saturating_add(1);
                }
                numbered
            }
            None => table.rows.iter().map(|r| (None, r)).collect(),
        };
        for (own, row) in rows {
            let key: Vec<Value> = table.key.iter().map(|&k| row.get(k).cloned().unwrap_or(Value::Null)).collect();
            if !key.is_empty() && !seen.insert(format!("{key:?}")) {
                continue;
            }
            let rowid = own.unwrap_or(records.len() as i64 + 1);
            match table.rowid.filter(|at| *at < row.len()) {
                Some(at) => {
                    let mut kept = row.clone();
                    if let Some(slot) = kept.get_mut(at) {
                        *slot = Value::Null;
                    }
                    records.push((rowid, record(&kept)));
                }
                None => records.push((rowid, record(row))),
            }
            keys.push((key, rowid));
        }
        let root = table_tree(&mut pager, &records, None);
        schema.push(vec![
            Value::Text("table".into()),
            Value::Text(table.name.into()),
            Value::Text(table.name.into()),
            Value::Int(i64::from(root)),
            Value::Text(table.create()),
        ]);
        if !table.key.is_empty() {
            keys.sort_by(|a, b| compare_keys(&a.0, &b.0).then(a.1.cmp(&b.1)));
            let entries: Vec<Vec<u8>> = keys
                .into_iter()
                .map(|(mut key, rowid)| {
                    key.push(Value::Int(rowid));
                    record(&key)
                })
                .collect();
            let root = index_tree(&mut pager, &entries);
            let name = format!("sqlite_autoindex_{}_1", table.name);
            schema.push(vec![
                Value::Text("index".into()),
                Value::Text(name),
                Value::Text(table.name.into()),
                Value::Int(i64::from(root)),
                Value::Null,
            ]);
        }
    }
    let schema: Vec<(i64, Vec<u8>)> = schema.iter().enumerate().map(|(i, r)| (i as i64 + 1, record(r))).collect();
    table_tree(&mut pager, &schema, Some(1));
    let count = pager.pages.len() as u32;
    let mut out = pager.pages.concat();
    if let Some(h) = out.get_mut(..100) {
        header(h, count);
    }
    out
}

/// The file's first 100 bytes.
fn header(h: &mut [u8], pages: u32) {
    let mut put = |at: usize, bytes: &[u8]| {
        if let Some(slot) = h.get_mut(at..at + bytes.len()) {
            slot.copy_from_slice(bytes);
        }
    };
    put(0, b"SQLite format 3\0");
    put(16, &(PAGE as u16).to_be_bytes());
    // the rollback journal (not write-ahead), no reserved bytes, the fixed payload fractions
    put(18, &[1, 1, 0, 64, 32, 32]);
    put(24, &1u32.to_be_bytes()); // change counter
    put(28, &pages.to_be_bytes());
    put(40, &1u32.to_be_bytes()); // schema cookie
    put(44, &4u32.to_be_bytes()); // schema format
    put(56, &1u32.to_be_bytes()); // UTF-8
    put(92, &1u32.to_be_bytes()); // the size above is valid for change 1
    put(96, &3_046_001u32.to_be_bytes());
}

struct Pager {
    pages: Vec<Vec<u8>>,
}

impl Pager {
    /// A new empty page's number.
    fn alloc(&mut self) -> u32 {
        self.pages.push(vec![0; PAGE]);
        self.pages.len() as u32
    }

    fn page_mut(&mut self, n: u32) -> Option<&mut Vec<u8>> {
        self.pages.get_mut((n as usize).checked_sub(1)?)
    }
}

/// A b-tree page's kinds.
const INTERIOR_INDEX: u8 = 0x02;
const INTERIOR_TABLE: u8 = 0x05;
const LEAF_INDEX: u8 = 0x0A;
const LEAF_TABLE: u8 = 0x0D;

/// Bytes of a page's header: 8 on a leaf, 12 on an interior page (with its right-most child).
fn header_len(kind: u8) -> usize {
    if kind == LEAF_INDEX || kind == LEAF_TABLE { 8 } else { 12 }
}

/// Room for cells and their pointers on page `n` of a kind.
fn room(n: Option<u32>, kind: u8) -> usize {
    USABLE - if n == Some(1) { 100 } else { 0 } - header_len(kind)
}

/// Writes a page of `kind` holding `cells` (and `right`, an interior page's right-most child) on
/// page `n`.
fn put_page(pager: &mut Pager, n: u32, kind: u8, cells: &[Vec<u8>], right: Option<u32>) {
    let Some(page) = pager.page_mut(n) else { return };
    let h = if n == 1 { 100 } else { 0 };
    let mut end = PAGE;
    let mut pointers = Vec::with_capacity(cells.len() * 2);
    for cell in cells {
        end = end.saturating_sub(cell.len());
        if let Some(slot) = page.get_mut(end..end + cell.len()) {
            slot.copy_from_slice(cell);
        }
        pointers.extend_from_slice(&(end as u16).to_be_bytes());
    }
    let mut head = vec![kind, 0, 0];
    head.extend_from_slice(&(cells.len() as u16).to_be_bytes());
    head.extend_from_slice(&((end % 65536) as u16).to_be_bytes());
    head.push(0);
    if let Some(r) = right {
        head.extend_from_slice(&r.to_be_bytes());
    }
    head.extend_from_slice(&pointers);
    if let Some(slot) = page.get_mut(h..h + head.len()) {
        slot.copy_from_slice(&head);
    }
}

/// How much of a payload of `len` bytes stays on its page in a tree of tables (`table`) or
/// indexes; the rest goes to overflow pages.
fn local_len(len: usize, table: bool) -> usize {
    let most = if table { USABLE - 35 } else { (USABLE - 12) * 64 / 255 - 23 };
    if len <= most {
        return len;
    }
    let least = (USABLE - 12) * 32 / 255 - 23;
    let k = least + (len - least) % (USABLE - 4);
    if k <= most { k } else { least }
}

/// The payload's part of a cell: what stays on the page, then the first overflow page's number
/// when the rest spills (those pages written now).
fn spill(pager: &mut Pager, payload: &[u8], table: bool) -> Vec<u8> {
    let local = local_len(payload.len(), table);
    let (here, mut rest) = payload.split_at(local.min(payload.len()));
    let mut out = here.to_vec();
    if rest.is_empty() {
        return out;
    }
    let mut page = pager.alloc();
    out.extend_from_slice(&page.to_be_bytes());
    while !rest.is_empty() {
        let (take, after) = rest.split_at(rest.len().min(USABLE - 4));
        let next = if after.is_empty() { 0 } else { pager.alloc() };
        if let Some(p) = pager.page_mut(page) {
            if let Some(slot) = p.get_mut(..4) {
                slot.copy_from_slice(&next.to_be_bytes());
            }
            if let Some(slot) = p.get_mut(4..4 + take.len()) {
                slot.copy_from_slice(take);
            }
        }
        page = next;
        rest = after;
    }
    out
}

/// Splits `costs` (each child's cost when it sits in a cell, not on the right) into runs, each a
/// page's children: as many as fit (all but the last in cells), at least two each.
fn runs(costs: &[usize], room: usize) -> Vec<(usize, usize)> {
    let n = costs.len();
    let mut out: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < n {
        let (start, mut end, mut used) = (i, i, 0);
        while end + 1 < n {
            let c = costs.get(end).copied().unwrap_or(0);
            if used + c > room && end > start {
                break;
            }
            used += c;
            end += 1;
        }
        out.push((start, end));
        i = end + 1;
    }
    // a last run of one child takes one from the run before it
    if let [.., before, last] = out.as_mut_slice()
        && last.0 == last.1
        && before.1 > before.0 + 1
    {
        before.1 -= 1;
        last.0 -= 1;
    }
    out
}

/// Writes the b-tree of a table's `rows` (row id and record, in row-id order); its root is page
/// `root` when given (the schema's, page 1), else a new page. Returns the root.
fn table_tree(pager: &mut Pager, rows: &[(i64, Vec<u8>)], root: Option<u32>) -> u32 {
    let cells: Vec<(i64, Vec<u8>)> = rows
        .iter()
        .map(|(rowid, rec)| {
            let mut cell = Vec::with_capacity(rec.len() + 18);
            put_varint(&mut cell, rec.len() as u64);
            put_varint(&mut cell, *rowid as u64);
            cell.extend(spill(pager, rec, true));
            (*rowid, cell)
        })
        .collect();
    if cells.iter().map(|(_, c)| c.len() + 2).sum::<usize>() <= room(root, LEAF_TABLE) {
        let n = root.unwrap_or_else(|| pager.alloc());
        let only: Vec<Vec<u8>> = cells.into_iter().map(|(_, c)| c).collect();
        put_page(pager, n, LEAF_TABLE, &only, None);
        return n;
    }
    // the leaves, each with the last row id it holds
    let mut level: Vec<(u32, i64)> = Vec::new();
    let mut run: Vec<Vec<u8>> = Vec::new();
    let (mut used, mut last) = (0, 0);
    for (rowid, cell) in cells {
        if used + cell.len() + 2 > room(None, LEAF_TABLE) && !run.is_empty() {
            let n = pager.alloc();
            put_page(pager, n, LEAF_TABLE, &run, None);
            level.push((n, last));
            run.clear();
            used = 0;
        }
        used += cell.len() + 2;
        last = rowid;
        run.push(cell);
    }
    let n = pager.alloc();
    put_page(pager, n, LEAF_TABLE, &run, None);
    level.push((n, last));
    // interior levels: each cell a child and the last row id under it; the last child on the right
    let cell = |(child, key): (u32, i64)| {
        let mut c = child.to_be_bytes().to_vec();
        put_varint(&mut c, key as u64);
        c
    };
    loop {
        let costs: Vec<usize> = level.iter().map(|&c| cell(c).len() + 2).collect();
        let all: usize = costs.iter().take(costs.len().saturating_sub(1)).sum();
        let groups = if all <= room(root, INTERIOR_TABLE) {
            vec![(0, level.len().saturating_sub(1))]
        } else {
            runs(&costs, room(None, INTERIOR_TABLE))
        };
        let top = groups.len() == 1;
        let mut next = Vec::with_capacity(groups.len());
        for (start, end) in groups {
            let cells: Vec<Vec<u8>> = level.get(start..end).unwrap_or_default().iter().map(|&c| cell(c)).collect();
            let right = level.get(end).copied().unwrap_or((0, 0));
            let n = if top { root.unwrap_or_else(|| pager.alloc()) } else { pager.alloc() };
            put_page(pager, n, INTERIOR_TABLE, &cells, Some(right.0));
            next.push((n, right.1));
        }
        if top {
            return next.first().map_or(0, |r| r.0);
        }
        level = next;
    }
}

/// Writes the b-tree of an index's `entries` (records, in order); returns its root page.
fn index_tree(pager: &mut Pager, entries: &[Vec<u8>]) -> u32 {
    // each entry's payload part (its length, what stays on the page, the overflow page), made once:
    // the same on a leaf and on an interior page
    let parts: Vec<Vec<u8>> = entries
        .iter()
        .map(|rec| {
            let mut part = Vec::with_capacity(rec.len() + 9);
            put_varint(&mut part, rec.len() as u64);
            part.extend(spill(pager, rec, false));
            part
        })
        .collect();
    let size = |p: &Vec<u8>| p.len() + 2;
    if parts.iter().map(size).sum::<usize>() <= room(None, LEAF_INDEX) {
        let n = pager.alloc();
        put_page(pager, n, LEAF_INDEX, &parts, None);
        return n;
    }
    // leaves, and between each two the entry that sits in their parent
    let mut children: Vec<u32> = Vec::new();
    let mut dividers: Vec<Vec<u8>> = Vec::new();
    let mut run: Vec<Vec<u8>> = Vec::new();
    let mut used = 0;
    let mut parts = parts.into_iter().peekable();
    while let Some(part) = parts.next() {
        if used + size(&part) > room(None, LEAF_INDEX) && !run.is_empty() {
            // this entry divides the full leaf from the next; when nothing would follow it, the
            // leaf's own last entry divides instead and this one makes the last leaf
            let last = parts.peek().is_none() && run.len() > 1;
            let (divider, start) = match run.pop() {
                Some(own) if last => (own, Some(part)),
                Some(own) => {
                    run.push(own);
                    (part, None)
                }
                None => (part, None),
            };
            let n = pager.alloc();
            put_page(pager, n, LEAF_INDEX, &run, None);
            children.push(n);
            dividers.push(divider);
            run.clear();
            used = 0;
            if let Some(p) = start {
                used += size(&p);
                run.push(p);
            }
            continue;
        }
        used += size(&part);
        run.push(part);
    }
    let n = pager.alloc();
    put_page(pager, n, LEAF_INDEX, &run, None);
    children.push(n);
    // interior levels over children c0 d1 c1 … dk ck: a page's cells are its children but the
    // last, each with the divider after it; the divider after a page's last child moves up
    loop {
        let costs: Vec<usize> = dividers.iter().map(|d| d.len() + 6).chain([0]).collect();
        let all: usize = dividers.iter().map(|d| d.len() + 6).sum();
        let groups = if all <= room(None, INTERIOR_INDEX) {
            vec![(0, children.len().saturating_sub(1))]
        } else {
            runs(&costs, room(None, INTERIOR_INDEX))
        };
        let top = groups.len() == 1;
        let mut next_children = Vec::with_capacity(groups.len());
        let mut next_dividers = Vec::with_capacity(groups.len());
        for (start, end) in groups {
            let cells: Vec<Vec<u8>> = (start..end)
                .filter_map(|i| {
                    let mut c = children.get(i)?.to_be_bytes().to_vec();
                    c.extend_from_slice(dividers.get(i)?);
                    Some(c)
                })
                .collect();
            let n = pager.alloc();
            put_page(pager, n, INTERIOR_INDEX, &cells, children.get(end).copied());
            next_children.push(n);
            if let Some(up) = dividers.get(end) {
                next_dividers.push(up.clone());
            }
        }
        if top {
            return next_children.first().copied().unwrap_or(0);
        }
        children = next_children;
        dividers = next_dividers;
    }
}

/// Orders two keys as SQLite does with the BINARY collation: numbers before text before blobs,
/// text by its bytes.
fn compare_keys(a: &[Value], b: &[Value]) -> Ordering {
    let rank = |v: &Value| match v {
        Value::Null => 0,
        Value::Int(_) | Value::Real(_) => 1,
        Value::Text(_) => 2,
        Value::Blob(_) => 3,
    };
    for (x, y) in a.iter().zip(b) {
        let o = match (x, y) {
            (Value::Int(p), Value::Int(q)) => p.cmp(q),
            (Value::Int(_) | Value::Real(_), Value::Int(_) | Value::Real(_)) => {
                let f = |v: &Value| match v {
                    Value::Int(i) => *i as f64,
                    Value::Real(r) => *r,
                    _ => 0.0,
                };
                f(x).partial_cmp(&f(y)).unwrap_or(Ordering::Equal)
            }
            (Value::Text(p), Value::Text(q)) => p.as_bytes().cmp(q.as_bytes()),
            (Value::Blob(p), Value::Blob(q)) => p.cmp(q),
            _ => rank(x).cmp(&rank(y)),
        };
        if o != Ordering::Equal {
            return o;
        }
    }
    a.len().cmp(&b.len())
}

/// A record: its header (its own length, then each value's serial type), then the values.
fn record(values: &[Value]) -> Vec<u8> {
    let mut types = Vec::new();
    let mut body = Vec::new();
    for v in values {
        match v {
            Value::Null => put_varint(&mut types, 0),
            Value::Int(0) => put_varint(&mut types, 8),
            Value::Int(1) => put_varint(&mut types, 9),
            Value::Int(i) => {
                let (kind, size) = match *i {
                    -0x80..=0x7F => (1, 1),
                    -0x8000..=0x7FFF => (2, 2),
                    -0x80_0000..=0x7F_FFFF => (3, 3),
                    -0x8000_0000..=0x7FFF_FFFF => (4, 4),
                    -0x8000_0000_0000..=0x7FFF_FFFF_FFFF => (5, 6),
                    _ => (6, 8),
                };
                put_varint(&mut types, kind);
                body.extend_from_slice(i.to_be_bytes().get(8 - size..).unwrap_or_default());
            }
            Value::Real(r) => {
                put_varint(&mut types, 7);
                body.extend_from_slice(&r.to_be_bytes());
            }
            Value::Text(t) => {
                put_varint(&mut types, 13 + 2 * t.len() as u64);
                body.extend_from_slice(t.as_bytes());
            }
            Value::Blob(b) => {
                put_varint(&mut types, 12 + 2 * b.len() as u64);
                body.extend_from_slice(b);
            }
        }
    }
    // the header's length counts its own varint
    let mut len = types.len() + 1;
    while varint_len(len as u64) + types.len() > len {
        len = varint_len(len as u64) + types.len();
    }
    let mut out = Vec::with_capacity(len + body.len());
    put_varint(&mut out, len as u64);
    out.extend(types);
    out.extend(body);
    out
}

fn varint_len(v: u64) -> usize {
    let mut tmp = Vec::with_capacity(9);
    put_varint(&mut tmp, v);
    tmp.len()
}

/// A variable-length number: seven bits a byte, high bits first, but a ninth byte's eight.
fn put_varint(out: &mut Vec<u8>, v: u64) {
    if v >> 56 != 0 {
        let mut x = v >> 8;
        let mut first = [0u8; 8];
        for b in first.iter_mut().rev() {
            *b = (x & 0x7F) as u8 | 0x80;
            x >>= 7;
        }
        out.extend_from_slice(&first);
        out.push(v as u8);
        return;
    }
    let mut groups = Vec::with_capacity(8);
    let mut x = v;
    loop {
        groups.push((x & 0x7F) as u8);
        x >>= 7;
        if x == 0 {
            break;
        }
    }
    let last = groups.len() - 1;
    for (i, g) in groups.iter().rev().enumerate() {
        out.push(if i < last { g | 0x80 } else { *g });
    }
}

#[cfg(test)]
mod tests {
    use super::super::sqlite;
    use super::*;

    fn text(s: &str) -> Value {
        Value::Text(s.to_owned())
    }

    /// A key like the project file's: a UUID-shaped string (worked out in 64 bits, which a 32-bit
    /// build's `usize` overflowed).
    fn key(i: usize) -> String {
        format!("{:08X}-0000-4000-8000-{:012X}", (i as u64 * 2_654_435_761) % 0xFFFF_FFFF, i)
    }

    #[test]
    fn varints_and_records_read_back() {
        for v in [0u64, 1, 127, 128, 16_383, 16_384, 1 << 40, (1 << 56) - 1, 1 << 56, u64::MAX] {
            let mut out = Vec::new();
            put_varint(&mut out, v);
            let back = sqlite::varint_at(&out, 0);
            assert_eq!(back, Some((v as i64, out.len())), "{v}");
        }
    }

    #[test]
    fn tables_and_their_keys_read_back_small_and_large() {
        // small: everything on one page each; large: many leaves, interior levels and overflow
        for (rows, blob) in [(3usize, 10usize), (2_000, 300), (40, 9_000), (30_000, 20)] {
            let data: Vec<Vec<Value>> = (0..rows)
                .map(|i| {
                    vec![text(&key(i)), Value::Int(i as i64 % 7), Value::Blob(vec![(i % 251) as u8; blob + i % 13])]
                })
                .collect();
            let bytes = write(&[
                NewTable::new(
                    "meta_i",
                    &[("key", "TEXT"), ("value", "INTEGER")],
                    &[0],
                    vec![vec![text("v"), Value::Int(1)], vec![text("sv"), Value::Int(2)]],
                ),
                NewTable::new(
                    "things",
                    &[("id", "TEXT"), ("type", "INTEGER"), ("data", "BLOB")],
                    &[0, 1],
                    data.clone(),
                ),
                NewTable::new("empty", &[("id", "TEXT")], &[0], Vec::new()),
            ]);
            assert_eq!(bytes.len() % PAGE, 0);
            let db = sqlite::open(&bytes).unwrap();
            let t = db.table("things").unwrap();
            assert_eq!(t.columns, ["id", "type", "data"]);
            assert_eq!(t.rows, data, "{rows} rows of {blob}");
            let m = db.table("meta_i").unwrap();
            assert_eq!(m.rows[1], vec![text("sv"), Value::Int(2)]);
            assert!(db.table("empty").unwrap().rows.is_empty());
            // the key's index: every row once, in order, each pointing at its row
            let index = db.index("sqlite_autoindex_things_1").unwrap();
            assert_eq!(index.len(), rows);
            assert!(index.windows(2).all(|w| compare_keys(&w[0], &w[1]) == Ordering::Less));
            for entry in &index {
                let rowid = entry[2].as_int().unwrap() as usize;
                assert_eq!(entry[..2], data[rowid - 1][..2]);
            }
        }
    }

    #[test]
    fn a_repeated_key_is_left_out() {
        let bytes = write(&[NewTable::new(
            "t",
            &[("id", "TEXT"), ("v", "INTEGER")],
            &[0],
            vec![vec![text("a"), Value::Int(1)], vec![text("a"), Value::Int(2)], vec![text("b"), Value::Int(3)]],
        )]);
        let t = sqlite::open(&bytes).unwrap().table("t").unwrap();
        assert_eq!(t.rows, vec![vec![text("a"), Value::Int(1)], vec![text("b"), Value::Int(3)]]);
    }

    #[test]
    fn a_long_schema_spreads_over_pages_from_the_first() {
        let names: Vec<String> = (0..120).map(|i| format!("table_with_a_long_name_{i:03}")).collect();
        let tables: Vec<NewTable> = names
            .iter()
            .map(|n| NewTable::new(n, &[("id", "TEXT"), ("v", "INTEGER")], &[0], vec![vec![text(n), Value::Int(5)]]))
            .collect();
        let bytes = write(&tables);
        let db = sqlite::open(&bytes).unwrap();
        for n in &names {
            assert_eq!(db.table(n).unwrap().rows, vec![vec![text(n), Value::Int(5)]]);
        }
    }

    #[test]
    fn a_table_keeps_its_own_statement_and_rows_numbered_by_their_own_column() {
        let sql = "CREATE TABLE \"folders\" (\"n\" INTEGER PRIMARY KEY, \"name\" TEXT, \"x\" REAL)";
        let rows = vec![
            vec![Value::Int(7), text("seven"), Value::Real(0.5)],
            vec![Value::Int(2), text("two"), Value::Null],
            vec![Value::Int(7), text("again"), Value::Null],
            vec![text("no number"), text("after"), Value::Blob(vec![1, 2])],
        ];
        let bytes = write(&[NewTable { sql: Some(sql), rowid: Some(0), ..NewTable::new("folders", &[], &[], rows) }]);
        let db = sqlite::open(&bytes).unwrap();
        assert_eq!(db.tables(), vec![("folders".to_owned(), sql.to_owned())]);
        // in their numbers' order, once each; the one without a number after them
        assert_eq!(
            db.table("folders").unwrap().rows,
            vec![
                vec![Value::Int(2), text("two"), Value::Null],
                vec![Value::Int(7), text("seven"), Value::Real(0.5)],
                vec![Value::Int(8), text("after"), Value::Blob(vec![1, 2])],
            ]
        );
    }
}
