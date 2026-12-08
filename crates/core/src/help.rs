//! The Help card's pages, in our own short words: one for each of its rows (Handbook, Support,
//! Report an Issue, Leave a Review, Privacy Policy, Terms of Service, Licenses, Imprint), each a
//! title, a few plain paragraphs and, where there is more online, a button that opens it. Leave a
//! Review asks first whether something isn't working (a report puts it right sooner). The pages
//! show as a sheet over the screen with Close at its top (both apps lay it out from here).

use crate::projects::HELP_ROWS;

/// The project's page and where its issues are reported.
pub const PROJECT_URL: &str = "https://github.com/bearcraft-studios/tooncraft";
pub const ISSUES_URL: &str = "https://github.com/bearcraft-studios/tooncraft/issues/new";

/// A button on a page that opens a web address.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct HelpLink {
    pub label: String,
    pub url: String,
}

/// A Help page: its title, its paragraphs (a paragraph starting "- " is a list item) and its link.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct HelpPage {
    pub title: String,
    pub paragraphs: Vec<String>,
    pub link: Option<HelpLink>,
}

/// The sheet the pages show in: at most this wide and tall, kept this far off the screen's edges;
/// its corners; the title bar's height (the title in its middle, Close at its right, a line under
/// it); the text's inset, its size and line height, the space between paragraphs; a list item's
/// indent; the link button's height and corners, and the space above it.
pub const PAGE_WIDTH: f32 = 560.0;
pub const PAGE_HEIGHT: f32 = 640.0;
pub const PAGE_MARGIN: f32 = 20.0;
pub const PAGE_RADIUS: f32 = 14.0;
pub const PAGE_BAR: f32 = 56.0;
pub const PAGE_TITLE_SIZE: f32 = 17.0;
pub const PAGE_CLOSE_WIDTH: f32 = 80.0;
pub const PAGE_INSET: f32 = 24.0;
pub const PAGE_TEXT_SIZE: f32 = 16.0;
pub const PAGE_LINE: f32 = 22.0;
pub const PAGE_GAP: f32 = 12.0;
pub const PAGE_INDENT: f32 = 16.0;
pub const PAGE_LINK_HEIGHT: f32 = 44.0;
pub const PAGE_LINK_RADIUS: f32 = 10.0;
pub const PAGE_LINK_GAP: f32 = 20.0;
/// The Close button's words.
pub const CLOSE: &str = "Close";

/// The sheet's sizes and Close's words, for the interfaces (see the constants above).
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct HelpPageLooks {
    pub radius: f32,
    pub bar: f32,
    pub title_size: f32,
    pub close_width: f32,
    pub inset: f32,
    pub text_size: f32,
    pub line: f32,
    pub gap: f32,
    pub indent: f32,
    pub link_height: f32,
    pub link_radius: f32,
    pub link_gap: f32,
    pub close: String,
}

#[uniffi::export]
pub fn help_page_looks() -> HelpPageLooks {
    HelpPageLooks {
        radius: PAGE_RADIUS,
        bar: PAGE_BAR,
        title_size: PAGE_TITLE_SIZE,
        close_width: PAGE_CLOSE_WIDTH,
        inset: PAGE_INSET,
        text_size: PAGE_TEXT_SIZE,
        line: PAGE_LINE,
        gap: PAGE_GAP,
        indent: PAGE_INDENT,
        link_height: PAGE_LINK_HEIGHT,
        link_radius: PAGE_LINK_RADIUS,
        link_gap: PAGE_LINK_GAP,
        close: CLOSE.to_owned(),
    }
}

/// Where the page's sheet goes on a screen `width` × `height`: in the middle, at most
/// [`PAGE_WIDTH`] × [`PAGE_HEIGHT`], [`PAGE_MARGIN`] off every edge.
#[uniffi::export]
pub fn help_page_frame(width: f32, height: f32) -> crate::alert::Bounds {
    let fit = |side: f32, most: f32| if side.is_finite() { (side - 2.0 * PAGE_MARGIN).clamp(0.0, most) } else { most };
    let (w, h) = (fit(width, PAGE_WIDTH), fit(height, PAGE_HEIGHT));
    let mid = |side: f32, size: f32| if side.is_finite() { (side - size) / 2.0 } else { 0.0 };
    crate::alert::Bounds { x: mid(width, w), y: mid(height, h), width: w, height: h }
}

