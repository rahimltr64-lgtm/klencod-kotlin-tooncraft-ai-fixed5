//! The fonts text layers can name beside the built-in one: the app's Fonts folder (the fonts the
//! user imported, read at start), the system's fonts where the platform lets us read them, Import
//! Font (files copied into the Fonts folder and taken in at once), and the Typeface list pushed
//! over the Properties panel, each row's name drawn in its own font. With the system's fonts come
//! the platform's fallback families, which draw the characters a text's font lacks.

use std::path::{Path, PathBuf};

use tooncraft_engine::text::fonts::{self, FaceEntry, Fallback, FallbackFaces};
use tooncraft_engine::text::layout::draw_name;

use crate::editor::text::typeface_face;
use crate::{ImportFile, Session, Thumbnail};

/// The Typeface list: the names, and the selected text layer's typeface's place among them.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct TypefacePage {
    pub names: Vec<String>,
    pub chosen: Option<u32>,
}

/// What Import Font took in: the families of the faces now ours, and a line for each file it
/// couldn't take.
#[derive(Clone, Debug, Default, PartialEq, Eq, uniffi::Record)]
pub struct FontImport {
    pub families: Vec<String>,
    pub failed: Vec<String>,
}

/// The Typeface page's sizes (interface units, from the page's top) and the shares of the
/// foreground colour its button is drawn in.
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct TypefaceLooks {
    /// The Import Font button: its top, its inset from either side, its height, corners and label.
    pub button_top: f32,
    pub button_inset: f32,
    pub button_height: f32,
    pub button_radius: f32,
    pub button_label_size: f32,
    /// The foreground colour's alpha for the button's ground and for its label.
    pub button_fill_alpha: f32,
    pub button_label_alpha: f32,
    /// Where the list starts, and each row (a line under each) and its name's size.
    pub list_top: f32,
    pub row: f32,
    pub label_size: f32,
}

/// The page's header (the way back) is as tall as the pushed pages'; the button under it.
const BUTTON_TOP: f32 = 50.0;
/// The list starts this far under the button's top.
const LIST_UNDER_BUTTON: f32 = 50.0;
/// Each row's name: its font at this size.
pub const TYPEFACE_LABEL: f32 = 20.0;

#[uniffi::export]
pub fn typeface_looks() -> TypefaceLooks {
    TypefaceLooks {
        button_top: BUTTON_TOP,
        button_inset: 14.0,
        button_height: 44.0,
        button_radius: 8.0,
        button_label_size: 20.0,
        button_fill_alpha: 0.1,
        button_label_alpha: 0.9,
        list_top: BUTTON_TOP + LIST_UNDER_BUTTON,
        row: crate::brush_sizes().picker_row,
        label_size: TYPEFACE_LABEL,
    }
}

/// Typeface `name` drawn in its own font (see [`typeface_face`]) at the rows' size, `scale`
/// pixels a unit: white, its alpha the ink (premultiplied RGBA), as tall as the font's line.
/// None when its font can't be read.
#[uniffi::export]
pub fn typeface_label(name: String, scale: f32) -> Option<Thumbnail> {
    let face = typeface_face(&name)?;
    let (width, height, pixels) = draw_name(face, &name, TYPEFACE_LABEL * scale)?;
    Some(Thumbnail { width, height, pixels })
}

/// A font file of our own for samples and tests: built-in face `face` (lightest first) under
/// family `family` and PostScript name `postscript`, its style "Regular".
pub fn sample_font(face: usize, family: &str, postscript: &str) -> Option<Vec<u8>> {
    fonts::renamed_copy(fonts::BUILT_IN.get(face)?, family, "Regular", postscript)
}

/// A face drawing interface text in characters the interface font (Inter) lacks, such as names
/// in other scripts: the face a text layer's fallback takes for them (the platform's fallback
/// families, the reader's language first), for an interface laying its own text out.
#[derive(Clone, Copy)]
pub struct InterfaceFace(&'static FaceEntry);

impl InterfaceFace {
    /// A name no other face has: its PostScript name, its file and its place in it.
    pub fn key(&self) -> String {
        let file = self.0.path().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        format!("{} {file}#{}", self.0.postscript, self.0.index)
    }

    /// Its family's name.
    pub fn family(&self) -> &str {
        &self.0.family
    }

    /// Its place in a collection file (0 in a file of one face).
    pub fn index(&self) -> u32 {
        self.0.index
    }

    /// Where it comes in the fallback order (lower first): the order to lay faces in after the
    /// interface font, so each character comes from the face text layers take it from.
    pub fn rank(&self) -> usize {
        fonts::fallback_rank(self.0)
    }

    /// Its file's bytes, read when first asked for (a large file takes a moment: best off the
    /// interface's thread) and kept while the app runs.
    pub fn bytes(&self) -> Option<&'static [u8]> {
        self.0.data()
    }
}

impl PartialEq for InterfaceFace {
    fn eq(&self, o: &InterfaceFace) -> bool {
        std::ptr::eq(self.0, o.0)
    }
}

impl Eq for InterfaceFace {}

impl std::hash::Hash for InterfaceFace {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        std::ptr::hash(self.0, h);
    }
}

impl std::fmt::Debug for InterfaceFace {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("InterfaceFace").field(&self.0.postscript).field(&self.0.path()).finish()
    }
}

/// The face drawing character `c` of interface text at weight `weight` (100 thin to 900 heavy)
/// where Inter lacks it; none where Inter has it, where it takes no room (spaces, controls,
/// joiners) or where no face has it.
pub fn interface_fallback(c: char, weight: u16) -> Option<InterfaceFace> {
    if c.is_ascii() || c.is_whitespace() || c.is_control() || tooncraft_engine::text::layout::is_invisible(c) {
        return None;
    }
    // Inter, built in, is the interface's own font
    fonts::fallback_face(c, weight, false).filter(|f| f.path().is_some()).map(InterfaceFace)
}

