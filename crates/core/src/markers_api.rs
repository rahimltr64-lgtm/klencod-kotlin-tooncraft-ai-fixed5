//! Frame markers and Select From Markers, for the interfaces.

use crate::Session;
use crate::chrome::markers::{MarkerView, RulerTap};
use crate::editor::markers::{self as m, CursorAction, CursorMenu, MarkerEdit, MarkerInfo};

/// The markers' measures (points; see `editor::markers`), for an interface that can't read the
/// constants.
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct MarkerSizes {
    pub ruler: f32,
    pub ruler_with_markers: f32,
    pub strip: f32,
    pub pin: f32,
    pub cursor_menu_width: f32,
    pub cursor_menu_height: f32,
    pub cursor_menu_side: f32,
    pub info_width: f32,
    pub info_height: f32,
    pub picker_row: f32,
    pub picker_cell_width: f32,
    pub picker_cell_height: f32,
}

#[uniffi::export]
pub fn marker_sizes() -> MarkerSizes {
    MarkerSizes {
        ruler: m::RULER,
        ruler_with_markers: m::RULER_WITH_MARKERS,
        strip: m::STRIP,
        pin: m::PIN,
        cursor_menu_width: m::CURSOR_MENU_WIDTH,
        cursor_menu_height: m::CURSOR_MENU_HEIGHT,
        cursor_menu_side: m::CURSOR_MENU_SIDE,
        info_width: m::INFO_WIDTH,
        info_height: m::INFO_HEIGHT,
        picker_row: m::PICKER_ROW,
        picker_cell_width: m::PICKER_CELL_WIDTH,
        picker_cell_height: m::PICKER_CELL_HEIGHT,
    }
}

#[uniffi::export]
impl Session {
    /// The ruler's strip of the scene's markers for cells `width` wide, frames `frame_width` wide,
    /// scrolled by `scroll`; `text_widths`: the timeline's markers' comments' widths, in its order
    /// (see [`crate::chrome::markers::marker_strip`]).
    pub fn marker_strip(&self, frame_width: f32, scroll: f32, width: f32, text_widths: Vec<f32>) -> Vec<MarkerView> {
        self.edit(|e| e.marker_strip(frame_width, scroll, width, text_widths))
    }

    /// A tap at `x`, `y` on the ruler (from the cells' left and the ruler's top), the strip laid as
    /// [`Session::marker_strip`] lays it: the play cursor (its menu opens), a marker (its info
    /// opens), or a frame, which the playhead goes to. The cursor and the markers take taps round
    /// them as far as [`Session::touch_growth`] says.
    pub fn ruler_tap(
        &self,
        x: f32,
        y: f32,
        frame_width: f32,
        scroll: f32,
        width: f32,
        text_widths: Vec<f32>,
    ) -> RulerTap {
        self.edit(|e| {
            let markers = !e.markers().is_empty();
            let views = e.marker_strip(frame_width, scroll, width, text_widths);
            let growth = e.touch_growth();
            let tap = crate::chrome::markers::ruler_tap(x, y, e.frame(), frame_width, scroll, markers, views, growth);
            if let RulerTap::Frame { frame } = tap {
                e.go_to_frame(frame);
            }
            tap
        })
    }

    /// The ruler dragged: at each step playback stops and the playhead goes to the frame under `x`
    /// (from the cells' left; frames `frame_width` wide, scrolled by `scroll`; see
    /// [`crate::editor::Editor::ruler_scrub`]), heard as scrubbing is (one frame's sound while
    /// Settings' Play Audio While Scrubbing is on). The timeline doesn't scroll.
    pub fn ruler_scrub(&self, x: f32, frame_width: f32, scroll: f32) {
        self.edit(|e| e.ruler_scrub(crate::chrome::frame_at(x, frame_width, scroll), frame_width));
    }

    /// Opens marker `index`'s colour well: the colour picker edits its colour until it closes.
    pub fn edit_marker_colour(&self, index: u32) -> bool {
        self.edit(|e| e.edit_marker_colour(index))
    }

    /// The play cursor's menu at the current frame.
    pub fn cursor_menu(&self) -> CursorMenu {
        self.edit(|e| e.cursor_menu())
    }

    /// One of the play cursor menu's buttons; the index of a marker it made (its info opens).
    pub fn cursor_action(&self, action: CursorAction) -> Option<u32> {
        self.edit(|e| e.cursor_action(action))
    }

    /// A change from marker `index`'s info (one undo step); whether it was taken.
    pub fn edit_marker(&self, index: u32, edit: MarkerEdit) -> bool {
        self.edit(|e| e.edit_marker(index, edit))
    }