fn link(label: &str, url: &str) -> Option<HelpLink> {
    Some(HelpLink { label: label.to_owned(), url: url.to_owned() })
}

fn page(title: &str, paragraphs: &[&str], link: Option<HelpLink>) -> HelpPage {
    HelpPage { title: title.to_owned(), paragraphs: paragraphs.iter().map(|p| (*p).to_owned()).collect(), link }
}

/// The page of the Help card's row `row` (its place in the card); none for Share Log and past the
/// last.
#[uniffi::export]
pub fn help_page(row: u32) -> Option<HelpPage> {
    let label = *HELP_ROWS.get(row as usize)?;
    Some(match label {
        "Handbook" => page(
            label,
            &[
                "ToonCraft is for drawing frame-by-frame animation and moving it with keyframes. In short:",
                "- Draw on the canvas with the pen or a finger. The tools are in the bar at the side: brush, \
                 eraser, smudge, fill, selection, transform, text and paths. A second tap on a tool shows \
                 its options.",
                "- The timeline at the bottom holds the rows. Each drawing on a row stays on screen for as \
                 many frames as it is long: drag its ends to change that, and press Play to watch.",
                "- Turn on onion skin to see the drawings before and after the current one faintly while you \
                 draw.",
                "- Keyframe mode (the diamond button) shows each layer's properties, such as Position or \
                 Opacity, as rows of keys. Change a property on a frame to key it; the frames in between \
                 follow their curve.",
                "- The Layers and Properties panels hold a drawing's layers, their effects and settings.",
                "- Export, in the editor's menu, makes a movie, a GIF, pictures or the project file.",
                "- Everything too small or too big on your screen? Settings › Appearance › Interface Size \
                 makes the bars and panels larger or smaller (the canvas stays as it is); on a keyboard, \
                 Ctrl (Cmd on a Mac), Shift and + or - do the same.",
                "Two fingers tapped undo, three redo; pinch to zoom and turn the canvas.",
            ],
            link("More on the Project's Page", PROJECT_URL),
        ),
        "Support" => page(
            label,
            &[
                "Stuck on something, or have an idea for the app?",
                "Ask on the project's page. The people who make ToonCraft read what is written there, and \
                 so do others who use it.",
            ],
            link("Open the Project's Page", PROJECT_URL),
        ),
        "Report an Issue" => page(
            label,
            &[
                "If something doesn't work as it should, please say so: a report is how it gets put right.",
                "Write what you did, what you expected and what happened instead. A picture of the screen \
                 helps, and so does the device you use.",
                "After a crash, Help › Share Log saves the app's log, which shows what led up to it. Add it \
                 to your report.",
            ],
            link("Report an Issue Online", ISSUES_URL),
        ),
        "Leave a Review" => page(
            label,
            &[
                "Thank you for using ToonCraft.",
                "It is free and made in the open. If you like it, tell others about it, or give the project \
                 a star on its page.",
            ],
            link("Open the Project's Page", PROJECT_URL),
        ),
        "Privacy Policy" => page(
            label,
            &[
                "Your work stays with you.",
                "ToonCraft has no account and sends nothing anywhere. Your projects, brushes, palettes and \
                 settings are kept on this device only.",
                "Files go in and out only where you pick them: when you import, export, share or save.",
                "The app's log is kept on the device too. It leaves only if you share it yourself with Help \
                 › Share Log, and the names of your folders and files are left out of it.",
            ],
            None,
        ),
        "Terms of Service" => page(
            label,
            &[
                "ToonCraft is free, open-source software. You may use it for anything, your paid work \
                 included, and what you make with it is yours.",
                "Its code is licensed under the MIT License or the Apache License 2.0, at your choice (see \
                 Licenses).",
                "It comes without any warranty. Keep copies of the work that matters to you: the app can \
                 remind you to back it up (Settings › Backup).",
            ],
            None,
        ),
        "Licenses" => HelpPage {
            title: label.to_owned(),
            paragraphs: licence_paragraphs(),
            link: link("Read the Licences Online", PROJECT_URL),
        },
        "Imprint" => page(
            label,
            &[
                "ToonCraft is made by the ArtCraft Team and the ToonCraft contributors, as an open-source \
                 project.",
                "Questions, reports and ideas are welcome on the project's page.",
            ],
            link("Open the Project's Page", PROJECT_URL),
        ),
        _ => return None,
    })
}