/// The endings of the files Import Font offers, for a file dialog's filter.
#[uniffi::export]
pub fn font_import_endings() -> Vec<String> {
    fonts::FONT_ENDINGS.iter().map(|e| (*e).to_owned()).collect()
}

/// The kinds of file Import Font's picker offers, as the system's media types (fonts are often
/// handed over as plain data; what isn't a font is told).
#[uniffi::export]
pub fn font_import_types() -> Vec<String> {
    [
        "font/ttf",
        "font/otf",
        "font/collection",
        "font/sfnt",
        "application/x-font-ttf",
        "application/x-font-otf",
        "application/vnd.ms-opentype",
        "application/font-sfnt",
        "application/octet-stream",
    ]
    .map(str::to_owned)
    .to_vec()
}

/// How deep in the system's font folders font files are looked for.
const SYSTEM_DEPTH: usize = 4;

/// The folders the platform keeps its fonts in, those readable by apps.
pub fn system_font_folders() -> Vec<PathBuf> {
    let var = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let home = var("HOME");
    let mut out: Vec<PathBuf> = Vec::new();
    if cfg!(target_os = "android") {
        out.extend(["/system/fonts", "/product/fonts"].map(PathBuf::from));
    } else if cfg!(target_os = "windows") {
        out.extend(var("WINDIR").or_else(|| var("SystemRoot")).map(|w| w.join("Fonts")));
        out.extend(var("LOCALAPPDATA").map(|l| l.join("Microsoft").join("Windows").join("Fonts")));
    } else if cfg!(target_os = "macos") {
        out.extend(["/System/Library/Fonts", "/Library/Fonts"].map(PathBuf::from));
        out.extend(home.map(|h| h.join("Library").join("Fonts")));
    } else {
        out.extend(["/usr/share/fonts", "/usr/local/share/fonts"].map(PathBuf::from));
        out.extend(
            var("XDG_DATA_HOME")
                .or_else(|| home.as_ref().map(|h| h.join(".local").join("share")))
                .map(|d| d.join("fonts")),
        );
        out.extend(home.map(|h| h.join(".fonts")));
    }
    out
}

/// The platform's fallback families, in its order: Android's from its font configuration, else
/// the families each desktop system falls back to (those for one language marked so).
pub fn system_fallbacks() -> Vec<Fallback> {
    if cfg!(target_os = "android") {
        for config in ["/system/etc/fonts.xml", "/system/etc/font_fallback.xml"] {
            if let Ok(xml) = std::fs::read_to_string(config) {
                let list = android_fallbacks(&xml, Path::new("/system/fonts"));
                if !list.is_empty() {
                    return list;
                }
            }
        }
        return Vec::new();
    }
    let families: &[(&str, &[&str])] = if cfg!(target_os = "windows") {
        &[
            ("Segoe UI", &[]),
            ("Segoe UI Emoji", &[]),
            ("Segoe UI Symbol", &[]),
            ("Segoe UI Historic", &[]),
            ("Nirmala UI", &[]),
            ("Ebrima", &[]),
            ("Gadugi", &[]),
            ("Leelawadee UI", &[]),
            ("Myanmar Text", &[]),
            ("Javanese Text", &[]),
            ("Mongolian Baiti", &[]),
            ("Microsoft Himalaya", &[]),
            ("Microsoft New Tai Lue", &[]),
            ("Microsoft PhagsPa", &[]),
            ("Microsoft Tai Le", &[]),
            ("Microsoft Yi Baiti", &[]),
            ("Sylfaen", &[]),
            ("Microsoft YaHei UI", &["zh-Hans"]),
            ("Microsoft JhengHei UI", &["zh-Hant"]),
            ("Yu Gothic UI", &["ja"]),
            ("Malgun Gothic", &["ko"]),
            ("SimSun-ExtB", &["zh-Hans"]),
            ("SimSun-ExtG", &["zh-Hans"]),
            ("Cambria Math", &[]),
            ("Arial", &[]),
            ("Tahoma", &[]),
            ("Arial Unicode MS", &[]),
        ]
    } else if cfg!(target_os = "macos") {
        &[
            ("Helvetica Neue", &[]),
            ("Helvetica", &[]),
            ("Lucida Grande", &[]),
            ("Arial Hebrew", &[]),
            ("Geeza Pro", &[]),
            ("Thonburi", &[]),
            ("Kohinoor Devanagari", &[]),
            ("PingFang SC", &["zh-Hans"]),
            ("PingFang TC", &["zh-Hant"]),
            ("PingFang HK", &["zh-Hant"]),
            ("Hiragino Sans", &["ja"]),
            ("Hiragino Kaku Gothic ProN", &["ja"]),
            ("Apple SD Gothic Neo", &["ko"]),
            ("Apple Symbols", &[]),
            ("STIXGeneral", &[]),
            ("Arial Unicode MS", &[]),
        ]
    } else {
        &[
            ("Noto Sans", &[]),
            ("DejaVu Sans", &[]),
            ("Liberation Sans", &[]),
            ("Noto Sans Hebrew", &[]),
            ("Noto Sans Arabic", &[]),
            ("Noto Sans Devanagari", &[]),
            ("Noto Sans Thai", &[]),
            ("Noto Sans CJK SC", &["zh-Hans"]),
            ("Noto Sans CJK TC", &["zh-Hant"]),
            ("Noto Sans CJK JP", &["ja"]),
            ("Noto Sans CJK KR", &["ko"]),
            ("WenQuanYi Zen Hei", &["zh-Hans"]),
            ("Droid Sans Fallback", &[]),
            ("Noto Sans Symbols", &[]),
            ("Noto Sans Symbols2", &[]),
            ("Noto Sans Math", &[]),
            ("FreeSans", &[]),
            ("Unifont", &[]),
        ]
    };
    families.iter().map(|(name, langs)| Fallback::family(name, langs)).collect()
}

