//! The onion skin out of its pegs: the popover's buttons under its opacity sliders give a
//! neighbour (by its distance) a transform, which moves it on the canvas off its registration, to
//! be seen beside the drawing; the transform tool then moves it. Tapped again, it goes back on its
//! pegs. What is set is kept with the onion skin's settings in the project's file; none of it is
//! an undo step.

use tooncraft_engine::geom::{Affine, Vec2};

use super::{Editor, Tool};

/// A press moving a neighbour: where it started on the canvas and the transform then.
#[derive(Clone, Copy, Debug)]
pub(super) struct PegDrag {
    from: Vec2,
    was: Affine,
}

impl Editor {
    /// The popover's out-of-peg button at `distance` (negative before, positive after; 0 the
    /// middle one): see [`tooncraft_engine::onion::OnionSkin::toggle_peg`]. A neighbour given a
    /// transform turns the onion skin on and is picked for the transform tool, which is taken up;
    /// one put back leaves the tool nothing to move. Whether it was given one.
    pub fn toggle_onion_peg(&mut self, distance: i32) -> bool {
        let given = self.onion.toggle_peg(distance);
        self.peg_drag = None;
        if given {
            if !self.onion_enabled {
                self.set_onion_skin(true);
            }
            self.pick_tool(Tool::Pointer);
            self.peg_edit = Some(distance);
        } else {
            self.peg_edit = None;
        }
        self.changed();
        given
    }

    /// The neighbour the transform tool moves out of its pegs, by its distance.
    pub fn peg_edited(&self) -> Option<i32> {
        self.peg_edit.filter(|d| self.tool == Tool::Pointer && self.onion.peg(*d).is_some())
    }

    /// Another tool taken up: the transform tool lets the neighbour go.
    pub(super) fn leave_pegs(&mut self) {
        self.peg_edit = None;
        self.peg_drag = None;
    }

    /// The transform tool pressed at `at` (screen units) while it moves a neighbour.
    pub(super) fn peg_begin(&mut self, at: Vec2) -> bool {
        let (Some(d), Some(from)) = (self.peg_edited(), self.to_canvas(at)) else { return false };
        let Some(was) = self.onion.peg(d) else { return false };
        self.peg_drag = Some(PegDrag { from, was });
        true
    }

    /// The press moved to `at`: the neighbour moved as far on the canvas.
    pub(super) fn peg_to(&mut self, at: Vec2) {
        let (Some(d), Some(drag), Some(to)) = (self.peg_edited(), self.peg_drag, self.to_canvas(at)) else { return };
        let moved = drag.was.then(Affine::translate(to - drag.from));
        self.onion.set_peg(d, Some(moved));
        self.changed();
    }

    /// The press let go.
    pub(super) fn peg_end(&mut self) {
        self.peg_drag = None;
    }

    /// A press is moving a neighbour.
    pub(super) fn peg_pressing(&self) -> bool {
        self.peg_drag.is_some()
    }

    /// Screen point `at` on the canvas.
    fn to_canvas(&self, at: Vec2) -> Option<Vec2> {
        Some(self.view().to_screen().inverse()?.apply(at))
    }
}

#[cfg(test)]
mod tests {
    use tooncraft_engine::project::Project;

    use super::*;

    #[test]
    fn a_neighbour_out_of_its_pegs_is_moved_by_the_transform_tool_and_drawn_moved() {
        let mut p = Project::new("t", 40, 40, 24);
        let mut first = p.new_drawing(1, 1);
        first.layers[0].pixels.paste(5, 5, 1, 1, &[0, 0, 0, 255]);
        let second = p.new_drawing(2, 1);
        if let Some(c) = p.scenes.first_mut() {
            c.layers[0].drawings = vec![first, second];
        }
        let mut e = Editor::new(p);
        e.go_to_frame(2);
        e.pick_tool(Tool::Brush);
        assert!(!e.onion_enabled);
        // the button one before: the onion skin on, the transform tool taken up on it
        assert!(e.toggle_onion_peg(-1));
        assert!(e.onion_enabled && e.tool == Tool::Pointer);
        assert_eq!(e.peg_edited(), Some(-1));
        assert!(e.timeline().onion_pegs);
        // a drag beside its box (past the tap's reach, back) moves it 10 canvas pixels right
        e.set_viewport(crate::editor::Viewport { width: 300.0, height: 200.0, density: 1.0, insets: [0.0; 4] });
        e.view = tooncraft_engine::view::View::from_affine(Affine::IDENTITY);
        e.set_transform_snapping(false);
        let (a, b) = (Vec2::new(35.0, 35.0), Vec2::new(45.0, 35.0));
        assert!(e.stroke_begin(a, 1.0));
        e.stroke_to(Vec2::new(60.0, 35.0), 1.0);
        e.stroke_to(b, 1.0);
        e.stroke_end();
        let t = e.onion.peg(-1).unwrap();
        assert!((t.e - 10.0).abs() < 1e-3 && t.f.abs() < 1e-3, "{t:?}");
        // drawn moved: the neighbour's layer is carried by it
        let frame = e.render_frame();
        let moved = frame.layers.iter().flat_map(|item| item.leaves()).any(|l| (l.transform[4] - 10.0).abs() < 1e-3);
        assert!(moved);
        // another tool lets it go; tapped again it goes back on its pegs
        e.pick_tool(Tool::Brush);
        assert_eq!(e.peg_edited(), None);
        assert!(!e.toggle_onion_peg(-1));
        assert!(e.onion.peg(-1).is_none() && !e.timeline().onion_pegs);
    }

    #[test]
    fn the_middle_button_puts_every_neighbour_back_and_turns_out_of_pegs_off() {
        let mut p = Project::new("t", 40, 40, 24);
        let drawings = vec![p.new_drawing(1, 1), p.new_drawing(2, 1), p.new_drawing(3, 1)];
        if let Some(c) = p.scenes.first_mut() {
            c.layers[0].drawings = drawings;
        }
        let mut e = Editor::new(p);
        e.go_to_frame(2);
        assert!(e.toggle_onion_peg(-1) && e.toggle_onion_peg(1));
        e.onion.set_peg(-1, Some(Affine::translate(Vec2::new(8.0, 0.0))));
        assert!(e.timeline().onion_pegs);
        // the middle one: both back on their pegs, out of pegs off, the transform tool on the layer
        assert!(!e.toggle_onion_peg(0));
        assert!(!e.onion.pegs && e.onion.peg(-1).is_none() && e.onion.peg(1).is_none());
        assert!(!e.timeline().onion_pegs);
        assert_eq!(e.peg_edited(), None);
        assert_eq!(e.tool, Tool::Pointer);
        assert!(e.onion_enabled);
    }
}