/// The Licenses page's paragraphs: the project's notice as it ships, its blocks as paragraphs (a
/// line going on the one before joined to it; a short line that doesn't end a sentence, a heading,
/// standing alone).
fn licence_paragraphs() -> Vec<String> {
    let notice = include_str!("../../../NOTICE");
    let mut out: Vec<String> = Vec::new();
    let mut open = false;
    for line in notice.lines() {
        let line = line.trim();
        if line.is_empty() {
            open = false;
            continue;
        }
        let item = line.starts_with("- ");
        let heading = !item && line.chars().count() <= 32 && !line.ends_with(['.', ',', ';', ':', ')']);
        match out.last_mut() {
            Some(last) if open && !item && !heading => {
                last.push(' ');
                last.push_str(line);
            }
            _ => out.push(line.to_owned()),
        }
        open = !heading;
    }
    out
}

/// The question Leave a Review asks first.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct ReviewQuestion {
    pub title: String,
    pub message: String,
    /// Report an Issue (its page), Leave a Review (its page), Cancel.
    pub report: String,
    pub review: String,
    pub cancel: String,
}

#[uniffi::export]
pub fn review_question() -> ReviewQuestion {
    ReviewQuestion {
        title: "Something Not Working?".to_owned(),
        message: "If something isn't working as it should, a report gets it put right sooner.".to_owned(),
        report: "Report an Issue".to_owned(),
        review: "Leave a Review".to_owned(),
        cancel: "Cancel".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::SHARE_LOG;

    #[test]
    fn every_row_but_share_log_has_its_page_titled_as_its_row() {
        for (i, label) in HELP_ROWS.iter().enumerate() {
            let p = help_page(i as u32);
            if *label == SHARE_LOG {
                assert!(p.is_none());
                continue;
            }
            let p = p.unwrap();
            assert_eq!(p.title, *label);
            assert!(!p.paragraphs.is_empty() && p.paragraphs.iter().all(|t| !t.trim().is_empty()), "{label}");
            // plain words: no line breaks or doubled spaces inside a paragraph
            assert!(p.paragraphs.iter().all(|t| !t.contains('\n') && !t.contains("  ")), "{label}");
            if let Some(l) = &p.link {
                assert!(l.url.starts_with("https://github.com/bearcraft-studios/tooncraft"), "{label}");
            }
        }
        assert!(help_page(HELP_ROWS.len() as u32).is_none());
        // the report page's link opens a new issue; the privacy page has none
        assert_eq!(help_page(2).and_then(|p| p.link).map(|l| l.url), Some(ISSUES_URL.to_owned()));
        assert_eq!(help_page(4).map(|p| p.link), Some(None));
    }

    #[test]
    fn the_licenses_page_is_the_notice_in_paragraphs() {
        let p = licence_paragraphs();
        assert_eq!(p.first().map(String::as_str), Some("ToonCraft"));
        assert!(p.iter().any(|t| t.starts_with("Copyright (c) 2026 ArtCraft Team")));
        assert!(p.iter().any(|t| t.starts_with("- UniFFI") && t.contains("MPL-2.0")));
        assert!(p.iter().all(|t| !t.contains('\n')));
    }

    #[test]
    fn the_sheet_sits_in_the_middle_within_its_margins() {
        let f = help_page_frame(1133.0, 744.0);
        assert_eq!(f, crate::alert::Bounds { x: 286.5, y: 52.0, width: 560.0, height: 640.0 });
        // a short screen: as tall as the room
        let f = help_page_frame(800.0, 360.0);
        assert_eq!((f.y, f.height, f.width), (20.0, 320.0, 560.0));
        assert!(help_page_frame(f32::NAN, 10.0).height.is_finite());
    }
}