/// The text of `xml` with its comments left out.
fn without_comments(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(at) = rest.find("<!--") {
        out.push_str(rest.get(..at).unwrap_or_default());
        let after = rest.get(at..).unwrap_or_default();
        rest = after.find("-->").and_then(|end| after.get(end + 3..)).unwrap_or_default();
    }
    out.push_str(rest);
    out
}

/// The value of attribute `name` in a tag's attributes `attrs` (`a="b" c="d"`).
fn attribute<'a>(attrs: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = attrs;
    while let Some(eq) = rest.find('=') {
        let key = rest.get(..eq)?.split_whitespace().last().unwrap_or_default();
        let after = rest.get(eq + 1..)?.trim_start();
        let quote = after.chars().next().filter(|q| matches!(q, '"' | '\''))?;
        let body = after.get(1..)?;
        let end = body.find(quote)?;
        if key == name {
            return body.get(..end);
        }
        rest = body.get(end + 1..)?;
    }
    None
}

/// Whether a tag's name ends where `tail` (the text after the name looked for) starts.
fn name_ends(tail: &str) -> bool {
    tail.starts_with(|c: char| c.is_whitespace() || c == '>' || c == '/')
}

/// The fallback families of an Android font configuration (`fonts.xml`): its families without a
/// name, in order, each with its font files (in folder `dir`) and their places in them and its
/// languages; faces only for serif fonts left out, and the named families (and lists of them).
pub fn android_fallbacks(xml: &str, dir: &Path) -> Vec<Fallback> {
    let xml = without_comments(xml);
    let mut out = Vec::new();
    let mut rest = xml.as_str();
    while let Some(at) = rest.find("<family") {
        let tail = rest.get(at + "<family".len()..).unwrap_or_default();
        // a list of families (a named family made of others): passed over whole
        if let Some(list) = tail.strip_prefix("-list") {
            rest = list.find("</family-list>").and_then(|e| list.get(e..)).unwrap_or_default();
            continue;
        }
        if !name_ends(tail) {
            rest = tail;
            continue;
        }
        let Some(close) = tail.find('>') else { break };
        let attrs = tail.get(..close).unwrap_or_default();
        let opened = tail.get(close + 1..).unwrap_or_default();
        let (body, after) = match opened.find("</family>") {
            Some(end) => (opened.get(..end).unwrap_or_default(), opened.get(end..).unwrap_or_default()),
            None => (opened, ""),
        };
        rest = after;
        if attrs.trim_end().ends_with('/') || attribute(attrs, "name").is_some() {
            continue;
        }
        let langs: Vec<String> = attribute(attrs, "lang")
            .map(|l| l.split([',', ' ']).filter(|t| !t.is_empty()).map(str::to_owned).collect())
            .unwrap_or_default();
        let mut files: Vec<(PathBuf, u32)> = Vec::new();
        let mut fonts = body;
        while let Some(f) = fonts.find("<font") {
            let ftail = fonts.get(f + "<font".len()..).unwrap_or_default();
            let Some(fclose) = ftail.find('>') else { break };
            let fattrs = ftail.get(..fclose).unwrap_or_default();
            let text = ftail.get(fclose + 1..).unwrap_or_default();
            let name = text.get(..text.find('<').unwrap_or(text.len())).unwrap_or_default().trim();
            fonts = text;
            if !name_ends(ftail) || name.is_empty() {
                continue;
            }
            if attribute(fattrs, "fallbackFor").is_some_and(|f| f != "sans-serif") {
                continue;
            }
            let index = attribute(fattrs, "index").and_then(|i| i.trim().parse().ok()).unwrap_or(0);
            let file = (dir.join(name), index);
            if !files.contains(&file) {
                files.push(file);
            }
        }
        if !files.is_empty() {
            out.push(Fallback { faces: FallbackFaces::Files(files), langs });
        }
    }
    out
}

/// The ending a font file of `bytes` takes: a collection's, OpenType's with CFF outlines, else
/// TrueType's.
fn sniffed_ending(bytes: &[u8]) -> &'static str {
    match bytes.get(..4) {
        Some(b"ttcf") => "ttc",
        Some(b"OTTO") => "otf",
        _ => "ttf",
    }
}

/// Where an imported font file named `name` goes in `dir`: its own name (folders left out, unsafe
/// characters made underscores, a font's ending added when it has none), or that name with a
/// number where another file has it; the file already there when it holds the same bytes.
fn place_for(dir: &Path, name: &str, bytes: &[u8]) -> Option<PathBuf> {
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = base.chars().map(|c| if c.is_control() || "<>:\"|?*".contains(c) { '_' } else { c }).collect();
    let clean = clean.trim().trim_start_matches('.');
    let (stem, ending) = match clean.rsplit_once('.') {
        Some((s, e)) if fonts::FONT_ENDINGS.iter().any(|f| e.eq_ignore_ascii_case(f)) => (s, e.to_lowercase()),
        _ => (clean, sniffed_ending(bytes).to_owned()),
    };
    let stem = if stem.trim().is_empty() { "Font" } else { stem.trim() };
    (1..1000).find_map(|k| {
        let file = if k == 1 { format!("{stem}.{ending}") } else { format!("{stem} {k}.{ending}") };
        let path = dir.join(file);
        match std::fs::read(&path) {
            Ok(had) => (had == bytes).then_some(path),
            Err(_) => (!path.exists()).then_some(path),
        }
    })
}

