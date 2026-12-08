//! What the log says of the work the person asks for: saves, opens, imports, exports and the
//! clipboard, with how long each took and why one failed; never a file's name or folder (only
//! its kind, its ending), as those are the person's own (see [`hidden`]).

use std::time::Duration;

use super::notes::{Limit, note_with};

/// Imports, exports and opens: the first fifty, then one a minute (five saved up).
pub(crate) const WORK: Limit = Limit { first: 50, every: Duration::from_secs(60), saved: 5 };
/// Saves (one each half minute while the project changes): the first twenty, then one each five
/// minutes (two saved up). A failed save is always told (see `SaveWatch`).
pub(crate) const SAVES: Limit = Limit { first: 20, every: Duration::from_secs(300), saved: 2 };

/// A line of `kind`'s work (`import`, `export`, `open`, `save`, `clipboard`): a warning if it
/// failed.
pub(crate) fn told(kind: &str, failed: bool, text: &str) {
    let limit = if kind == "save" { SAVES } else { WORK };
    note_with(if failed { log::Level::Warn } else { log::Level::Info }, kind, limit, text);
}

/// The kind of the file named `name` as the log says it: its ending (`.png`), or `a file with no
/// ending`.
pub(crate) fn kind_of(name: &str) -> String {
    let file = name.rsplit(['/', '\\']).next().unwrap_or(name);
    match file.rsplit_once('.') {
        Some((stem, ending))
            if !stem.is_empty()
                && (1..=10).contains(&ending.len())
                && ending.bytes().all(|b| b.is_ascii_alphanumeric()) =>
        {
            format!(".{}", ending.to_ascii_lowercase())
        }
        _ => "a file with no ending".to_owned(),
    }
}

/// `text` with the file at `path` (its whole path, and its name alone) said as its kind only: a
/// file's name and its folders are the person's own.
pub(crate) fn hidden(text: &str, path: &str) -> String {
    let path = path.trim();
    if path.is_empty() {
        return text.to_owned();
    }
    let kind = kind_of(path);
    let mut out = text.replace(path, &format!("<a {kind} file>"));
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    // (a name too short could be a word of the text's own)
    if name.chars().count() >= 4 && name != path {
        out = out.replace(name, &format!("<a {kind} file>"));
    }
    out
}

/// Why a file wasn't taken, from a line saying `name: why` (the name left out).
pub(crate) fn why_only(said: &str) -> &str {
    said.split_once(": ").map_or(said, |(_, why)| why)
}

/// How large the file at `path` is, KB (none if it can't be looked at).
pub(crate) fn size_kb(path: &str) -> u64 {
    std::fs::metadata(path).map_or(0, |m| m.len() / 1024)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::applog::notes::capture::captured;

    #[test]
    fn a_file_is_told_by_its_kind_never_its_name_or_folder() {
        assert_eq!(kind_of("C:\\Users\\Sam\\My Secret Film.tsproj"), ".tsproj");
        assert_eq!(kind_of("/storage/emulated/0/Pictures/IMG_0042.JPG"), ".jpg");
        assert_eq!(kind_of("Notes"), "a file with no ending");
        assert_eq!(kind_of(".hidden"), "a file with no ending");
        assert_eq!(kind_of("film.weird ending"), "a file with no ending");
        let path = "D:\\Art\\Sam's comic\\chapter 2.tsproj";
        let said = format!("{path}: The system cannot find the file specified. (os error 2)");
        let hid = hidden(&said, path);
        assert_eq!(hid, "<a .tsproj file>: The system cannot find the file specified. (os error 2)");
        assert!(!hid.contains("Sam") && !hid.contains("chapter"), "{hid}");
        assert_eq!(hidden("chapter 2.tsproj couldn't be read", path), "<a .tsproj file> couldn't be read");
        assert_eq!(hidden("as it was", ""), "as it was");
        assert_eq!(why_only("IMG_0042.JPG: it is too large"), "it is too large");
        assert_eq!(why_only("no name"), "no name");
    }

    #[test]
    fn work_is_told_bounded_by_its_kind() {
        let ((), lines) = captured(|| {
            for i in 0..200 {
                told("export", i == 3, &format!("export {i}"));
            }
            told("save", false, "saved");
        });
        assert_eq!(lines.len(), 51, "{}", lines.len());
        assert_eq!(lines[3], "export: export 3");
        assert_eq!(lines[50], "save: saved");
    }
}
