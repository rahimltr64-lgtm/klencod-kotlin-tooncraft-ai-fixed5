//! What the interfaces ask of the bone tool: the left bar it brings while a rig is selected (back,
//! the transform tool, add, transform), what it shows over the canvas, and the rig's Bone
//! Hierarchy and Bone Bindings pages. Its menu comes as the transform tool's does; the rig's cards as the effects'.

use crate::Session;
use crate::editor::BoneBindingsPage;
use crate::editor::bone_cards::BoneHierarchyRow;
use crate::editor::{BoneBar, BoneGizmo, BoneMode};
use crate::settings_api::keep_settings;

#[uniffi::export]
impl Session {
    /// The left bar's bone tools, while a rig (a Bones effect) is selected in the Effects card:
    /// which of the transform tool, add and transform is lit. None: the usual tools.
    pub fn bone_bar(&self) -> Option<BoneBar> {
        self.edit(|e| e.bone_bar())
    }

    /// The bone bar's `mode` button: the bone tool in that mode (kept with the settings), its
    /// words over the canvas for a moment when newly picked ([`Session::tool_banner`]).
    pub fn pick_bone_mode(&self, mode: BoneMode) {
        let now = self.shared.now();
        self.with(|st| {
            st.editor.pick_bone_mode_from_bar(mode, now);
            keep_settings(st);
        });
    }

    /// The bone bar's back button: the rig let go, the transform tool picked.
    pub fn bone_back(&self) {
        self.edit(|e| e.bone_back());
    }

    /// What the bone tool shows over the canvas.
    pub fn bone_gizmo(&self) -> Option<BoneGizmo> {
        self.edit(|e| e.bone_gizmo())
    }

    /// The Bone Hierarchy page's rows (pushed by the rig's Edit Bone Hierarchy row), top first:
    /// each bone followed by those under it. They are dragged as the lists' rows are
    /// (`list_press` with `LayerList::Bones`).
    pub fn bone_hierarchy(&self) -> Vec<BoneHierarchyRow> {
        self.edit(|e| e.bone_hierarchy())
    }

    /// A row of the Bone Hierarchy page tapped: its bone (`BoneHierarchyRow::bone`) selected.
    pub fn select_hierarchy_bone(&self, bone: u32) {
        self.edit(|e| e.select_hierarchy_bone(bone as usize));
    }

    /// The rig's Edit Bone Bindings row pushed the Bone Bindings page: the canvas outlines the
    /// selected bone's bound layers while it is open.
    pub fn open_bone_bindings(&self) {
        self.edit(|e| e.open_bone_bindings());
    }

    /// The Bone Bindings page went away (its back button, or the panel changed).
    pub fn close_bone_bindings(&self) {
        self.edit(|e| e.close_bone_bindings());
    }

    /// The Bone Bindings page while it is open: the selected bone's name (or the words asking for
    /// one), whether Reset works, and its rows.
    pub fn bone_bindings_page(&self) -> Option<BoneBindingsPage> {
        self.edit(|e| e.bone_bindings_page())
    }

    /// A row of the page tapped: its layer (`BoneBindingRow::id`) bound to the selected bone, or let
    /// go (one undo step).
    pub fn toggle_bone_binding(&self, id: u64) -> bool {
        self.edit(|e| e.toggle_bone_binding(id))
    }

    /// The page's Reset: every layer the selected bone is bound to let go (one undo step).
    pub fn reset_bone_bindings(&self) -> bool {
        self.edit(|e| e.reset_bone_bindings())
    }

    /// The thumbnail of the Bone Bindings page's drawing layer `id`, `width` x `height` pixels.
    pub fn bone_binding_thumbnail(&self, id: u64, width: u32, height: u32) -> Option<crate::Thumbnail> {
        let (w, h) = (width.clamp(1, 1024), height.clamp(1, 1024));
        self.edit(|e| e.bone_binding_thumbnail(id, w, h)).map(|pixels| crate::Thumbnail { width: w, height: h, pixels })
    }

    /// A row's triangle on the page: what it holds folded away or shown (on the page alone).
    pub fn fold_bone_binding_row(&self, id: u64, folded: bool) {
        self.edit(|e| e.fold_bone_binding_row(id, folded));
    }
}

#[cfg(test)]
mod tests {
    use crate::editor::BoneMode;
    use crate::{Phase, PointerEvent, PointerKind, Session, Tool};

    fn pen(s: &Session, phase: Phase, x: f32, y: f32) {
        s.pointer(PointerEvent {
            id: 1,
            phase,
            kind: PointerKind::Pen,
            x,
            y,
            pressure: 1.0,
            radius: 0.0,
            tilt: 0.0,
            orientation: 0.0,
            time: 0.0,
        });
    }

    #[test]
    fn the_bar_comes_with_a_rig_and_bones_are_laid_through_the_session() {
        let s = Session::with_canvas(400, 300, 12);
        s.set_viewport(500.0, 400.0, 1.0, 0.0, 0.0, 0.0, 0.0);
        s.fit();
        assert!(s.bone_bar().is_none());
        assert!(s.add_effect(false, tooncraft_engine::effects::BONES));
        let bar = s.bone_bar().unwrap();
        assert!(bar.add && !bar.transform && !bar.pointer);
        assert_eq!(s.tool_state().tool, Tool::Bone);
        for (phase, x) in [(Phase::Down, 150.0), (Phase::Move, 190.0), (Phase::Move, 250.0), (Phase::Up, 250.0)] {
            pen(&s, phase, x, 200.0);
        }
        let g = s.bone_gizmo().unwrap();
        assert_eq!(g.bones.len(), 1);
        assert!(g.bones[0].selected);
        s.pick_bone_mode(BoneMode::Transform);
        assert!(s.bone_bar().unwrap().transform);
        // back: the rig let go, the usual bar and the transform tool
        s.bone_back();
        assert!(s.bone_bar().is_none());
        assert_eq!(s.tool_state().tool, Tool::Pointer);
        assert!(s.bone_gizmo().is_none());
    }

    #[test]
    fn the_mode_and_the_menus_switches_are_kept_with_the_settings() {
        let dir = std::env::temp_dir().join(format!("tooncraft-bone-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let s = Session::with_canvas(400, 300, 12);
        s.set_settings_folder(dir.to_string_lossy().into_owned());
        s.add_effect(false, tooncraft_engine::effects::BONES);
        s.pick_bone_mode(BoneMode::Transform);
        let again = Session::with_canvas(400, 300, 12);
        again.set_settings_folder(dir.to_string_lossy().into_owned());
        again.add_effect(false, tooncraft_engine::effects::BONES);
        // a rig with no bones starts in add mode whatever was kept
        assert!(again.bone_bar().unwrap().add);
        let kept = crate::settings::AppSettings::load(&dir);
        assert_eq!(kept.bones.mode, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