/// Copies one picked font file into Fonts folder `dir` (written whole: beside, then moved in) and
/// registers it. Returns the families of its faces, or why it wasn't taken.
fn import_one(dir: Option<&Path>, file: &ImportFile) -> Result<Vec<String>, String> {
    if fonts::faces_in(&file.bytes).is_empty() {
        return Err("not a font this app can draw".to_owned());
    }
    let dir = dir.ok_or("there is no Fonts folder")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = place_for(dir, &file.name, &file.bytes).ok_or("too many fonts of that name")?;
    if !path.exists() {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let beside = dir.join(format!(".{name}.new"));
        std::fs::write(&beside, &file.bytes).map_err(|e| e.to_string())?;
        std::fs::rename(&beside, &path).map_err(|e| {
            let _ = std::fs::remove_file(&beside);
            e.to_string()
        })?;
    }
    let mut families: Vec<String> = Vec::new();
    for f in fonts::register_file(&path) {
        if !families.contains(&f.family) {
            families.push(f.family.clone());
        }
    }
    if families.is_empty() {
        return Err("its file couldn't be read back".to_owned());
    }
    Ok(families)
}

#[uniffi::export]
impl Session {
    /// Reads the fonts kept in `path` (the app's Fonts folder, made when a font is first
    /// imported) and keeps imported fonts there from now on. Text layers naming them are drawn
    /// in them at once.
    pub fn set_font_folder(&self, path: String) {
        let dir = PathBuf::from(path);
        let before = fonts::generation();
        fonts::register_folder(&dir, 1);
        self.with(|st| {
            st.font_dir = Some(dir);
            if fonts::generation() != before {
                st.editor.redraw_texts();
            }
        });
    }

    /// Takes in the system's fonts (the platform's font folders apps may read) for text layers
    /// and the Typeface list; text layers naming them are drawn in them at once. Reads only each
    /// file's names; may take a moment, so an app can call it off its interface's thread. Returns
    /// how many faces were new.
    pub fn use_system_fonts(&self) -> u32 {
        let before = fonts::generation();
        let n: usize = system_font_folders().iter().map(|d| fonts::register_folder(d, SYSTEM_DEPTH)).sum();
        fonts::set_fallbacks(system_fallbacks());
        log::info!("{n} system font faces, {} fallback families", fonts::fallback_list().len());
        if fonts::generation() != before {
            self.edit(|e| e.redraw_texts());
        }
        u32::try_from(n).unwrap_or(u32::MAX)
    }

    /// The reader's languages, the first preferred (BCP 47 tags such as "ja-JP"): where several
    /// of the platform's fallback families have a character a text's font lacks, the one for the
    /// reader's language draws it. Texts are drawn again when it changes anything.
    pub fn set_languages(&self, languages: Vec<String>) {
        let before = fonts::generation();
        fonts::set_languages(languages);
        if fonts::generation() != before {
            self.edit(|e| e.redraw_texts());
        }
    }

    /// Import Font: the font files a picker handed over (TrueType, OpenType, collections),
    /// copied into the Fonts folder and taken in at once; text layers naming them are drawn in
    /// them. What isn't a font (or couldn't be kept) is told of in a line.
    pub fn import_fonts(&self, files: Vec<ImportFile>) -> FontImport {
        let dir = self.with(|st| st.font_dir.clone());
        let before = fonts::generation();
        let mut report = FontImport::default();
        for file in &files {
            match import_one(dir.as_deref(), file) {
                Ok(families) => {
                    for f in families {
                        if !report.families.contains(&f) {
                            report.families.push(f);
                        }
                    }
                }
                Err(why) => report.failed.push(format!("{}: {why}", file.name)),
            }
        }
        if fonts::generation() != before {
            self.edit(|e| e.redraw_texts());
        }
        crate::applog::work::told(
            "import",
            !report.failed.is_empty(),
            &format!(
                "{} font files: {} families taken in, {} refused{}",
                files.len(),
                report.families.len(),
                report.failed.len(),
                report
                    .failed
                    .first()
                    .map_or_else(String::new, |f| format!(" (the first: {})", crate::applog::work::why_only(f)))
            ),
        );
        report
    }

    /// The Typeface list of the selected text layer, pushed over the Properties panel by its Font
    /// card's Typeface row; none when no text layer is selected.
    pub fn typeface_page(&self) -> Option<TypefacePage> {
        self.edit(|e| {
            let (names, chosen) = e.typeface_list()?;
            Some(TypefacePage { names, chosen: chosen.and_then(|c| u32::try_from(c).ok()) })
        })
    }

