use super::*;

/// A PSD as the tests read it back.
pub(crate) struct File {
    pub width: u32,
    pub height: u32,
    pub resources: Vec<(u16, Vec<u8>)>,
    /// Bottom first, as the file keeps them.
    pub records: Vec<Rec>,
    /// R, G, B, A (each empty when the file has no flattened picture).
    pub composite: Vec<Vec<u8>>,
    /// The blocks after the layers: each key and its data.
    pub globals: Vec<([u8; 4], Vec<u8>)>,
}

impl File {
    pub fn global(&self, key: &[u8; 4]) -> Option<&[u8]> {
        self.globals.iter().find(|(k, _)| k == key).map(|(_, d)| d.as_slice())
    }
}

pub(crate) struct Rec {
    /// Left, top, right, bottom.
    pub rect: [i32; 4],
    /// Each channel's id and its pixels, unpacked.
    pub channels: Vec<(i16, Vec<u8>)>,
    pub blend: [u8; 4],
    pub opacity: u8,
    pub clipping: u8,
    pub flags: u8,
    pub name: String,
    /// Each block's key and data (with its padding).
    pub blocks: Vec<([u8; 4], Vec<u8>)>,
    pub ranges: Vec<u8>,
}

impl Rec {
    pub fn block(&self, key: &[u8; 4]) -> Option<&[u8]> {
        self.blocks.iter().find(|(k, _)| k == key).map(|(_, d)| d.as_slice())
    }

    /// Its full name from `luni`.
    pub fn unicode_name(&self) -> Option<String> {
        let d = self.block(b"luni")?;
        let n = u32::from_be_bytes(d[..4].try_into().ok()?) as usize;
        let units: Vec<u16> = (0..n).map(|i| u16::from_be_bytes([d[4 + 2 * i], d[5 + 2 * i]])).collect();
        String::from_utf16(&units).ok()
    }

    /// Its pixel at `x`, `y` on the canvas (straight RGBA; clear outside it).
    pub fn pixel(&self, x: i32, y: i32) -> [u8; 4] {
        let [l, t, r, b] = self.rect;
        if x < l || x >= r || y < t || y >= b {
            return [0; 4];
        }
        let i = ((y - t) * (r - l) + (x - l)) as usize;
        let c = |id: i16| self.channels.iter().find(|(k, _)| *k == id).map_or(0, |(_, p)| p[i]);
        [c(0), c(1), c(2), c(-1)]
    }
}

pub(crate) struct Cursor<'a> {
    pub b: &'a [u8],
    pub at: usize,
}

impl Cursor<'_> {
    pub fn new(b: &[u8]) -> Cursor<'_> {
        Cursor { b, at: 0 }
    }
    pub fn left(&self) -> usize {
        self.b.len() - self.at
    }
    pub fn f64(&mut self) -> f64 {
        f64::from_be_bytes(self.take(8).try_into().unwrap())
    }
    pub fn u64(&mut self) -> u64 {
        u64::from_be_bytes(self.take(8).try_into().unwrap())
    }
    /// A UTF-16 string with its count first.
    pub fn unicode(&mut self) -> Vec<u16> {
        let n = self.u32() as usize;
        (0..n).map(|_| self.u16()).collect()
    }
    /// A descriptor key: a zero length and four letters, or its length and letters.
    pub fn dkey(&mut self) -> String {
        let n = match self.u32() as usize {
            0 => 4,
            n => n,
        };
        String::from_utf8(self.take(n).to_vec()).unwrap()
    }
    /// A descriptor (after its version): its name, class and items.
    pub fn descriptor(&mut self) -> Desc {
        let name = self.unicode();
        let class = self.dkey();
        let n = self.u32();
        let items = (0..n).map(|_| (self.dkey(), self.dvalue())).collect();
        Desc { name, class, items }
    }
    pub fn dvalue(&mut self) -> DVal {
        match &self.key() {
            b"long" => DVal::Long(self.u32() as i32),
            b"doub" => DVal::Double(self.f64()),
            b"bool" => DVal::Bool(self.u8() != 0),
            b"TEXT" => DVal::Text(self.unicode()),
            b"enum" => DVal::Enum(self.dkey(), self.dkey()),
            b"UntF" => {
                let unit = String::from_utf8(self.take(4).to_vec()).unwrap();
                DVal::Unit(unit, self.f64())
            }
            b"Objc" => DVal::Obj(self.descriptor()),
            b"VlLs" => {
                let n = self.u32();
                DVal::List((0..n).map(|_| self.dvalue()).collect())
            }
            b"tdta" => {
                let n = self.u32() as usize;
                DVal::Raw(self.take(n).to_vec())
            }
            k => panic!("a value of type {:?}", String::from_utf8_lossy(k)),
        }
    }
    pub fn take(&mut self, n: usize) -> &[u8] {
        let s = &self.b[self.at..self.at + n];
        self.at += n;
        s
    }
    pub fn u8(&mut self) -> u8 {
        self.take(1)[0]
    }
    pub fn u16(&mut self) -> u16 {
        u16::from_be_bytes(self.take(2).try_into().unwrap())
    }
    pub fn u32(&mut self) -> u32 {
        u32::from_be_bytes(self.take(4).try_into().unwrap())
    }
    pub fn key(&mut self) -> [u8; 4] {
        self.take(4).try_into().unwrap()
    }
}

/// A descriptor as the tests read it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Desc {
    pub name: Vec<u16>,
    pub class: String,
    pub items: Vec<(String, DVal)>,
}