    /// The selected symbol layer's clip's markers, for Select From Markers' picker.
    pub fn marker_picker(&self) -> Vec<MarkerInfo> {
        self.edit(|e| e.marker_picker())
    }

    /// The picker's markers whose comment holds `search` (its search field; all when empty).
    pub fn marker_picker_matching(&self, search: String) -> Vec<MarkerInfo> {
        self.edit(|e| e.marker_picker_matching(&search))
    }

    /// Changes whenever the picker's cell pictures would (the selected symbol layer's clip
    /// changing, not the frame shown or playback): the interfaces ask for them again only then.
    /// The pictures themselves (each draws the clip, a face's dozens of mouths take seconds) are
    /// never drawn on the interface's thread: a cell asks for its own with
    /// [`Session::want_picture`] ([`crate::pictures::PictureKey::Marker`], at this version) and
    /// takes it from [`Session::take_marker_pictures`].
    pub fn marker_picker_version(&self) -> u64 {
        self.edit(|e| e.marker_picker_version())
    }

    /// The picker's pick of marker `index`: the symbol's Time keyed to play it from the current
    /// frame (one undo step).
    pub fn pick_marker(&self, index: u32) -> bool {
        self.edit(|e| e.pick_marker(index))
    }
}

#[cfg(test)]
mod tests {
    use crate::{Session, SoundSamples};

    #[test]
    fn the_ruler_dragged_takes_the_playhead_to_the_frame_under_it_and_scrubs_its_sound() {
        let s = Session::new();
        // four seconds of a sound whose samples say their own time (seconds / 4)
        let samples: Vec<u8> = (0..4 * 44_100)
            .flat_map(|n| tooncraft_engine::audio::to_i16(n as f32 / (4.0 * 44_100.0)).to_le_bytes())
            .collect();
        assert!(s.import_sound(
            "Clock.wav".into(),
            Vec::new(),
            Some(SoundSamples { rate: 44_100, channels: 1, samples })
        ));
        let out = s.sound_out();
        let _ = out.render(44_100);
        let fw = crate::chrome::FRAME_WIDTH;
        let x_of = |frame: u32, scroll: f32| crate::chrome::frame_x(frame, fw, scroll) + fw / 2.0;
        for (frame, scroll) in [(3, 0.0), (10, 0.0), (49, 400.0), (7, 400.0)] {
            s.ruler_scrub(x_of(frame, scroll), fw, scroll);
            assert_eq!(s.with(|st| st.editor.frame()), frame);
            // one frame's sound from that frame's time, then nothing
            let heard = out.render_f32(3000);
            let first = heard.first().copied().unwrap_or(0.0) * 4.0;
            let at = (frame - 1) as f32 / 24.0;
            assert!((first - at).abs() < 0.001, "frame {frame}: heard {first} s, not {at}");
            assert!(heard[2 * 1838..].iter().all(|v| *v == 0.0), "frame {frame}: past one frame");
        }
        // off its left end: frame 1
        s.ruler_scrub(-50.0, fw, 0.0);
        assert_eq!(s.with(|st| st.editor.frame()), 1);
        // dragged while playing: playback stops, the playhead where the pointer is
        s.with(|st| st.editor.play_pause(0.0));
        s.ruler_scrub(x_of(12, 0.0), fw, 0.0);
        assert_eq!(s.with(|st| (st.editor.playing(), st.editor.frame())), (false, 12));
    }

    #[test]
    fn on_narrow_frames_the_magnetic_ruler_snaps_to_a_drawings_ends() {
        let s = Session::new();
        // the first row's drawing over frames 1 to 30
        let mut p = tooncraft_engine::project::Project::new("t", 64, 48, 24);
        p.scenes[0].layers[0].drawings[0].length = 30;
        s.with(|st| st.editor.open(p, &tooncraft_engine::projfile::EditState::default()));
        let at = |frame: u32, fw: f32| crate::chrome::frame_x(frame, fw, 0.0) + fw / 2.0;
        let frame = |s: &Session| s.with(|st| st.editor.frame());
        // 80 wide: no snapping (8 / 80 is no whole frame)
        s.ruler_scrub(at(29, 80.0), 80.0, 0.0);
        assert_eq!(frame(&s), 29);
        // 4 wide: two frames either side of the drawing's last (30) or first (1) go there
        for (under, to) in [(28, 30), (32, 30), (33, 33), (3, 1), (4, 4)] {
            s.ruler_scrub(at(under, 4.0), 4.0, 0.0);
            assert_eq!(frame(&s), to, "under {under}");
        }
        // the magnet off: where the pointer is
        s.with(|st| st.editor.set_magnetic(false));
        s.ruler_scrub(at(28, 4.0), 4.0, 0.0);
        assert_eq!(frame(&s), 28);
    }
}
