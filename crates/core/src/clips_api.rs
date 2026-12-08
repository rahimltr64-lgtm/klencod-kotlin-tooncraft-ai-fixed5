//! What the interfaces ask of the Library sheet (the menu's Library, the wide top bar's, ⌥L): its
//! tabs, cells and pictures, the search, the view popover, select mode and its bar, a tap on a
//! clip, renaming in place, and the New Animation Clip sheet; and how it looks.

use crate::Session;
use crate::Thumbnail;
use crate::editor::{ClipAction, ClipLibraryView, LIBRARY_SORTS, LibraryDropTarget, LibraryTab};
use crate::library::{ProjectConfig, SortOrder, ViewMode};

/// The Library's tabs, in their order.
#[uniffi::export]
pub fn library_tabs() -> Vec<LibraryTab> {
    LibraryTab::ALL.to_vec()
}

#[uniffi::export]
pub fn library_tab_label(tab: LibraryTab) -> String {
    tab.label().to_owned()
}

/// The orders the Library's view popover offers, in its order.
#[uniffi::export]
pub fn library_sorts() -> Vec<SortOrder> {
    LIBRARY_SORTS.to_vec()
}

/// The name a new folder of the Library gets (its name field then edited).
#[uniffi::export]
pub fn new_folder_name() -> String {
    tooncraft_engine::folders::NEW_FOLDER_NAME.to_owned()
}

#[uniffi::export]
pub fn clip_action_label(action: ClipAction) -> String {
    action.label().to_owned()
}

/// The "+" menu's rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum ClipAddItem {
    CreateClip,
    ImportPhotos,
    ImportFiles,
}

/// The "+" menu, in its groups: Create Animation Clip | Import from Photos, Import from Files.
#[uniffi::export]
pub fn clip_add_menu() -> Vec<Vec<ClipAddItem>> {
    vec![vec![ClipAddItem::CreateClip], vec![ClipAddItem::ImportPhotos, ClipAddItem::ImportFiles]]
}

#[uniffi::export]
pub fn clip_add_label(item: ClipAddItem) -> String {
    match item {
        ClipAddItem::CreateClip => "Create Animation Clip",
        ClipAddItem::ImportPhotos => "Import from Photos",
        ClipAddItem::ImportFiles => "Import from Files",
    }
    .to_owned()
}

/// The Library sheet's own sizes (the rest are the projects screen's, with the header's top at the
/// sheet's top): the sheet's top from the screen's and its corners; the tabs' segments (centred,
/// their top from the sheet's, width, height); Select's frame from the screen's right edge; the
/// "+" menu (width, rows, padding, the gap each side of its separator, the icons' middle and the
/// labels' left from its left, the labels' size).
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct LibrarySizes {
    pub sheet_top: f32,
    pub sheet_radius: f32,
    pub segments_top: f32,
    pub segments_width: f32,
    pub segments_height: f32,
    pub select_right: f32,
    pub select_width: f32,
    pub menu_width: f32,
    pub menu_row: f32,
    pub menu_pad: f32,
    pub menu_gap: f32,
    pub menu_icon_x: f32,
    pub menu_label_x: f32,
    pub menu_text_size: f32,
}

pub const LIBRARY_SIZES: LibrarySizes = LibrarySizes {
    sheet_top: 54.0,
    sheet_radius: 10.0,
    segments_top: 57.0,
    segments_width: 343.0,
    segments_height: 32.0,
    select_right: 220.0,
    select_width: 65.0,
    menu_width: 281.0,
    menu_row: 50.0,
    menu_pad: 8.0,
    menu_gap: 4.0,
    menu_icon_x: 33.5,
    menu_label_x: 65.5,
    menu_text_size: 17.0,
};

#[uniffi::export]
pub fn library_sizes() -> LibrarySizes {
    LIBRARY_SIZES
}

/// How far a sheet's tabs keep from the end of its title, and from the sheet's right side.
pub const TABS_TITLE_GAP: f32 = 14.0;
pub const TABS_SIDE: f32 = 30.0;
/// The narrowest the tabs get when the room beside the title runs out.
pub const TABS_LEAST: f32 = 150.0;

