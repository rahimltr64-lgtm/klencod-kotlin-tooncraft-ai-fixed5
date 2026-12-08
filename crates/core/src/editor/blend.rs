//! Blend modes in the editor: the Blending card's Blend Mode row for the selected drawing layer or
//! row, and the list its picker shows. Each pick is one undo step.

use crate::editor::Step;
use tooncraft_engine::blending::Blend;

use super::Editor;

impl Editor {
    /// The selected drawing layer's blend mode, and whether it can be Pass Through (a vector
    /// layer or a group); none on an empty frame.
    pub fn drawing_layer_blend(&self) -> Option<(Blend, bool)> {
        let l = self.current_drawing()?.layers.get(self.selected_drawing_layer())?;
        Some((l.blend, l.is_vector() || l.is_group() || l.is_symbol()))
    }

    /// The selected row's blend mode.
    pub fn row_blend(&self) -> Option<Blend> {
        self.clip()?.layers.get(self.layer).map(|r| r.blend)
    }

    /// Sets the selected drawing layer's blend mode (Pass Through only on a vector layer or a group).
    pub fn set_drawing_layer_blend(&mut self, blend: Blend) -> bool {
        let i = self.selected_drawing_layer();
        self.edit_drawing_layer(Step::BlendMode, i, |l| {
            (l.is_vector() || l.is_group() || l.is_symbol() || !blend.is_pass_through())
                && std::mem::replace(&mut l.blend, blend) != blend
        })
    }

    /// Sets the selected row's blend mode.
    pub fn set_row_blend(&mut self, blend: Blend) -> bool {
        let i = self.layer;
        self.edit_row(Step::BlendMode, i, |r| std::mem::replace(&mut r.blend, blend) != blend)
    }
}

#[cfg(test)]
mod tests {
    use tooncraft_engine::blending::NORMAL;
    use tooncraft_engine::brush::BlendMode;
    use tooncraft_engine::project::Project;

    use super::*;

    #[test]
    fn layers_and_rows_take_a_mode_in_one_step_and_pixel_layers_no_pass_through() {
        let mut e = Editor::new(Project::new("t", 20, 10, 24));
        assert_eq!(e.drawing_layer_blend(), Some((NORMAL, false)));
        assert_eq!(e.row_blend(), Some(Blend::PassThrough));
        let multiply = Blend::Mode(BlendMode::Multiply);
        assert!(e.set_drawing_layer_blend(multiply));
        assert!(!e.set_drawing_layer_blend(multiply), "no change");
        assert!(!e.set_drawing_layer_blend(Blend::PassThrough), "a pixel layer has none");
        assert!(e.set_row_blend(Blend::Mode(BlendMode::Screen)));
        assert_eq!(e.row_blend(), Some(Blend::Mode(BlendMode::Screen)));
        assert!(e.undo());
        assert_eq!(e.row_blend(), Some(Blend::PassThrough));
        assert!(e.undo());
        assert_eq!(e.drawing_layer_blend(), Some((NORMAL, false)));
        // a row in Screen lays its drawing as one group
        e.set_row_blend(Blend::Mode(BlendMode::Screen));
        let f = e.render_frame();
        assert!(matches!(
            f.layers.as_slice(),
            [tooncraft_engine::layered::Layered::Group { blend: BlendMode::Screen, .. }]
        ));
    }
}
