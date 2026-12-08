//! A PSD taken into the open clip (the Library's imports): its rows put in at the top as one undo
//! step (a still picture on the selected row from the current frame when there is room there), its
//! smart objects' clips added to the Library in a folder named after it.

use crate::editor::Step;
use tooncraft_engine::psdfile::build::{Imported, Placement, PsdOptions, import_into};

use super::Editor;

impl Editor {
    /// PSD `bytes` (a file named `name`) put into the open clip as `options` say: what it made, or
    /// why it couldn't be taken. One undo step.
    pub(crate) fn import_psd(&mut self, name: &str, bytes: &[u8], options: PsdOptions) -> Result<Imported, String> {
        let canvas = self.canvas_size();
        let place = Placement { frame: self.frame.max(1), row: Some(self.layer), length: self.drawing_length.max(1) };
        let now_ms = crate::unix_now().saturating_mul(1000);
        let mut outcome = Err("there is no clip to take it into".to_owned());
        self.step(Step::PsdImport, |e| {
            let Some(mut clip) = e.clip_mut().cloned() else { return false };
            let pictures = |b: &[u8]| crate::psd_import::picture(b);
            match import_into(&mut e.project, &mut clip, canvas, bytes, name, options, place, &pictures, now_ms) {
                Ok(imported) => {
                    let rows = imported.rows;
                    let Some(slot) = e.clip_mut() else { return false };
                    *slot = clip;
                    // the first new row selected (else the row it went on stays so)
                    if rows > 0 {
                        e.layer = 0;
                    }
                    e.drawing_layer = 0;
                    outcome = Ok(imported);
                    e.clear_secondary_in_step()
                }
                Err(why) => {
                    outcome = Err(crate::psd_import::reason(&why));
                    false
                }
            }
        });
        outcome
    }
}
