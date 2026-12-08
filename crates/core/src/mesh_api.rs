//! What the interfaces ask of the mesh tool (the left bar it brings while a Mesh effect is
//! selected: back, add, cut, transform; what it shows over the canvas) and of Warp mode's alert.
//! The Warp effect's points come with the transform tool's gizmo, their depth menu as its menu.

use crate::Session;
use crate::editor::{MeshBar, MeshGizmo, MeshMode, WarpAnswer, WarpPrompt};

#[uniffi::export]
impl Session {
    /// The left bar's mesh tools, while a Mesh effect is selected in the Effects card: which of
    /// add, cut and transform is lit. None: the usual tools.
    pub fn mesh_bar(&self) -> Option<MeshBar> {
        self.edit(|e| e.mesh_bar())
    }

    /// The mesh bar's `mode` button: the mesh tool in that mode, its words over the canvas for a
    /// moment when newly picked ([`Session::tool_banner`]).
    pub fn pick_mesh_mode(&self, mode: MeshMode) {
        let now = self.shared.now();
        self.edit(|e| e.pick_mesh_mode_from_bar(mode, now));
    }

    /// The mesh bar's back button: the mesh let go, the transform tool picked.
    pub fn mesh_back(&self) {
        self.edit(|e| e.mesh_back());
    }

    /// The mesh's triangles and points over the canvas while the mesh tool is in hand.
    pub fn mesh_gizmo(&self) -> Option<MeshGizmo> {
        self.edit(|e| e.mesh_gizmo())
    }

    /// Warp mode picked on a layer with no selection and no Warp effect: the alert asking whether
    /// to add one (or, on a pixel layer, to bend its pixels once).
    pub fn warp_prompt(&self) -> Option<WarpPrompt> {
        self.edit(|e| e.warp_prompt())
    }

    /// The alert's answer.
    pub fn answer_warp_prompt(&self, answer: WarpAnswer) -> bool {
        self.edit(|e| e.answer_warp_prompt(answer))
    }
}

#[cfg(test)]
mod tests {
    use crate::{Session, Tool};

    #[test]
    fn a_mesh_effect_brings_the_mesh_bar() {
        let s = Session::new();
        assert!(s.mesh_bar().is_none());
        s.add_effect(false, 123);
        // a new mesh has no points: add mode
        assert_eq!(s.tool_state().tool, Tool::Mesh);
        let bar = s.mesh_bar().unwrap();
        assert!(bar.add && !bar.cut && !bar.transform);
        s.pick_mesh_mode(crate::MeshMode::Cut);
        assert!(s.mesh_bar().unwrap().cut);
        s.mesh_back();
        assert!(s.mesh_bar().is_none());
        assert_eq!(s.tool_state().tool, Tool::Pointer);
    }
}