/// Where the tabs of a sheet with a title at its left (the Library's, the textures sheet's) lie.
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct SheetTabs {
    pub x: f32,
    pub width: f32,
}

/// The tabs (343 wide when there is room) of a sheet `width` across whose title ends at `title_right`
/// (from the sheet's left): centred while that leaves them 14 clear of the title; else 14 after the
/// title, as wide as the room up to 30 from the right side allows; at the least 150 wide, then kept on
/// the sheet even if they come nearer the title.
#[uniffi::export]
pub fn sheet_tabs(width: f32, title_right: f32) -> SheetTabs {
    let fin = |v: f32| if v.is_finite() { v.max(0.0) } else { 0.0 };
    let (width, title_right) = (fin(width), fin(title_right));
    let full = LIBRARY_SIZES.segments_width;
    let centred = (width - full) / 2.0;
    let clear = title_right + TABS_TITLE_GAP;
    if centred >= clear {
        return SheetTabs { x: centred, width: full };
    }
    let w = (width - TABS_SIDE - clear).min(full).max(TABS_LEAST.min(full));
    let x = clear.min(width - w).max(0.0);
    SheetTabs { x, width: w }
}

#[uniffi::export]
impl Session {
    /// The Library opens: on the tab it was left on, out of select mode, no search.
    pub fn open_clip_library(&self) {
        self.edit(|e| e.open_clip_library());
    }

    /// The Library as it shows now.
    pub fn clip_library(&self) -> ClipLibraryView {
        self.edit(|e| e.clip_library())
    }

    /// The Library's tab, kept between runs.
    pub fn set_library_tab(&self, tab: LibraryTab) {
        self.with(|st| {
            st.editor.set_library_tab(tab);
            crate::settings_api::keep_settings(st);
        });
    }

    pub fn set_library_search(&self, text: String) {
        self.edit(|e| e.set_library_search(&text));
    }

    /// The Library's order, kept between runs.
    pub fn set_library_sort(&self, sort: SortOrder) {
        self.with(|st| {
            st.editor.set_library_sort(sort);
            crate::settings_api::keep_settings(st);
        });
    }

    pub fn set_library_view(&self, view: ViewMode) {
        self.edit(|e| e.set_library_view(view));
    }

    /// Select (on) or Done (off).
    pub fn set_library_selecting(&self, on: bool) {
        self.edit(|e| e.set_library_selecting(on));
    }

    /// A tap on cell `id`: checked or unchecked in select mode (false); else a folder opens
    /// (false), or a clip goes into the open clip as a symbol and the Library is to close (true).
    pub fn library_tap(&self, id: u64) -> bool {
        self.edit(|e| e.library_tap(id))
    }

    /// The open folder's name with its back chevron tapped: out one level. Whether a folder was
    /// open.
    pub fn library_back(&self) -> bool {
        self.edit(|e| e.library_back())
    }

    /// The header's add folder button: a new folder "Unnamed" in the open folder, whose name is
    /// then edited in place. Its id.
    pub fn add_library_folder(&self) -> Option<u64> {
        self.edit(|e| e.add_library_folder())
    }

    /// The Library's notice was dismissed.
    pub fn dismiss_library_notice(&self) {
        self.edit(|e| e.dismiss_library_notice());
    }

    /// A drag of cell `id` begins (with every cell checked, if it is).
    pub fn library_drag_start(&self, id: u64) {
        self.edit(|e| e.library_drag_start(id));
    }

    /// The dragged cells are over `target` at `now` (seconds; tell it every frame while they
    /// rest, for the hover's timer).
    pub fn library_drag_over(&self, target: LibraryDropTarget, now: f64) {
        self.edit(|e| e.library_drag_over(target, now));
    }

    /// The dragged cells let go over `target`. A new folder made to hold them, whose name is
    /// then edited in place.
    pub fn library_drop(&self, target: LibraryDropTarget) -> Option<u64> {
        self.edit(|e| e.library_drop(target))
    }

    /// The drag called off.
    pub fn library_drag_cancel(&self) {
        self.edit(|e| e.library_drag_cancel());
    }

    /// A long press on clip `id`'s cell: select mode with it checked.
    pub fn library_long_press(&self, id: u64) {
        self.edit(|e| e.library_long_press(id));
    }

