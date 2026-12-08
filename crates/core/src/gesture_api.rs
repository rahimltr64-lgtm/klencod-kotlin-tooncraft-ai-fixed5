//! What the interfaces ask of the canvas's gestures beyond each pointer event: when a pointer held
//! still needs the clock (to take the pipette up, or for Shape Assist), the pipette's loupe and the
//! page flip's wheel.

use crate::editor::pipette::{self, PipetteLooks, PipetteLoupe};
use crate::page_flip::PageFlipWheel;
use crate::{Session, colour_api};

/// The pipette's loupe as it looks.
#[uniffi::export]
pub fn pipette_looks() -> PipetteLooks {
    pipette::LOOKS
}

#[uniffi::export]
impl Session {
    /// The pen's side button pressed (hovering or touching), standing in for a double tap on the
    /// pen: what Settings' Pen Button says (the eraser and back, the tool used before, the colour
    /// picker, nothing); what the interface does then.
    pub fn press_pen_button(&self) -> crate::editor::PenButtonOutcome {
        self.edit(|e| e.press_pen_button())
    }

    /// Seconds until a pointer held on the canvas wants [`Session::touch_tick`] (to take the
    /// pipette up, or to turn a stroke into its shape), none while none waits. While the session
    /// is held elsewhere (a frame being gathered), as the last pointer event left it.
    pub fn touch_due(&self) -> Option<f64> {
        let now = self.shared.now();
        // (a stroke's moves waiting for the frame: as last worked out, never taking them in here;
        // asked again after a tick that came early)
        if crate::moves_wait_for_frames(&self.shared) && crate::moves_waiting(&self.shared) {
            return self.shared.touch_due_at.lock().map(|at| (at - now).max(0.0));
        }
        let Some(mut st) = self.shared.state.try_lock() else {
            return self.shared.touch_due_at.lock().map(|at| (at - now).max(0.0));
        };
        self.held(&mut st, |st| {
            // or when a pen resting at its stroke's end turns the stroke into a shape
            let due = [st.touches.due(), st.editor.shape_assist_due()].into_iter().flatten().reduce(f64::min)?;
            Some((due - (now + st.touches.time_offset)).max(0.0))
        })
    }

    /// The clock moves on: a pointer held long enough takes the pipette up, or a pen resting long
    /// enough turns its stroke into a shape. True when either did.
    pub fn touch_tick(&self) -> bool {
        let now = self.shared.now();
        self.with(|st| {
            // (after the moves before it, those waiting for the frame too)
            crate::take_moves(&self.shared, st);
            let t = now + st.touches.time_offset;
            let fired = st.touches.tick(&mut st.editor, t);
            if fired {
                colour_api::keep_recent(st);
            }
            let shaped = st.editor.shape_assist_tick(t);
            crate::note_touch_due(&self.shared, st);
            fired || shaped
        })
    }

    /// The pipette's loupe while the pipette is in hand.
    pub fn pipette_loupe(&self) -> Option<PipetteLoupe> {
        self.edit(|e| e.pipette_loupe())
    }

    /// The page flip's number wheel while three fingers flip through the frames.
    pub fn page_flip_wheel(&self) -> Option<PageFlipWheel> {
        self.with(|st| st.touches.flip_wheel(&st.editor))
    }
}

#[cfg(test)]
mod tests {
    use crate::{Phase, PointerEvent, PointerKind, Session, Tool};

    #[test]
    fn a_held_finger_waits_on_the_sessions_clock_whatever_the_interfaces_clock_is() {
        let s = Session::with_canvas(200, 100, 12);
        s.set_viewport(300.0, 200.0, 1.0, 0.0, 0.0, 0.0, 0.0);
        assert!(s.touch_due().is_none() && !s.touch_tick() && s.pipette_loupe().is_none());
        // the interface stamps its events by a clock 1000 s ahead of the session's
        let down = PointerEvent {
            id: 1,
            phase: Phase::Down,
            kind: PointerKind::Touch,
            x: 150.0,
            y: 100.0,
            pressure: 1.0,
            radius: 0.0,
            tilt: 0.0,
            orientation: 0.0,
            time: 1000.0,
        };
        s.pointer(down);
        let due = s.touch_due().unwrap_or(-1.0);
        assert!((0.3..=0.4).contains(&due), "due in {due} s");
        assert!(!s.touch_tick());
        std::thread::sleep(std::time::Duration::from_secs_f64(due + 0.02));
        assert!(s.touch_tick());
        assert!(s.touch_due().is_none());
        assert_eq!(s.tool_state().tool, Tool::Pipette);
        let l = s.pipette_loupe().map(|l| (l.x.round(), l.y.round()));
        assert_eq!(l, Some((150.0, 60.0)));
        s.pointer(PointerEvent { phase: Phase::Up, time: 1000.5, ..down });
        assert_eq!(s.tool_state().tool, Tool::Brush);
        assert_eq!(super::pipette_looks().size, 110.0);
    }
}