    /// Typeface `index` of the list picked for the selected text layer (the page stays). One undo
    /// step; whether it changed.
    pub fn choose_typeface(&self, index: u32) -> bool {
        self.edit(|e| e.choose_typeface(index as usize))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::{EffectControl, EffectRowKind};
    use tooncraft_engine::text::fonts::{BUILT_IN, renamed_copy};

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tooncraft-core-fonts-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// A session whose selected layer is a text layer (typed "Hi" by the text tool).
    fn with_text() -> std::sync::Arc<Session> {
        let s = Session::new();
        s.edit(|e| {
            e.set_viewport(crate::editor::Viewport { width: 800.0, height: 600.0, density: 1.0, insets: [0.0; 4] });
            e.tap_tool(crate::editor::Tool::Text);
            let at = e.view().to_screen().apply(tooncraft_engine::geom::Vec2::new(200.0, 200.0));
            assert!(e.stroke_begin(at, 1.0));
            e.stroke_end();
            e.text_insert("Hi");
            e.end_text_edit();
        });
        s
    }

    fn font_of(s: &Session) -> String {
        s.edit(|e| {
            let i = e.selected_drawing_layer();
            e.current_drawing().unwrap().layers[i].text.as_ref().unwrap().font.clone()
        })
    }

    #[test]
    fn import_font_copies_the_files_into_the_fonts_folder_and_takes_them_in() {
        let dir = temp_dir("import");
        let s = with_text();
        s.set_font_folder(dir.to_string_lossy().into_owned());
        let regular = renamed_copy(BUILT_IN[0], "Tc Import", "Regular", "TcImport-Regular").unwrap();
        let bold = renamed_copy(BUILT_IN[3], "Tc Import", "Bold", "TcImport-Bold").unwrap();
        // before: the family isn't listed
        let page = s.typeface_page().unwrap();
        assert!(!page.names.contains(&"Tc Import".to_owned()));
        let report = s.import_fonts(vec![
            ImportFile { name: "TcImport-Regular.ttf".into(), bytes: regular.clone() },
            ImportFile { name: "folder/TcImport Bold".into(), bytes: bold.clone() },
            ImportFile { name: "notes.txt".into(), bytes: b"not a font".to_vec() },
        ]);
        assert_eq!(report.families, ["Tc Import"]);
        assert_eq!(report.failed, ["notes.txt: not a font this app can draw"]);
        // copied in, the second given a font's ending; nothing else written
        let mut kept: Vec<String> =
            std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        kept.sort();
        assert_eq!(kept, ["TcImport Bold.ttf", "TcImport-Regular.ttf"]);
        assert_eq!(std::fs::read(dir.join("TcImport-Regular.ttf")).unwrap(), regular);
        // listed now, in order, and picked: its regular face, its two styles
        let page = s.typeface_page().unwrap();
        let i = page.names.iter().position(|n| n == "Tc Import").unwrap();
        let mut sorted = page.names.clone();
        sorted.sort();
        assert_eq!(page.names, sorted, "by their characters' codes");
        assert!(s.choose_typeface(i as u32));
        assert_eq!(font_of(&s), "TcImport-Regular");
        let i = s.typeface_page().unwrap().names.iter().position(|n| n == "Tc Import").unwrap();
        assert_eq!(s.typeface_page().unwrap().chosen, Some(i as u32), "its own typeface left the list");
        let cards = s.edit(|e| e.text_cards());
        let EffectRowKind::Choice { options, .. } = &cards[0].rows[1].kind else { panic!() };
        assert_eq!(options, &["Regular", "Bold"]);
        assert!(s.edit(|e| e.choose_effect_option(false, 0, EffectControl::TextStyle, 1)));
        assert_eq!(font_of(&s), "TcImport-Bold");
        // the same file again: kept once; another file of the same name: a numbered copy
        let again = s.import_fonts(vec![ImportFile { name: "TcImport-Regular.ttf".into(), bytes: regular }]);
        assert_eq!((again.families.as_slice(), again.failed.len()), (["Tc Import".to_owned()].as_slice(), 0));
        let other = renamed_copy(BUILT_IN[1], "Tc Import Two", "Medium", "TcImportTwo-Medium").unwrap();
        let two = s.import_fonts(vec![ImportFile { name: "TcImport-Regular.ttf".into(), bytes: other }]);
        assert_eq!(two.families, ["Tc Import Two"]);
        assert!(dir.join("TcImport-Regular 2.ttf").exists());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 3);
        // kept for next time: a new session reading the folder lists the family
        let next = with_text();
        next.set_font_folder(dir.to_string_lossy().into_owned());
        assert!(next.typeface_page().unwrap().names.contains(&"Tc Import Two".to_owned()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn without_a_fonts_folder_nothing_is_imported() {
        let s = Session::new();
        let font = renamed_copy(BUILT_IN[0], "Tc Nowhere", "Regular", "TcNowhere-Regular").unwrap();
        let report = s.import_fonts(vec![ImportFile { name: "a.ttf".into(), bytes: font }]);
        assert!(report.families.is_empty());
        assert_eq!(report.failed, ["a.ttf: there is no Fonts folder"]);
        assert!(s.typeface_page().is_none(), "no text layer selected");
    }

    #[test]
    fn a_text_naming_a_font_found_later_is_drawn_in_it_at_once() {
        let dir = temp_dir("later");
        std::fs::create_dir_all(&dir).unwrap();
        // a text in a font we don't have: drawn by the stand-in (Inter Regular)
        let s = with_text();
        let i = s.edit(|e| e.selected_drawing_layer());
        let pixels = |s: &Session| s.edit(|e| e.current_drawing().unwrap().layers[i].pixels.clone());
        s.edit(|e| {
            let d = e.current_drawing_mut().unwrap();
            d.layers[i].text.as_mut().unwrap().font = "TcLater-Wide".into();
            d.layers[i].redraw();
        });
        let stand_in = pixels(&s);
        let revision = s.edit(|e| e.revision());
        // the font arrives in the Fonts folder: drawn bold now, the canvas told
        let bold = renamed_copy(BUILT_IN[3], "Tc Later", "Wide", "TcLater-Wide").unwrap();
        std::fs::write(dir.join("TcLater-Wide.ttf"), bold).unwrap();
        s.set_font_folder(dir.to_string_lossy().into_owned());
        let drawn = pixels(&s);
        assert_ne!(drawn, stand_in);
        assert!(drawn.painted_bounds().width() > stand_in.painted_bounds().width());
        assert_ne!(s.edit(|e| e.revision()), revision);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn imported_names_are_made_safe_and_given_a_font_s_ending() {
        let dir = temp_dir("names");
        std::fs::create_dir_all(&dir).unwrap();
        let ttf = BUILT_IN[0];
        let name = |n: &str, bytes: &[u8]| {
            place_for(&dir, n, bytes).unwrap().file_name().unwrap().to_string_lossy().into_owned()
        };
        assert_eq!(name("Fancy.TTF", ttf), "Fancy.ttf");
        assert_eq!(name("C:\\Users\\me\\Fancy.otf", ttf), "Fancy.otf");
        assert_eq!(name("a/b/Fancy", ttf), "Fancy.ttf");
        assert_eq!(name("..hidden.ttf", ttf), "hidden.ttf");
        assert_eq!(name("what?.ttf", ttf), "what_.ttf");
        assert_eq!(name("", ttf), "Font.ttf");
        assert_eq!(name("Many", b"ttcf...."), "Many.ttc");
        assert_eq!(name("Cff", b"OTTO...."), "Cff.otf");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn each_typeface_row_is_drawn_in_its_own_font() {
        // System Font and a family we don't have in the interface font; Inter in Inter
        let system = typeface_label("System Font".into(), 2.0).unwrap();
        assert_eq!(system.pixels.len(), (system.width * system.height * 4) as usize);
        assert!(system.pixels.as_chunks::<4>().0.iter().any(|p| p[3] > 0));
        // 20 units at 2 pixels a unit: about 48 pixels tall (Inter's line at 40 px)
        assert!((44..54).contains(&system.height), "{}", system.height);
        let missing = typeface_label("Avenir".into(), 1.0).unwrap();
        assert!(missing.width > 0 && missing.height > 0);
        // a family's row in its own face: the same name drawn bold has more ink
        let dir = temp_dir("rows");
        std::fs::create_dir_all(&dir).unwrap();
        let bold = renamed_copy(BUILT_IN[3], "Tc Rows", "Bold", "TcRows-Bold").unwrap();
        std::fs::write(dir.join("rows.ttf"), bold).unwrap();
        fonts::register_folder(&dir, 1);
        let ink = |t: &Thumbnail| t.pixels.as_chunks::<4>().0.iter().map(|p| u64::from(p[3])).sum::<u64>();
        let own = typeface_label("Tc Rows".into(), 1.0).unwrap();
        let (w, h, px) = draw_name(&fonts::built_in()[0], "Tc Rows", TYPEFACE_LABEL).unwrap();
        let plain = Thumbnail { width: w, height: h, pixels: px };
        assert!(ink(&own) > ink(&plain) * 11 / 10);
        let looks = typeface_looks();
        assert_eq!(
            (looks.button_top, looks.button_height, looks.list_top, looks.label_size),
            (50.0, 44.0, 100.0, 20.0)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_system_s_font_folders_are_the_platform_s() {
        let dirs = system_font_folders();
        assert!(!dirs.is_empty());
        if cfg!(target_os = "windows") {
            assert!(dirs[0].ends_with("Fonts"));
            let list = system_fallbacks();
            assert_eq!(list[0], Fallback::family("Segoe UI", &[]));
            assert!(list.contains(&Fallback::family("Yu Gothic UI", &["ja"])));
        }
    }

    #[test]
    fn android_s_fallback_families_are_read_from_its_font_configuration() {
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<familyset version="23">
    <!-- the first is the default; named families aren't fallbacks -->
    <family name="sans-serif">
        <font weight="400" style="normal">Sans-Regular.ttf</font>
    </family>
    <alias name="arial" to="sans-serif" />
    <family-list name="cursive">
        <family><font weight="400" style="normal">Hand.ttf</font></family>
    </family-list>
    <!-- <family lang="und-Xxxx"><font>Commented.ttf</font></family> -->
    <family lang="und-Arab" variant="elegant">
        <font weight="400" style="normal" postScriptName="ArabicSans">
            Arabic-Regular.ttf
        </font>
        <font weight="700" style="normal">Arabic-Bold.ttf</font>
        <font weight="400" style="normal" fallbackFor="serif">ArabicSerif-Regular.ttf</font>
    </family>
    <family lang="und-Geor,und-Geok">
        <font weight="400" style="normal">Georgian-VF.ttf
            <axis tag="wght" stylevalue="400"/>
        </font>
        <font weight="700" style="normal">Georgian-VF.ttf
            <axis tag="wght" stylevalue="700"/>
        </font>
    </family>
    <family lang="zh-Hans">
        <font weight="400" style="normal" index="2">CJK-Regular.ttc</font>
    </family>
    <family lang="ja">
        <font weight="400" style="normal" index='0'>CJK-Regular.ttc</font>
    </family>
    <family><font weight="400" style="normal">Emoji.ttf</font></family>
</familyset>
"#;
        let dir = Path::new("/system/fonts");
        let list = android_fallbacks(xml, dir);
        let files = |f: &Fallback| match &f.faces {
            FallbackFaces::Files(files) => files
                .iter()
                .map(|(p, i)| (p.file_name().unwrap().to_string_lossy().into_owned(), *i))
                .collect::<Vec<_>>(),
            FallbackFaces::Family(_) => panic!("by file"),
        };
        type Family = (Vec<(String, u32)>, Vec<String>);
        let got: Vec<Family> = list.iter().map(|f| (files(f), f.langs.clone())).collect();
        let s = |v: &[&str]| v.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            got,
            [
                (vec![("Arabic-Regular.ttf".into(), 0), ("Arabic-Bold.ttf".into(), 0)], s(&["und-Arab"])),
                (vec![("Georgian-VF.ttf".into(), 0)], s(&["und-Geor", "und-Geok"])),
                (vec![("CJK-Regular.ttc".into(), 2)], s(&["zh-Hans"])),
                (vec![("CJK-Regular.ttc".into(), 0)], s(&["ja"])),
                (vec![("Emoji.ttf".into(), 0)], vec![]),
            ]
        );
        let FallbackFaces::Files(f) = &list[0].faces else { panic!() };
        assert_eq!(f[0].0, dir.join("Arabic-Regular.ttf"));
        // nothing to read: none
        assert!(android_fallbacks("", dir).is_empty());
        assert!(android_fallbacks("<family lang=\"x\"><font>", dir).is_empty());
    }

    #[test]
    fn a_text_in_a_font_without_latin_letters_draws_them_in_the_interface_font() {
        // a font of our own holding Greek letters alone (as a Hebrew-only font holds no Latin)
        let dir = temp_dir("nolatin");
        std::fs::create_dir_all(&dir).unwrap();
        let greek: Vec<(u32, char)> = ('Α'..='Ω').filter(|c| *c != '\u{03A2}').map(|c| (u32::from(c), c)).collect();
        let bytes = fonts::remapped_copy(BUILT_IN[0], &greek, ("Tc No Latin", "Regular", "TcNoLatin-Regular")).unwrap();
        std::fs::write(dir.join("TcNoLatin-Regular.ttf"), bytes).unwrap();
        let s = with_text();
        s.set_font_folder(dir.to_string_lossy().into_owned());
        let i = s.edit(|e| e.selected_drawing_layer());
        let set_font = |name: &str| {
            s.edit(|e| {
                let d = e.current_drawing_mut().unwrap();
                d.layers[i].text.as_mut().unwrap().font = name.into();
                d.layers[i].redraw();
                (d.layers[i].pixels.clone(), d.layers[i].text.as_ref().unwrap().laid.clone())
            })
        };
        let (ours, laid) = set_font("TcNoLatin-Regular");
        let (inter, _) = set_font("Inter-Regular");
        // "Hi" in the interface font, pixel for pixel; no glyph the font's missing one
        assert!(!ours.is_clear());
        assert_eq!(ours, inter);
        assert!(laid.lines[0].glyphs.iter().all(|g| g.id != 0 && g.face == 1));
        assert_eq!(laid.faces[0].entry.family, "Tc No Latin");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn interface_text_falls_back_to_the_face_a_text_layer_takes() {
        // what Inter has (ASCII, accents, Cyrillic) and what takes no room: none
        for c in ['A', 'é', 'Ж', ' ', '\u{3000}', '\u{200D}', '\u{FE0F}', '\n'] {
            assert!(interface_fallback(c, 400).is_none(), "{c:?}");
        }
        // a face of ours holding three letters of a block nothing else here has (Ol Chiki)
        let dir = temp_dir("interface");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("TcOlChiki-Regular.ttf");
        let map: Vec<(u32, char)> = (0x1C5A..=0x1C5C).map(|c| (c, 'A')).collect();
        let bytes = fonts::remapped_copy(BUILT_IN[0], &map, ("Tc Ol Chiki", "Regular", "TcOlChiki-Regular")).unwrap();
        std::fs::write(&path, &bytes).unwrap();
        assert!(interface_fallback('\u{1C5A}', 400).is_none(), "not registered yet");
        fonts::register_file(&path);
        let face = interface_fallback('\u{1C5A}', 400).unwrap();
        assert_eq!((face.family(), face.index()), ("Tc Ol Chiki", 0));
        assert_eq!(interface_fallback('\u{1C5C}', 700), Some(face), "its only weight for any");
        assert!(face.key().starts_with("TcOlChiki-Regular ") && face.key().ends_with("#0"));
        assert_eq!(face.bytes(), Some(&bytes[..]));
        assert!(interface_fallback('\u{1C5D}', 400).is_none(), "a letter it lacks");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The fallback on this machine's own fonts (`cargo test -p tooncraft-core --lib --
    /// --ignored fallback_on_this_machine --nocapture`): a Hebrew-only system font and text in
    /// several scripts, the face each character came from and the missing-glyph boxes left.
    #[test]
    #[ignore = "reads the machine's own fonts"]
    fn fallback_on_this_machine() {
        let s = Session::new();
        let started = std::time::Instant::now();
        let n = s.use_system_fonts();
        println!("{n} system faces in {:?}; {} fallback families", started.elapsed(), fonts::fallback_list().len());
        let primary = ["MiriamCLM-Book", "Miriam CLM", "Inter-Regular"]
            .iter()
            .find_map(|name| fonts::find(name).or_else(|| fonts::family_faces(name).into_iter().next()))
            .unwrap();
        let latin = ('A'..='Z').chain('a'..='z').filter(|c| primary.covers(*c)).count();
        let total: u32 = primary.coverage().iter().map(|(a, b)| b - a + 1).sum();
        println!("{} ({}): {total} characters, {latin} of 52 Latin letters", primary.postscript, primary.family);
        let font = fonts::resolve(&primary.postscript).unwrap();
        let text = "Hello שלום 123 Привет Ελληνικά 日本語 中文 한국어 ไทย العربية हिन्दी ✓→ 😀";
        for langs in [vec![], vec!["ja-JP".to_owned()], vec!["zh-TW".to_owned()]] {
            fonts::set_languages(langs.clone());
            let started = std::time::Instant::now();
            let l = tooncraft_engine::text::layout::lay_out(
                text,
                &font,
                &tooncraft_engine::text::layout::Setting {
                    size: 40.0,
                    letter_spacing: 0.0,
                    line_spacing: 1.0,
                    wrap: None,
                    align: tooncraft_engine::text::TextAlign::Left,
                    stroke: 0.0,
                },
            );
            let took = started.elapsed();
            let glyphs: Vec<_> = l.lines.iter().flat_map(|l| l.glyphs.clone()).collect();
            let boxes: Vec<char> = glyphs
                .iter()
                .filter(|g| g.id == 0 && g.face != tooncraft_engine::text::layout::NO_FACE)
                .filter_map(|g| text.get(g.byte..).and_then(|t| t.chars().next()))
                .collect();
            println!("languages {langs:?}: laid out in {took:?}; {} glyphs, boxes {boxes:?}", glyphs.len());
            let mut runs: Vec<(String, String)> = Vec::new();
            for g in &glyphs {
                let c = text.get(g.byte..).and_then(|t| t.chars().next()).unwrap_or(' ');
                let face = l.faces.get(usize::from(g.face)).map_or("(none)".to_owned(), |f| f.entry.family.clone());
                match runs.last_mut() {
                    Some((f, chars)) if *f == face => chars.push(c),
                    _ => runs.push((face, c.to_string())),
                }
            }
            for (face, chars) in runs {
                println!("  {face}: {chars}");
            }
        }
        fonts::set_languages(Vec::new());
    }

    /// Right-to-left text and emoji on this machine's own fonts (`cargo test -p tooncraft-core
    /// --lib -- --ignored rtl_and_emoji_on_this_machine --nocapture`; `TC_SHOT` names a PNG file
    /// to draw them into): the Arabic letters' joined forms, each emoji's coloured pixels by size,
    /// the time taken.
    #[test]
    #[ignore = "reads the machine's own fonts"]
    fn rtl_and_emoji_on_this_machine() {
        use tooncraft_engine::colour::Rgba;
        use tooncraft_engine::raster::Raster;
        use tooncraft_engine::text::layout::{Setting, draw, lay_out};
        let s = Session::new();
        s.use_system_fonts();
        let font = fonts::resolve("System Font Regular").unwrap();
        let setting = |size: f32| Setting {
            size,
            letter_spacing: 0.0,
            line_spacing: 1.0,
            wrap: None,
            align: tooncraft_engine::text::TextAlign::Left,
            stroke: 0.0,
        };
        let lines = [
            "Hello \u{05E9}\u{05DC}\u{05D5}\u{05DD} (\u{05E2}\u{05D5}\u{05DC}\u{05DD}) 123!",
            "\u{0627}\u{0644}\u{0639}\u{0631}\u{0628}\u{064A}\u{0629} \u{0644}\u{0627} [\u{0628}\u{0628}\u{0628}] 2025",
            "\u{05E9}\u{05DC}\u{05D5}\u{05DD} world \u{0645}\u{0631}\u{062D}\u{0628}\u{0627} 42",
            "Emoji \u{1F600}\u{1F44D}\u{1F3FD} \u{2764}\u{FE0F} 1\u{FE0F}\u{20E3} \u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467} \u{1F1EF}\u{1F1F5} \u{2713}",
        ];
        let text = lines.join("\n");
        let started = std::time::Instant::now();
        let l = lay_out(&text, &font, &setting(48.0));
        println!("laid out in {:?} (first, faces read)", started.elapsed());
        let started = std::time::Instant::now();
        let l2 = lay_out(&text, &font, &setting(48.0));
        println!("again in {:?}", started.elapsed());
        assert_eq!(l, l2);
        for (k, line) in l.lines.iter().enumerate() {
            let faces: Vec<String> = line
                .glyphs
                .iter()
                .map(|g| l.faces.get(usize::from(g.face)).map_or("-".into(), |f| f.entry.family.clone()))
                .collect();
            let mut runs: Vec<(String, usize)> = Vec::new();
            for f in faces {
                match runs.last_mut() {
                    Some((g, n)) if *g == f => *n += 1,
                    _ => runs.push((f, 1)),
                }
            }
            println!("line {k} (rtl {}): {} glyphs, {runs:?}", line.rtl, line.glyphs.len());
        }
        // the Arabic line: glyphs that aren't what the characters map to (joined forms, ligatures)
        let arabic = &l.lines[1];
        let mut changed = 0;
        for g in &arabic.glyphs {
            let entry = l.faces[usize::from(g.face)].entry;
            let face = entry.face().unwrap();
            let c = text[g.byte..].chars().next().unwrap();
            if face.glyph_index(c).map(|x| x.0) != Some(g.id) {
                changed += 1;
            }
        }
        println!("Arabic line: {} glyphs, {changed} in joined or ligature forms", arabic.glyphs.len());
        // each emoji alone at several sizes: its coloured pixels
        for e in ["\u{1F600}", "\u{2764}\u{FE0F}", "\u{1F44D}\u{1F3FD}", "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}"]
        {
            let mut counts = Vec::new();
            for size in [16.0f32, 32.0, 64.0, 128.0, 256.0] {
                let laid = lay_out(e, &font, &setting(size));
                let b = laid.bounds();
                let mut r = Raster::new((b.x1 + size as i32).max(1) as u32, (b.y1 + 8).max(1) as u32);
                let started = std::time::Instant::now();
                draw(&mut r, &laid, Rgba::BLACK, Rgba::TRANSPARENT);
                let took = started.elapsed();
                let mut n = 0;
                for y in 0..r.height() {
                    for x in 0..r.width() {
                        let p = r.pixel(x, y);
                        if p[3] > 128 && p[0].max(p[1]).max(p[2]) - p[0].min(p[1]).min(p[2]) > 60 {
                            n += 1;
                        }
                    }
                }
                counts.push((size, laid.lines[0].glyphs.len(), n, took));
            }
            println!("{e:?}: (size, glyphs, coloured pixels, drawn in) {counts:?}");
        }
        if let Some(path) = std::env::var_os("TC_SHOT") {
            let b = l.bounds();
            let (w, h) = ((b.x1 + 20) as u32, (b.y1 + 20) as u32);
            let mut r = Raster::new(w, h);
            r.paste(0, 0, w, h, &[255u8; 4].repeat((w * h) as usize));
            let m = tooncraft_engine::geom::Affine::translate(tooncraft_engine::geom::Vec2::new(10.0, 10.0));
            tooncraft_engine::text::layout::draw_mapped(
                &mut r,
                &l,
                (Rgba::new(0.1, 0.1, 0.4, 1.0), Rgba::TRANSPARENT),
                m,
            );
            let px = r.read_rect(tooncraft_engine::geom::IRect::from_size(w, h));
            std::fs::write(path, tooncraft_engine::projfile::png::encode(w, h, &px).unwrap()).unwrap();
        }
    }
}