    /// The one clip checked (whose name Rename edits), if exactly one is.
    pub fn library_checked_one(&self) -> Option<u64> {
        self.edit(|e| e.library_checked_one())
    }

    /// One of select mode's bar buttons; true when the Library is to close.
    pub fn library_action(&self, action: ClipAction) -> bool {
        self.edit(|e| e.library_action(action))
    }

    /// Clip `id`'s name edited in place (no undo step; an empty name keeps the old one), or
    /// folder `id`'s (an undo step; kept as typed).
    pub fn rename_clip(&self, id: u64, name: String) -> bool {
        self.edit(|e| e.rename_clip(id, &name))
    }

    /// Clip `id`'s picture cut to fill `width` × `height` pixels (premultiplied RGBA).
    pub fn clip_thumbnail(&self, id: u64, width: u32, height: u32) -> Option<Thumbnail> {
        self.edit(|e| e.clip_thumbnail(id, width, height))
    }

    /// What the New Animation Clip sheet starts with.
    pub fn animation_clip_config(&self) -> ProjectConfig {
        self.edit(|e| e.animation_clip_config())
    }

    /// The New Animation Clip sheet's Create: the new clip opens to edit (the Library closes).
    pub fn create_animation_clip(&self, config: ProjectConfig) -> bool {
        self.edit(|e| e.create_animation_clip(&config))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_library_reads_and_offers_what_the_sheet_shows() {
        let names: Vec<String> = library_tabs().into_iter().map(library_tab_label).collect();
        assert_eq!(names, ["Animation Clips", "Videos", "Audio Clips"]);
        assert_eq!(library_sorts(), [SortOrder::Name, SortOrder::LastModified, SortOrder::Kind]);
        let menu: Vec<Vec<String>> =
            clip_add_menu().into_iter().map(|g| g.into_iter().map(clip_add_label).collect()).collect();
        assert_eq!(menu, [vec!["Create Animation Clip"], vec!["Import from Photos", "Import from Files"]]);
        let bar: Vec<String> = ClipAction::ALL.into_iter().map(clip_action_label).collect();
        assert_eq!(bar, ["Insert", "Edit", "Rename", "Export", "Duplicate", "Delete"]);
        // the segments sit centred on a 744 wide sheet as measured: 200.5 to 543.5
        let s = library_sizes();
        assert_eq!((744.0 - s.segments_width) / 2.0, 200.5);
    }

    #[test]
    fn a_sheets_tabs_keep_clear_of_its_title_on_a_narrow_screen() {
        // "Library" bold 34 at 30 ends near 142; the textures sheet's "Textures" near 165
        let library = 142.0;
        // the measured sheet: centred, 343 wide
        assert_eq!(sheet_tabs(744.0, library), SheetTabs { x: 200.5, width: 343.0 });
        assert_eq!(sheet_tabs(744.0, 165.0), SheetTabs { x: 200.5, width: 343.0 });
        // the tester's phone upright (411 dp at the interface's 72 %: 571 across): centred they would
        // start at 114, under the title ("Librai"); now 14 after it, still 343 wide (156 to 499, 72
        // from the right side)
        let phone = 411.0 / 0.72;
        let t = sheet_tabs(phone, library);
        assert_eq!(t, SheetTabs { x: 156.0, width: 343.0 });
        assert!(t.x >= library + 14.0 && t.x + t.width <= phone - 30.0);
        // the same phone at 100 %: 411 across: narrower, 14 after the title and 30 from the side
        let t = sheet_tabs(411.0, library);
        assert_eq!(t, SheetTabs { x: 156.0, width: 225.0 });
        // narrower still: no narrower than 150, kept on the sheet
        let t = sheet_tabs(300.0, library);
        assert_eq!(t, SheetTabs { x: 150.0, width: 150.0 });
        assert_eq!(sheet_tabs(100.0, library), SheetTabs { x: 0.0, width: 150.0 });
        // a long folder name ending far right, and numbers that aren't any
        assert_eq!(sheet_tabs(744.0, 400.0), SheetTabs { x: 414.0, width: 300.0 });
        assert_eq!(sheet_tabs(f32::NAN, f32::INFINITY), SheetTabs { x: 0.0, width: 150.0 });
    }
}
