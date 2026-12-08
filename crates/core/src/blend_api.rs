//! What the interfaces ask of the Blending card's Blend Mode row: the current mode's name and the
//! picker's list (Pass Through first for rows and vector layers), and a pick.

use tooncraft_engine::blending::Blend;
use tooncraft_engine::playback::LoopMode;

use crate::Session;
use crate::brush_editor::ChoiceGroup;

/// A list row and the page it pushes over the panel (the Blend Mode's, a Loop Mode's, a settings
/// card's): the current item's name, the list's groups and the current one's place in it (counted
/// through the groups).
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct BlendPicker {
    pub label: String,
    pub groups: Vec<ChoiceGroup>,
    pub chosen: Option<u32>,
}

/// The modes a picker lists, flat, for a layer that takes Pass Through or not.
fn listed(pass_through: bool) -> Vec<Blend> {
    Blend::groups(pass_through).into_iter().flat_map(|(_, modes)| modes).collect()
}

fn picker(blend: Blend, pass_through: bool) -> BlendPicker {
    let groups = Blend::groups(pass_through)
        .into_iter()
        .map(|(title, modes)| ChoiceGroup {
            title: Some(title.to_owned()),
            items: modes.iter().map(|m| m.label().to_owned()).collect(),
            icons: Vec::new(),
        })
        .collect();
    let chosen = listed(pass_through).iter().position(|m| *m == blend).map(|i| i as u32);
    BlendPicker { label: blend.label().to_owned(), groups, chosen }
}

/// A group of rows' loops, in the Loop Mode list's order (none: Don't Loop).
const LOOPS: [(Option<LoopMode>, &str); 3] =
    [(None, "Don't Loop"), (Some(LoopMode::Normal), "Normal"), (Some(LoopMode::Boomerang), "Boomerang")];

#[uniffi::export]
impl Session {
    /// The Group card's Loop Mode row and its list (one group, "LOOP MODES"), for the selected
    /// group of rows; none when the selected row isn't one.
    pub fn loop_picker(&self) -> Option<BlendPicker> {
        let mode = self.edit(|e| e.group_loop_mode())?;
        let chosen = LOOPS.iter().position(|(m, _)| *m == mode)?;
        Some(BlendPicker {
            label: LOOPS.get(chosen).map_or("", |l| l.1).to_owned(),
            groups: vec![ChoiceGroup {
                title: Some("LOOP MODES".to_owned()),
                items: LOOPS.iter().map(|l| l.1.to_owned()).collect(),
                icons: Vec::new(),
            }],
            chosen: Some(chosen as u32),
        })
    }

    /// The Loop Mode list's item `index` picked for the selected group of rows; one undo step.
    pub fn choose_loop(&self, index: u32) -> bool {
        let Some((mode, _)) = LOOPS.get(index as usize).copied() else { return false };
        self.edit(|e| e.set_group_loop_mode(mode))
    }

    /// The Blend Mode row of the selected drawing layer, or (`row`) of the selected row; none on an
    /// empty frame.
    pub fn blend_picker(&self, row: bool) -> Option<BlendPicker> {
        self.edit(|e| {
            if row {
                e.row_blend().map(|b| picker(b, true))
            } else {
                e.drawing_layer_blend().map(|(b, vector)| picker(b, vector))
            }
        })
    }

    /// The picker's item `index` (counted through the groups) picked; one undo step.
    pub fn choose_blend(&self, row: bool, index: u32) -> bool {
        self.edit(|e| {
            if row {
                let Some(b) = listed(true).get(index as usize).copied() else { return false };
                e.set_row_blend(b)
            } else {
                let vector = e.drawing_layer_blend().is_some_and(|(_, v)| v);
                let Some(b) = listed(vector).get(index as usize).copied() else { return false };
                e.set_drawing_layer_blend(b)
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picker_lists_pass_through_for_rows_only_here_and_picks_by_place() {
        let s = Session::with_canvas(20, 10, 24);
        let layer = s.blend_picker(false).unwrap();
        assert_eq!((layer.label.as_str(), layer.chosen), ("Normal", Some(0)));
        assert_eq!(layer.groups.len(), 6);
        assert_eq!(layer.groups[0].title.as_deref(), Some("NORMAL"));
        assert_eq!(layer.groups[1].items[1], "Multiply");
        let row = s.blend_picker(true).unwrap();
        assert_eq!(row.groups[0].items, ["Pass Through", "Normal"]);
        assert_eq!((row.label.as_str(), row.chosen), ("Pass Through", Some(0)));
        // Multiply: second of DARKEN, after Normal's one item (two for a row)
        assert!(s.choose_blend(false, 2));
        assert_eq!(s.blend_picker(false).unwrap().label, "Multiply");
        assert!(s.choose_blend(true, 1));
        assert_eq!(s.blend_picker(true).unwrap().chosen, Some(1));
        assert!(!s.choose_blend(true, 99));
    }
}