impl Desc {
    pub fn get(&self, key: &str) -> &DVal {
        self.items.iter().find(|(k, _)| k == key).map(|(_, v)| v).unwrap_or_else(|| panic!("no {key}"))
    }
    pub fn keys(&self) -> Vec<&str> {
        self.items.iter().map(|(k, _)| k.as_str()).collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum DVal {
    Long(i32),
    Double(f64),
    Bool(bool),
    Text(Vec<u16>),
    Enum(String, String),
    Unit(String, f64),
    Obj(Desc),
    List(Vec<DVal>),
    Raw(Vec<u8>),
}

impl DVal {
    pub fn f64(&self) -> f64 {
        match self {
            DVal::Double(v) | DVal::Unit(_, v) => *v,
            DVal::Long(v) => f64::from(*v),
            v => panic!("not a number: {v:?}"),
        }
    }
    pub fn text(&self) -> String {
        match self {
            DVal::Text(u) => String::from_utf16(u).unwrap().trim_end_matches(char::from(0)).to_owned(),
            v => panic!("not text: {v:?}"),
        }
    }
    pub fn obj(&self) -> &Desc {
        match self {
            DVal::Obj(d) => d,
            v => panic!("not a descriptor: {v:?}"),
        }
    }
    pub fn list(&self) -> &[DVal] {
        match self {
            DVal::List(l) => l,
            v => panic!("not a list: {v:?}"),
        }
    }
}

/// The text engine's data as the tests read it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Ed {
    Dict(Vec<(String, Ed)>),
    List(Vec<Ed>),
    Text(String),
    Bool(bool),
    /// A number as written.
    Num(String),
}

impl Ed {
    pub fn get(&self, key: &str) -> &Ed {
        match self {
            Ed::Dict(items) => {
                items.iter().find(|(k, _)| k == key).map(|(_, v)| v).unwrap_or_else(|| panic!("no {key}"))
            }
            v => panic!("not a dictionary: {v:?}"),
        }
    }
    pub fn at(&self, path: &[&str]) -> &Ed {
        path.iter().fold(self, |e, k| e.get(k))
    }
    pub fn keys(&self) -> Vec<&str> {
        match self {
            Ed::Dict(items) => items.iter().map(|(k, _)| k.as_str()).collect(),
            v => panic!("not a dictionary: {v:?}"),
        }
    }
    pub fn list(&self) -> &[Ed] {
        match self {
            Ed::List(l) => l,
            v => panic!("not a list: {v:?}"),
        }
    }
    pub fn num(&self) -> &str {
        match self {
            Ed::Num(n) => n,
            v => panic!("not a number: {v:?}"),
        }
    }
    pub fn text(&self) -> &str {
        match self {
            Ed::Text(t) => t,
            v => panic!("not text: {v:?}"),
        }
    }
}

/// Reads the text engine's data: a dictionary in `<<` `>>`, or bare entries.
pub(crate) fn engine(b: &[u8]) -> Ed {
    let mut at = 0;
    let skip = |at: &mut usize| {
        while b.get(*at).is_some_and(|c| matches!(c, b' ' | b'\t' | b'\n' | b'\r')) {
            *at += 1;
        }
    };
    fn entries(b: &[u8], at: &mut usize, end: Option<&[u8]>, skip: &dyn Fn(&mut usize)) -> Vec<(String, Ed)> {
        let mut out = Vec::new();
        loop {
            skip(at);
            if *at >= b.len() || end.is_some_and(|e| b[*at..].starts_with(e)) {
                if let Some(e) = end {
                    *at += e.len();
                }
                return out;
            }
            assert_eq!(b[*at], b'/', "a key at {at}");
            let from = *at + 1;
            *at = from;
            while !matches!(b[*at], b' ' | b'\t' | b'\n' | b'\r') {
                *at += 1;
            }
            let key = String::from_utf8(b[from..*at].to_vec()).unwrap();
            out.push((key, value(b, at, skip)));
        }
    }
    fn value(b: &[u8], at: &mut usize, skip: &dyn Fn(&mut usize)) -> Ed {
        skip(at);
        if b[*at..].starts_with(b"<<") {
            *at += 2;
            return Ed::Dict(entries(b, at, Some(b">>"), skip));
        }
        match b[*at] {
            b'[' => {
                *at += 1;
                let mut items = Vec::new();
                loop {
                    skip(at);
                    if b[*at] == b']' {
                        *at += 1;
                        return Ed::List(items);
                    }
                    items.push(value(b, at, skip));
                }
            }
            b'(' => {
                assert_eq!(&b[*at + 1..*at + 3], [0xFE, 0xFF]);
                *at += 3;
                // escapes undone byte by byte, then UTF-16
                let mut bytes = Vec::new();
                while b[*at] != b')' {
                    if b[*at] == b'\\' {
                        *at += 1;
                    }
                    bytes.push(b[*at]);
                    *at += 1;
                }
                *at += 1;
                let units: Vec<u16> = bytes.chunks(2).map(|p| u16::from_be_bytes([p[0], p[1]])).collect();
                Ed::Text(String::from_utf16(&units).unwrap())
            }
            _ => {
                let from = *at;
                while *at < b.len() && !matches!(b[*at], b' ' | b'\t' | b'\n' | b'\r' | b']' | b'>') {
                    *at += 1;
                }
                match &b[from..*at] {
                    b"true" => Ed::Bool(true),
                    b"false" => Ed::Bool(false),
                    n => Ed::Num(String::from_utf8(n.to_vec()).unwrap()),
                }
            }
        }
    }
    skip(&mut at);
    if b[at..].starts_with(b"<<") {
        at += 2;
        let d = Ed::Dict(entries(b, &mut at, Some(b">>"), &skip));
        skip(&mut at);
        assert_eq!(at, b.len(), "nothing after the dictionary");
        d
    } else {
        Ed::Dict(entries(b, &mut at, None, &skip))
    }
}

/// PackBits undone.
pub(crate) fn unpack(mut packed: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    while let [n, rest @ ..] = packed {
        let n = *n as i8;
        if n >= 0 {
            let k = n as usize + 1;
            out.extend_from_slice(&rest[..k]);
            packed = &rest[k..];
        } else {
            out.extend(std::iter::repeat_n(rest[0], (1 - i16::from(n)) as usize));
            packed = &rest[1..];
        }
    }
    out
}

/// A channel: its compression, then (packed) its row sizes and rows.
fn channel(c: &mut Cursor<'_>, w: usize, h: usize) -> Vec<u8> {
    let compression = c.u16();
    if compression == 0 {
        return c.take(w * h).to_vec();
    }
    assert_eq!(compression, 1);
    let sizes: Vec<usize> = (0..h).map(|_| c.u16() as usize).collect();
    let mut out = Vec::new();
    for s in sizes {
        let row = unpack(c.take(s));
        assert_eq!(row.len(), w);
        out.extend(row);
    }
    out
}

/// Reads a PSD back, checking its lengths as it goes.
pub(crate) fn read(b: &[u8]) -> File {
    let mut c = Cursor { b, at: 0 };
    assert_eq!(&c.key(), b"8BPS");
    assert_eq!(c.u16(), 1);
    c.take(6);
    assert_eq!(c.u16(), 4);
    let height = c.u32();
    let width = c.u32();
    assert_eq!((c.u16(), c.u16()), (8, 3));
    let colour = c.u32() as usize;
    c.take(colour);
    let end = c.u32() as usize + c.at;
    let mut resources = Vec::new();
    while c.at < end {
        assert_eq!(&c.key(), b"8BIM");
        let id = c.u16();
        let name = c.u8() as usize;
        c.take(name + (name + 1) % 2);
        let size = c.u32() as usize;
        resources.push((id, c.take(size).to_vec()));
        c.take(size % 2);
    }
    assert_eq!(c.at, end);
    let section_end = c.u32() as usize + c.at;
    let info_end = c.u32() as usize + c.at;
    let count = c.u16() as i16;
    assert!(count >= 0, "the count is written positive");
    let mut records = Vec::new();
    let mut lengths = Vec::new();
    for _ in 0..count {
        let (top, left, bottom, right) = (c.u32() as i32, c.u32() as i32, c.u32() as i32, c.u32() as i32);
        let n = c.u16();
        let ids: Vec<(i16, usize)> = (0..n).map(|_| (c.u16() as i16, c.u32() as usize)).collect();
        assert_eq!(&c.key(), b"8BIM");
        let blend = c.key();
        let (opacity, clipping, flags) = (c.u8(), c.u8(), c.u8());
        assert_eq!(c.u8(), 0);
        let extra_end = c.u32() as usize + c.at;
        let mask = c.u32() as usize;
        c.take(mask);
        let ranges_len = c.u32() as usize;
        let ranges = c.take(ranges_len).to_vec();
        let name_len = c.u8() as usize;
        let name = String::from_utf8_lossy(c.take(name_len)).into_owned();
        c.take((4 - (1 + name_len) % 4) % 4);
        let mut blocks = Vec::new();
        while c.at < extra_end {
            assert_eq!(&c.key(), b"8BIM");
            let key = c.key();
            let size = c.u32() as usize;
            blocks.push((key, c.take(size).to_vec()));
        }
        assert_eq!(c.at, extra_end);
        lengths.push(ids.clone());
        records.push(Rec {
            rect: [left, top, right, bottom],
            channels: ids.iter().map(|(id, _)| (*id, Vec::new())).collect(),
            blend,
            opacity,
            clipping,
            flags,
            name,
            blocks,
            ranges,
        });
    }
    for (r, ids) in records.iter_mut().zip(&lengths) {
        let [l, t, rt, bt] = r.rect;
        let (w, h) = ((rt - l).max(0) as usize, (bt - t).max(0) as usize);
        for (k, (_, len)) in ids.iter().enumerate() {
            let start = c.at;
            r.channels[k].1 = channel(&mut c, w, h);
            assert_eq!(c.at - start, *len, "a channel's length as recorded");
        }
    }
    assert!(info_end - c.at <= 1);
    c.at = info_end;
    assert_eq!(c.u32(), 0);
    let mut globals = Vec::new();
    while c.at < section_end {
        assert_eq!(&c.key(), b"8BIM");
        let key = c.key();
        let size = c.u32() as usize;
        globals.push((key, c.take(size).to_vec()));
    }
    assert_eq!(c.at, section_end);
    assert_eq!(c.u16(), 1);
    let (w, h) = (width as usize, height as usize);
    let sizes: Vec<usize> = (0..4 * h).map(|_| c.u16() as usize).collect();
    let composite = sizes
        .chunks(h.max(1))
        .map(|rows| rows.iter().flat_map(|s| unpack(c.take(*s))).collect::<Vec<u8>>())
        .collect::<Vec<_>>();
    // every row empty: no flattened picture
    assert!(composite.iter().all(|p| p.len() == w * h) || sizes.iter().all(|s| *s == 0));
    assert_eq!(c.at, b.len());
    File { width, height, resources, records, composite, globals }
}

fn layer<'a>(name: &'a str, kind: PsdKind<'a>) -> PsdLayer<'a> {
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
fn packbits_repeats_runs_of_three_or_more_and_comes_back_the_same() {
    for row in [vec![], vec![7], vec![1, 1, 1, 1, 2, 3, 4, 4, 4, 9], vec![5; 300], (0..=255).collect::<Vec<u8>>()] {
        assert_eq!(unpack(&packbits(&row)), row);
    }
    // a run of 300: runs of at most 128
    assert_eq!(packbits(&[5; 300]), [0x81, 5, 0x81, 5, 0xD5, 5]);
    // two alike stay as they are
    assert_eq!(packbits(&[1, 1, 2]), [2, 1, 1, 2]);
    assert_eq!(packbits(&[1, 1, 1, 2]), [0xFE, 1, 0, 2]);
}

#[test]
fn a_psd_has_its_header_resources_layers_folders_and_picture() {
    let (w, h) = (4u32, 3u32);
    // a half-covering red pixel at (1, 0), premultiplied; a blue layer all over
    let mut red = Raster::new(w, h);
    red.paste(1, 0, 1, 1, &[128, 0, 0, 128]);
    let mut blue = Raster::new(w, h);
    blue.paste(0, 0, w, h, &[0, 0, 255, 255].repeat((w * h) as usize));
    let layers = [
        PsdLayer { blend: None, ..layer("Group", PsdKind::GroupStart { open: false, scene: false }) },
        PsdLayer {
            opacity: 0.5,
            visible: false,
            blend: Some(BlendMode::Multiply),
            clipped: true,
            alpha_locked: true,
            ..layer("Rouge é", PsdKind::Pixels(&red))
        },
        layer("", PsdKind::GroupEnd),
        layer("Blue", PsdKind::Pixels(&blue)),
        layer("Background", PsdKind::Solid([255, 255, 255])),
    ];
    let composite = [100, 50, 0, 200].repeat((w * h) as usize);
    let f = read(&psd(w, h, "Test", &layers, &composite, PsdTimeline::Still));
    assert_eq!((f.width, f.height), (w, h));
    // what wrote it, 72 an inch, square pixels, the next id after the records
    assert_eq!(f.resources.iter().map(|(id, _)| *id).collect::<Vec<_>>(), [1057, 1005, 1064, 1044]);
    let version = &f.resources[0].1;
    assert_eq!((&version[..5], &version[5..9]), (&[0, 0, 0, 1, 1][..], &[0, 0, 0, 5][..]));
    assert_eq!(&f.resources[1].1[..8], &[0, 72, 0, 0, 0, 1, 0, 1]);
    assert_eq!(f.resources[2].1, [0, 0, 0, 2, 0x3F, 0xF0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(f.resources[3].1, 6u32.to_be_bytes());
    // bottom first: the paper, Blue, the folder's end, Rouge, the folder's start
    let names: Vec<&str> = f.records.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["Background", "Blue", "</Layer group>", "Rouge é", "Group"]);
    let [paper, blue, end, red, start] = &f.records[..] else { panic!() };
    // the paper: the whole canvas, opaque white
    assert_eq!((paper.rect, paper.pixel(3, 2)), ([0, 0, 4, 3], [255, 255, 255, 255]));
    // channels R, G, B, alpha; blending ranges for them and the grey
    assert_eq!(blue.channels.iter().map(|(id, _)| *id).collect::<Vec<_>>(), [0, 1, 2, -1]);
    assert_eq!(blue.ranges, [0, 0, 255, 255, 0, 0, 255, 255].repeat(5));
    assert_eq!((&blue.blend, blue.opacity, blue.clipping, blue.flags), (b"norm", 255, 0, 8));
    // ids from 1, bottom first, every record one; each block padded to four bytes, no more
    let id = |r: &Rec| r.block(b"lyid").map(|d| u32::from_be_bytes(d[..4].try_into().unwrap()));
    assert_eq!([id(paper), id(blue), id(end), id(red), id(start)], [Some(1), Some(2), Some(3), Some(4), Some(5)]);
    assert_eq!(blue.block(b"lyid").unwrap().len(), 4);
    assert_eq!(blue.block(b"fxrp").unwrap(), [0; 16]);
    let keys = |r: &Rec| r.blocks.iter().map(|(k, _)| String::from_utf8_lossy(k).into_owned()).collect::<Vec<_>>();
    assert_eq!(keys(blue), ["luni", "lyid", "lclr", "lsct", "fxrp"]);
    assert_eq!(blue.block(b"lclr").unwrap(), [0; 8]);
    assert_eq!(blue.block(b"lsct").unwrap(), b"\0\0\0\08BIMnorm");
    // the paper: a layer's kind alone (it has no mode)
    assert_eq!(paper.block(b"lsct").unwrap(), [0; 4]);
    // the folder's end: plain, its divider kind 3, a layer set's
    assert_eq!((&end.blend, end.opacity, end.channels.len(), end.rect), (b"norm", 255, 0, [0; 4]));
    assert_eq!(keys(end), ["luni", "lyid", "lsct", "lnsr", "lclr", "fxrp"]);
    assert_eq!(end.block(b"lsct").unwrap(), [0, 0, 0, 3]);
    assert_eq!(end.block(b"lnsr").unwrap(), b"lset");
    // the red layer: its one pixel, straight, multiply, opacity cut to 127, clipped, hidden, locked
    assert_eq!(red.rect, [1, 0, 2, 1]);
    assert_eq!(red.pixel(1, 0), [255, 0, 0, 128]);
    assert_eq!((&red.blend, red.opacity, red.clipping, red.flags), (b"mul ", 127, 1, 8 | 2 | 1));
    assert_eq!(red.unicode_name().as_deref(), Some("Rouge é"));
    // the folder: closed, Pass Through, no channels
    assert_eq!((&start.blend, start.flags & 16, start.channels.len()), (b"pass", 16, 0));
    assert_eq!(&start.block(b"lsct").unwrap()[..12], b"\0\0\0\x028BIMpass");
    // the flattened picture, straight
    assert_eq!(f.composite[0], vec![128; 12]);
    assert_eq!(f.composite[3], vec![200; 12]);
}

#[test]
fn an_empty_layer_has_no_pixels_and_a_long_name_is_cut_in_the_pascal_name_only() {
    let empty = Raster::new(8, 8);
    let long = "é".repeat(200);
    let f = read(&psd(8, 8, "Test", &[layer(&long, PsdKind::Pixels(&empty))], &[0; 256], PsdTimeline::Still));
    let r = &f.records[0];
    assert_eq!(r.rect, [0; 4]);
    assert!(r.channels.iter().all(|(_, p)| p.is_empty()));
    assert_eq!(r.unicode_name().as_deref(), Some(long.as_str()));
    // 255 bytes: 127 of the two-byte letter and half of one
    assert_eq!(r.name.chars().filter(|c| *c == 'é').count(), 127);
    assert!(r.name.ends_with(char::REPLACEMENT_CHARACTER));
}

#[test]
fn colour_is_written_straight() {
    assert_eq!(unpremultiplied(&[64, 32, 0, 128, 9, 9, 9, 0]), [128, 64, 0, 128, 0, 0, 0, 0]);
}

#[test]
fn descriptors_count_their_empty_names_terminator() {
    // the name's count 1 and its terminator, the class, no items
    assert_eq!(descriptor(&[]), [0, 0, 0, 1, 0, 0, 0, 0, 0, 0, b'n', b'u', b'l', b'l', 0, 0, 0, 0]);
    // a longer key: its length, then its letters
    let d = classed("strokeStyle", &[]);
    assert_eq!(&d[6..21], b"\0\0\0\x0bstrokeStyle");
}

fn text_sample() -> PsdText {
    PsdText {
        transform: [1.0, 0.0, 0.0, 1.0, 10.0, 20.5],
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
    }
}

#[test]
fn a_text_layer_carries_its_type_tool_data_beside_its_pixels() {
    let (w, h) = (40u32, 30u32);
    let mut ink = Raster::new(w, h);
    ink.paste(5, 12, 3, 2, &[255, 0, 0, 255].repeat(6));
    let t = text_sample();
    let other = text_sample();
    let layers = [layer("Title", PsdKind::Text(&ink, &t)), layer("Second", PsdKind::Text(&ink, &other))];
    let f = read(&psd(w, h, "Test", &layers, &vec![0; (w * h * 4) as usize], PsdTimeline::Still));
    // bottom first: Second is text layer 0, Title 1
    let r = &f.records[1];
    assert_eq!(r.name, "Title");
    // its pixels as any layer's
    assert_eq!((r.rect, r.pixel(6, 13)), ([5, 12, 8, 14], [255, 0, 0, 255]));
    let keys: Vec<&[u8; 4]> = r.blocks.iter().map(|(k, _)| k).collect();
    assert_eq!(keys, [b"luni", b"lyid", b"lclr", b"TySh", b"lsct", b"fxrp"]);
    let data = r.block(b"TySh").unwrap();
    let mut c = Cursor::new(data);
    assert_eq!(c.u16(), 1);
    assert_eq!([c.f64(), c.f64(), c.f64(), c.f64(), c.f64(), c.f64()], [1.0, 0.0, 0.0, 1.0, 10.0, 20.5]);
    assert_eq!((c.u16(), c.u32()), (50, 16));
    let d = c.descriptor();
    assert_eq!((d.name.as_slice(), d.class.as_str()), (&[0u16][..], "TxLr"));
    assert_eq!(
        d.keys(),
        ["Txt ", "textGridding", "Ornt", "AntA", "bounds", "boundingBox", "TextIndex", "VAlign", "EngineData"]
    );
    assert_eq!(d.get("Txt ").text(), "Hi (there)\rok");
    assert_eq!(d.get("textGridding"), &DVal::Enum("textGridding".into(), "None".into()));
    assert_eq!(d.get("Ornt"), &DVal::Enum("Ornt".into(), "Hrzn".into()));
    assert_eq!(d.get("AntA"), &DVal::Enum("Annt".into(), "antiAliasSharp".into()));
    let bounds = d.get("bounds").obj();
    assert_eq!((bounds.class.as_str(), bounds.keys()), ("bounds", vec!["Left", "Top ", "Rght", "Btom"]));
    assert_eq!(bounds.get("Left"), &DVal::Unit("#Pnt".into(), -15.0));
    assert_eq!(bounds.get("Btom").f64(), 4.0);
    assert_eq!(d.get("boundingBox").obj().get("Rght").f64(), 14.0);
    assert_eq!((d.get("TextIndex"), d.get("VAlign")), (&DVal::Long(1), &DVal::Long(0)));
    let DVal::Raw(engine_bytes) = d.get("EngineData") else { panic!() };
    // the unwarped warp, then four zeros, then the block's padding
    assert_eq!((c.u16(), c.u32()), (1, 16));
    let warp = c.descriptor();
    assert_eq!(warp.class, "warp");
    assert_eq!(warp.keys(), ["warpStyle", "warpValue", "warpPerspective", "warpPerspectiveOther", "warpRotate"]);
    assert_eq!(c.take(16), [0; 16]);
    assert!(c.left() < 4 && data[c.at..].iter().all(|b| *b == 0));
    // the other one is text layer 0
    let mut c = Cursor::new(f.records[0].block(b"TySh").unwrap());
    c.take(2 + 48 + 6);
    assert_eq!(c.descriptor().get("TextIndex"), &DVal::Long(0));

    // the engine data: sorted keys, one entry a line
    let text = String::from_utf8_lossy(engine_bytes);
    assert!(text.starts_with("<<\n\t/DocumentResources\n\t<<\n\t\t/FontSet [\n\t\t<<\n"));
    let at = |k: &str| text.find(k).unwrap();
    assert!(at("/DocumentResources") < at("/EngineDict") && at("/EngineDict") < at("/ResourceDict"));
    let e = engine(engine_bytes);
    assert_eq!(e.keys(), ["DocumentResources", "EngineDict", "ResourceDict"]);
    assert_eq!(e.get("DocumentResources"), e.get("ResourceDict"));
    assert_eq!(e.at(&["EngineDict", "Editor", "Text"]).text(), "Hi (there)\rok\r");
    let style = e.at(&["EngineDict", "StyleRun", "RunArray"]).list();
    assert_eq!(style.len(), 2);
    let sheet = style[0].at(&["StyleSheet", "StyleSheetData"]);
    assert_eq!(sheet.keys().len(), 33);
    let n = |k: &str| sheet.get(k).num().to_owned();
    assert_eq!(
        [n("Font"), n("FontSize"), n("Leading"), n("Tracking"), n("OutlineWidth")],
        ["0", "12", "21", "100", ".05"]
    );
    assert_eq!([n("HorizontalScale"), n("BaselineDirection"), n("Language")], ["1.0", "1", "14"]);
    let values = |k: &str| sheet.at(&[k, "Values"]).list().iter().map(|v| v.num().to_owned()).collect::<Vec<_>>();
    // alpha first
    assert_eq!(values("FillColor"), ["1.0", "1.0", ".5", "0.0"]);
    assert_eq!(values("StrokeColor"), [".5", "0.0", "0.0", "1.0"]);
    assert_eq!(sheet.at(&["FillColor", "Type"]).num(), "1");
    assert_eq!((sheet.get("FillFlag"), sheet.get("StrokeFlag")), (&Ed::Bool(true), &Ed::Bool(true)));
    let paragraph = e.at(&["EngineDict", "ParagraphRun"]);
    let props = paragraph.get("RunArray").list()[1].at(&["ParagraphSheet", "Properties"]);
    assert_eq!((props.keys().len(), props.get("Justification").num()), (21, "2"));
    let spacing: Vec<&str> = props.get("WordSpacing").list().iter().map(Ed::num).collect();
    assert_eq!(spacing, [".8", "1", "1.33"]);
    for run in ["ParagraphRun", "StyleRun"] {
        let lengths: Vec<&str> = e.at(&["EngineDict", run, "RunLengthArray"]).list().iter().map(Ed::num).collect();
        assert_eq!(lengths, ["11", "3"]);
    }
    assert_eq!(paragraph.get("IsJoinable").num(), "1");
    assert_eq!(e.at(&["EngineDict", "AntiAlias"]).num(), "4");
    let shape = &e.at(&["EngineDict", "Rendered", "Shapes", "Children"]).list()[0];
    assert_eq!(shape.at(&["Cookie", "Photoshop", "Base", "TransformPoint1"]).list().len(), 2);
    let fonts = e.at(&["ResourceDict", "FontSet"]).list();
    let names: Vec<&str> = fonts.iter().map(|f| f.get("Name").text()).collect();
    assert_eq!(names, ["Helvetica", "AdobeInvisFont", "MyriadPro-Regular"]);
    assert_eq!(e.at(&["ResourceDict", "SuperscriptSize"]).num(), ".583");
    assert_eq!(e.at(&["ResourceDict", "KinsokuSet"]).list()[1].get("Name").text(), "PhotoshopKinsokuSoft");
    // the file's text engine data after the layers
    assert!(f.global(b"Txt2").is_some());
}

#[test]
fn a_smart_object_names_its_file_and_corners_and_the_file_is_kept_once_inside() {
    let mut red = Raster::new(10, 5);
    red.paste(0, 0, 10, 5, &[255, 0, 0, 255].repeat(50));
    let inner_layers = [layer("A", PsdKind::Pixels(&red)), layer("Background", PsdKind::Solid([255; 3]))];
    let inner = psd_file(&PsdFile {
        width: 10,
        height: 5,
        app: "Test",
        layers: &inner_layers,
        composite: None,
        timeline: PsdTimeline::Still,
        linked: &[],
    });
    let mut pix = Raster::new(30, 20);
    pix.paste(5, 3, 20, 10, &[255, 0, 0, 255].repeat(200));
    let placed = PsdPlaced {
        file: "FILE-ID".into(),
        layer: "LAYER-ID".into(),
        corners: [5.0, 3.0, 25.0, 3.0, 25.0, 13.0, 5.0, 13.0],
        size: (10, 5),
    };
    let linked = [PsdLinked { id: "FILE-ID".into(), name: "Symbol 1.psd".into(), data: inner.clone() }];
    let layers = [layer("Sym", PsdKind::Placed(&pix, &placed))];
    let composite = vec![0; 30 * 20 * 4];
    let f = read(&psd_file(&PsdFile {
        width: 30,
        height: 20,
        app: "Test",
        layers: &layers,
        composite: Some(&composite),
        timeline: PsdTimeline::Still,
        linked: &linked,
    }));
    let r = &f.records[0];
    assert_eq!((r.rect, r.pixel(24, 12)), ([5, 3, 25, 13], [255, 0, 0, 255]));
    let keys: Vec<&[u8; 4]> = r.blocks.iter().map(|(k, _)| k).collect();
    assert_eq!(keys, [b"luni", b"lyid", b"lclr", b"SoLd", b"PlLd", b"lsct", b"fxrp"]);

    let so = r.block(b"SoLd").unwrap();
    let mut c = Cursor::new(so);
    assert_eq!((&c.key(), c.u32(), c.u32()), (b"soLD", 4, 16));
    let d = c.descriptor();
    assert!(c.left() < 4);
    assert_eq!(
        d.keys(),
        [
            "Idnt",
            "placed",
            "PgNm",
            "totalPages",
            "Crop",
            "frameStep",
            "duration",
            "frameCount",
            "Annt",
            "Type",
            "Trnf",
            "nonAffineTransform",
            "warp",
            "Sz  ",
            "Rslt",
            "comp",
            "compInfo",
            "ClMg"
        ]
    );
    assert_eq!((d.get("Idnt").text(), d.get("placed").text()), ("FILE-ID".into(), "LAYER-ID".into()));
    let corners: Vec<f64> = d.get("Trnf").list().iter().map(DVal::f64).collect();
    assert_eq!(corners, [5.0, 3.0, 25.0, 3.0, 25.0, 13.0, 5.0, 13.0]);
    assert_eq!(d.get("nonAffineTransform"), d.get("Trnf"));
    for (k, v) in
        [("PgNm", 1), ("totalPages", 1), ("Crop", 1), ("frameCount", 1), ("Annt", 16), ("Type", 2), ("comp", -1)]
    {
        assert_eq!(d.get(k), &DVal::Long(v), "{k}");
    }
    let step = d.get("frameStep").obj();
    assert_eq!((step.get("numerator"), step.get("denominator")), (&DVal::Long(0), &DVal::Long(600)));
    assert_eq!(d.get("compInfo").obj().get("originalCompID"), &DVal::Long(-1));
    let size = d.get("Sz  ").obj();
    assert_eq!((size.class.as_str(), size.get("Wdth").f64(), size.get("Hght").f64()), ("Pnt ", 10.0, 5.0));
    assert_eq!(d.get("Rslt"), &DVal::Unit("#Rsl".into(), 72.0));
    let warp = d.get("warp").obj();
    assert_eq!(warp.class, "warp");
    let bounds = warp.get("bounds").obj();
    assert_eq!(bounds.class, "classFloatRect");
    // the box round the corners' top left, the placed picture's size on from there
    let b: Vec<f64> = ["Top ", "Left", "Rght", "Btom"].iter().map(|k| bounds.get(k).f64()).collect();
    assert_eq!(b, [3.0, 5.0, 15.0, 8.0]);
    assert_eq!((warp.get("uOrder"), warp.get("vOrder")), (&DVal::Long(4), &DVal::Long(4)));
    assert_eq!(
        d.get("ClMg").obj().get("placedLayerOCIOConversion"),
        &DVal::Enum("placedLayerOCIOConversion".into(), "placedLayerOCIOConvertEmbedded".into())
    );

    let pl = r.block(b"PlLd").unwrap();
    let mut c = Cursor::new(pl);
    assert_eq!((&c.key(), c.u32()), (b"plcL", 3));
    let n = c.u8() as usize;
    assert_eq!(c.take(n), b"FILE-ID");
    assert_eq!([c.u32(), c.u32(), c.u32(), c.u32()], [1, 1, 16, 2]);
    let corners: Vec<f64> = (0..8).map(|_| c.f64()).collect();
    assert_eq!(corners, [5.0, 3.0, 25.0, 3.0, 25.0, 13.0, 5.0, 13.0]);
    assert_eq!((c.u32(), c.u32()), (0, 16));
    assert_eq!(&c.descriptor(), warp);
    assert!(c.left() < 4);

    // the file, kept once after the layers
    let lnk = f.global(b"lnk2").unwrap();
    assert_eq!(lnk.len() % 4, 0);
    let mut c = Cursor::new(lnk);
    let len = c.u64() as usize;
    let start = c.at;
    assert_eq!((&c.key(), c.u32()), (b"liFD", 7));
    let n = c.u8() as usize;
    assert_eq!(c.take(n), b"FILE-ID");
    assert_eq!(String::from_utf16(&c.unicode()).unwrap(), "Symbol 1.psd\0");
    assert_eq!((&c.key(), &c.key()), (b"8BPB", b"8BIM"));
    let size = c.u64() as usize;
    assert_eq!((size, c.u8()), (inner.len(), 0));
    assert_eq!(c.take(size), inner.as_slice());
    assert_eq!((c.unicode(), c.f64(), c.u8()), (vec![0], 0.0, 0));
    assert_eq!(c.at - start, len);
    assert!(lnk[c.at..].iter().all(|b| *b == 0) && lnk.len() - c.at < 4);
    // the PSD inside: no flattened picture, saying so
    let nested = read(&inner);
    assert!(nested.composite.iter().all(Vec::is_empty));
    assert_eq!(nested.resources[0].1[4], 0);
    assert_eq!(nested.records[1].pixel(9, 4), [255, 0, 0, 255]);
}

#[test]
fn the_files_text_engine_data_has_every_font_once_and_an_entry_a_text_layer() {
    let ink = Raster::new(8, 8);
    let a = text_sample();
    let mut b = text_sample();
    b.style.font = "Menlo-Regular".into();
    b.style.align = crate::text::TextAlign::Right;
    b.text = "One".into();
    b.style.runs = vec![4];
    let c = text_sample();
    // top first: a, b, c; bottom first (the data's order): c, b, a
    let layers =
        [layer("a", PsdKind::Text(&ink, &a)), layer("b", PsdKind::Text(&ink, &b)), layer("c", PsdKind::Text(&ink, &c))];
    let f = read(&psd(8, 8, "Test", &layers, &[0; 256], PsdTimeline::Still));
    let data = f.global(b"Txt2").unwrap();
    // one line, no brackets, a space at each end, then up to three zeros
    let end = data.len() - data.iter().rev().take_while(|b| **b == 0).count();
    assert!(data.len() - end < 4 && data.len().is_multiple_of(4));
    let text = &data[..end];
    assert!(text.starts_with(b" /98 << /0 7 >> /0 << /1 << /0 [ << /0 << /99 /CoolTypeFont /0 << /0 (\xFE\xFF\0H\0e"));
    assert!(text.ends_with(b" ") && !text.windows(2).any(|w| w == b"\n\t" || w == b">\n"));
    let e = engine(text);
    assert_eq!(e.keys(), ["98", "0", "1"]);
    // the fonts in the order the layers (bottom first) name them, then the engine's two
    let fonts = e.at(&["0", "1", "0"]).list();
    let names: Vec<&str> = fonts.iter().map(|f| f.at(&["0", "0", "0"]).text()).collect();
    assert_eq!(names, ["Helvetica", "Menlo-Regular", "AdobeInvisFont", "MyriadPro-Regular"]);
    let kinds: Vec<&str> = fonts.iter().map(|f| f.at(&["0", "0", "2"]).num()).collect();
    assert_eq!(kinds, ["1", "1", "0", "0"]);
    assert_eq!(fonts[0].at(&["0", "99"]).num(), "/CoolTypeFont");
    assert_eq!(e.at(&["0", "8", "0"]).list().len(), 3);
    // the defaults: all 89 keys, naming the last font
    let defaults = e.at(&["1", "2"]);
    assert_eq!((defaults.keys().len(), defaults.get("0").num(), defaults.get("1").num()), (89, "3", "12.0"));
    assert_eq!(e.at(&["0", "5", "0"]).list()[0].at(&["0", "6"]), defaults);
    let layers = e.at(&["1", "1"]).list();
    assert_eq!(layers.len(), 3);
    // b, second from the bottom
    let lb = layers[1].get("0");
    assert_eq!(lb.get("0").text(), "One\r");
    let runs = lb.at(&["5", "0"]).list();
    assert_eq!(runs.len(), 1);
    assert_eq!((runs[0].get("1").num(), runs[0].at(&["0", "0", "5", "0"]).num()), ("4", "1"));
    let run = &lb.at(&["6", "0"]).list()[0];
    assert_eq!(run.get("1").num(), "4");
    let style = run.at(&["0", "0", "6"]);
    assert_eq!(style.keys().len(), 25);
    let n = |k: &str| style.get(k).num().to_owned();
    assert_eq!([n("0"), n("1"), n("5"), n("8"), n("63")], ["1", "12.0", "21.0", "100", ".05"]);
    let fill: Vec<&str> = style.at(&["53", "0", "1"]).list().iter().map(Ed::num).collect();
    assert_eq!(fill, ["1.0", "1.0", ".5", "0.0"]);
    assert_eq!((style.get("57"), style.at(&["53", "99"]).num()), (&Ed::Bool(true), "/SimplePaint"));
    // the bottom layer: two lines, centred
    let la = layers[0].get("0");
    let lengths: Vec<&str> = la.at(&["5", "0"]).list().iter().map(|r| r.get("1").num()).collect();
    assert_eq!(lengths, ["11", "3"]);
    assert_eq!(la.at(&["5", "0"]).list()[0].at(&["0", "0", "5", "0"]).num(), "2");
    assert_eq!(la.at(&["6", "0"]).list()[0].get("1").num(), "14");
    // the string kept as its own bytes: a paragraph separator with its bracket escaped
    let glyphs = e.at(&["1", "0", "0", "1"]).list();
    assert!(glyphs.iter().any(|g| g.get("0") == &Ed::Text("\u{2029}".into())));
}

#[test]
fn a_gradients_extent_folds_its_turn_into_the_first_quarter_and_meets_the_nearer_side() {
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};
    let close = |a: f32, b: f32| (a - b).abs() < 1e-3;
    // along the width or the height: half of it
    assert!(close(half_extent(0.0, [8.0, 4.0]), 4.0));
    assert!(close(half_extent(FRAC_PI_2, [8.0, 4.0]), 2.0));
    assert!(close(half_extent(-FRAC_PI_2, [8.0, 4.0]), 2.0));
    assert!(close(half_extent(PI, [8.0, 4.0]), 4.0));
    // corner to corner of a square: half the diagonal, whichever way
    let half_diagonal = 4.0 * std::f32::consts::SQRT_2;
    for turn in [FRAC_PI_4, 3.0 * FRAC_PI_4, -FRAC_PI_4, -3.0 * FRAC_PI_4, 5.0 * FRAC_PI_4 + 2.0 * PI] {
        assert!(close(half_extent(turn, [8.0, 8.0]), half_diagonal), "{turn}");
    }
    // a wide box at 45 degrees: the top and bottom come first
    assert!(close(half_extent(FRAC_PI_4, [100.0, 2.0]), std::f32::consts::SQRT_2));
    // a line of no box: nothing
    assert_eq!(half_extent(0.3, [0.0, 0.0]), 0.0);
}

#[test]
fn a_gradient_fills_settings_give_its_angle_scale_and_stops() {
    let g = PsdGradient {
        radial: false,
        stops: vec![([1.0, 0.0, 0.0, 1.0], 0.0), ([0.0, 0.0, 1.0, 0.25], 1.0)],
        start: [0.0, 10.0],
        end: [10.0, 0.0],
    };
    let items = gradient_fill(&g, [10.0, 10.0]);
    let get = |k: &str| items.iter().find(|(key, _)| *key == k).map(|(_, v)| v.clone()).unwrap();
    // up and right on the page: 45 degrees counterclockwise; corner to corner: 100 %
    let Value::Unit(_, angle) = get("Angl") else { panic!() };
    let Value::Unit(_, scale) = get("Scl ") else { panic!() };
    assert!((angle - 45.0).abs() < 1e-3 && (scale - 100.0).abs() < 1e-3, "{angle} {scale}");
    // radial: the same line twice the scale (measured against half the extent)
    let Value::Unit(_, radial) = gradient_fill(&PsdGradient { radial: true, ..g.clone() }, [10.0, 10.0])
        .into_iter()
        .find(|(k, _)| *k == "Scl ")
        .map(|(_, v)| v)
        .unwrap()
    else {
        panic!()
    };
    assert!((radial - 200.0).abs() < 1e-3);
    // a box of nothing: the scale stays finite
    let Value::Unit(_, flat) =
        gradient_fill(&g, [0.0, 0.0]).into_iter().find(|(k, _)| *k == "Scl ").map(|(_, v)| v).unwrap()
    else {
        panic!()
    };
    assert!(flat.is_finite());
    // the stops' opacities in percent
    let Value::Named(name, class, grad) = get("Grad") else { panic!() };
    assert_eq!((name, class), (GRADIENT_NAME, "Grdn"));
    let Some((_, Value::List(opacities))) = grad.iter().find(|(k, _)| *k == "Trns") else { panic!() };
    let Value::Class(_, last) = &opacities[1] else { panic!() };
    assert_eq!(last[0], ("Opct", Value::Unit(b"#Prc", 25.0)));
}
