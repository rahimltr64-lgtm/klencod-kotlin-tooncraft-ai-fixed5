//! The rig's cards in the Properties panel while the bone tool is in hand, and its Bone Hierarchy
//! page.
//!
//! The cards: a warning when a bone's IK target sits under the top of the chain reaching for it
//! (with the targets it names), the selected bone's Bone card (its name, its strength) and its
//! Constraints card (Rotation Limits with their least and most turn, Independent Rotation, the IK
//! target, Ignored by IK, Max IK Stretching), then a row pushing the hierarchy page, for a rig on
//! a group or a row one pushing the Bone Bindings page (see `bone_bind`), and the vector handles'
//! mode. Each change is one undo step (a slider's moves merging).
//!
//! The page lists the bones as they nest, each followed by those under it; a tap selects one, and
//! one held and dragged (the lists' drag, `reorder`) goes under another bone or beside one with
//! the bones under it, staying where it rests (one undo step).

use crate::editor::Step;
use tooncraft_engine::bones::hierarchy::{self, Place};
use tooncraft_engine::bones::{Bone, Bones, DEFAULT_LIMIT, MAX_STRENGTH, MAX_STRETCHING, NONE, VectorSkinning, ik};
use tooncraft_engine::groups::Group;
use tooncraft_engine::project::Id;

use super::bone_tool::RigHost;
use super::camera::FieldInfo;
use super::effects::{EffectCard, EffectControl, EffectRowKind, Format, button, row, slider, text};
use super::groups::Entry;
use super::{Editor, Tool};

/// The warning's button: the theme's warning yellow under a near-black label.
pub const WARNING_FILL: u32 = 0xF6BB41;
pub const WARNING_INK: u32 = 0x1A1A1A;
/// What the warning's button shows over the canvas (the guide it would open isn't made yet).
pub const FEEDBACK_NOTICE: &str = "A target under its own chain moves as the chain reaches for it";
/// How many affected targets the warning names before it trails off.
const MOST_NAMED: usize = 4;
/// The Vector Skinning Mode list, in its order.
const SKINNING: [(&str, VectorSkinning); 3] = [
    ("Smooth", VectorSkinning::Smooth),
    ("Localized", VectorSkinning::Localized),
    ("Smooth (Legacy)", VectorSkinning::SmoothLegacy),
];

/// A row of the Bone Hierarchy page: the bone (its index in the rig), its name, how many bones it
/// sits under, and whether it is the selected one.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct BoneHierarchyRow {
    pub bone: u32,
    pub name: String,
    pub depth: u32,
    pub selected: bool,
}

/// Whether `c` is one of the rig's cards' controls.
pub(super) fn is_bone_control(c: EffectControl) -> bool {
    use EffectControl as C;
    matches!(
        c,
        C::BoneFeedbackLoop
            | C::BoneAffectedTargets
            | C::BoneName
            | C::BoneStrength
            | C::BoneRotationLimits
            | C::BoneMinRotation
            | C::BoneMaxRotation
            | C::BoneIndependentRotation
            | C::BoneIkTarget
            | C::BoneIgnoredByIk
            | C::BoneMaxIkStretching
            | C::BoneHierarchy
            | C::BoneBindings
            | C::BoneVectorSkinning
    )
}

/// The names of the targets IK chains of `rig` reach for from under their own top, each chain's
/// once: the first few joined, trailing off after them.
fn affected_targets(rig: &Bones) -> Option<String> {
    let n = rig.bones.len();
    let names: Vec<&str> = ik::feedback_loops(rig)
        .into_iter()
        .filter_map(|e| rig.bones.get(rig.bones.get(e)?.ik_target_index(e, n)?).map(|t| t.name.as_str()))
        .collect();
    if names.is_empty() {
        return None;
    }
    let mut out = names.iter().take(MOST_NAMED).copied().collect::<Vec<_>>().join(", ");
    if names.len() > MOST_NAMED {
        out.push_str(", …");
    }
    Some(out)
}

/// The IK Target list for bone `i` of `rig`: None, then every other bone in the rig's order; and
/// which one it reaches for.
fn ik_options(rig: &Bones, i: usize) -> (Vec<String>, u32) {
    let n = rig.bones.len();
    let target = rig.bones.get(i).and_then(|b| b.ik_target_index(i, n));
    let mut options = vec!["None".to_owned()];
    let mut chosen = 0;
    for (j, b) in rig.bones.iter().enumerate().filter(|(j, _)| *j != i) {
        if Some(j) == target {
            chosen = options.len() as u32;
        }
        options.push(b.name.clone());
    }
    (options, chosen)
}

impl Editor {
    /// The rig's cards while the bone tool is in hand (none otherwise): the warning, the selected
    /// bone's Bone and Constraints cards, the hierarchy page's row and Vector Skinning Mode.
    pub(super) fn bone_cards(&self) -> Vec<EffectCard> {
        use EffectControl as C;
        if self.tool != Tool::Bone {
            return Vec::new();
        }
        let Some(host) = self.rig_host() else { return Vec::new() };
        let Some((rig, _)) = self.rig_of_host(host) else { return Vec::new() };
        let card = |title: &str, rows| EffectCard { id: host.effect, title: title.to_owned(), rows };
        let toggle = |c: C, label: &str, on: bool| row(c, label, EffectRowKind::Toggle { on });
        let mut cards = Vec::new();
        if let Some(named) = affected_targets(rig) {
            cards.push(card(
                "Warning ⚠️",
                vec![
                    button(C::BoneFeedbackLoop, "IK Feedback Loop", WARNING_FILL, WARNING_INK),
                    row(
                        C::BoneAffectedTargets,
                        "Affected IK Targets",
                        EffectRowKind::Text { text: named, editable: false },
                    ),
                ],
            ));
        }
        if let Some(i) = self.selected_bone()
            && let Some(b) = rig.bones.get(i)
        {
            cards.push(card(
                "Bone",
                vec![
                    row(C::BoneName, "Name", EffectRowKind::Text { text: b.name.clone(), editable: true }),
                    slider(C::BoneStrength, "Strength", b.strength, (0.0, MAX_STRENGTH), Format::Plain(2)),
                ],
            ));
            let c = &b.constraints;
            let mut rows = vec![toggle(C::BoneRotationLimits, "Rotation Limits", c.limits.is_some())];
            if let Some((lo, hi)) = c.limits {
                let field = |control, label: &str, v: f32| FieldInfo {
                    control,
                    label: label.to_owned(),
                    value: v.to_degrees(),
                    text: text(v, Format::Angle),
                };
                let fields = vec![field(C::BoneMinRotation, "Min", lo), field(C::BoneMaxRotation, "Max", hi)];
                rows.push(row(C::BoneMinRotation, "", EffectRowKind::Fields { fields }));
            }
            rows.push(toggle(C::BoneIndependentRotation, "Independent Rotation", c.independent_rotation));
            let (options, chosen) = ik_options(rig, i);
            rows.push(row(C::BoneIkTarget, "IK Target", EffectRowKind::Choice { options, chosen }));
            rows.push(toggle(C::BoneIgnoredByIk, "Ignored by IK", c.ignored_by_ik));
            rows.push(slider(
                C::BoneMaxIkStretching,
                "Max IK Stretching",
                c.max_ik_stretching,
                (1.0, MAX_STRETCHING),
                Format::Percent(1),
            ));
            cards.push(card("Constraints", rows));
        }
        cards.push(card("", vec![row(C::BoneHierarchy, "Edit Bone Hierarchy", EffectRowKind::Link)]));
        // a rig on a group or a row binds layers to its bones
        if self.rig_binds() {
            cards.push(card("", vec![row(C::BoneBindings, "Edit Bone Bindings", EffectRowKind::Link)]));
        }
        let chosen = SKINNING.iter().position(|(_, m)| *m == rig.vector_skinning).unwrap_or(0) as u32;
        let options = SKINNING.iter().map(|(label, _)| (*label).to_owned()).collect();
        cards.push(card(
            "",
            vec![row(C::BoneVectorSkinning, "Vector Skinning Mode", EffectRowKind::Choice { options, chosen })],
        ));
        cards
    }

    /// The rig the cards edit and its selected bone.
    fn card_bone(&self) -> Option<(RigHost, usize)> {
        if self.tool != Tool::Bone {
            return None;
        }
        Some((self.rig_host()?, self.selected_bone()?))
    }

    /// Changes the selected bone by `f` (whether it changed it): one undo step, or merged into the
    /// last one when that was `merge`'s too (a slider's moves).
    fn change_bone(&mut self, merge: Option<&'static str>, f: impl FnOnce(&mut Bone) -> bool) -> bool {
        let Some((host, i)) = self.card_bone() else { return false };
        let change = move |e: &mut Editor| e.edit_rig(host, |rig, _| rig.bones.get_mut(i).is_some_and(f));
        match merge {
            Some(key) => self.step_merging(Step::Bone, (key, host.effect), change),
            None => self.step(Step::Bone, change),
        }
    }

    /// A number of the cards: Strength (0 to 5), Max IK Stretching (1 to 5 times), or the least or
    /// most turn of the rotation limits (typed in degrees).
    pub(super) fn set_bone_number(&mut self, control: EffectControl, value: f32) -> bool {
        use EffectControl as C;
        if !value.is_finite() {
            return false;
        }
        let set = |slot: &mut f32, v: f32| std::mem::replace(slot, v) != v;
        match control {
            C::BoneStrength => {
                self.change_bone(Some("bone strength"), |b| set(&mut b.strength, value.clamp(0.0, MAX_STRENGTH)))
            }
            C::BoneMaxIkStretching => self.change_bone(Some("bone stretching"), |b| {
                set(&mut b.constraints.max_ik_stretching, value.clamp(1.0, MAX_STRETCHING))
            }),
            C::BoneMinRotation | C::BoneMaxRotation => self.change_bone(None, |b| match &mut b.constraints.limits {
                Some((lo, _)) if control == C::BoneMinRotation => set(lo, value.to_radians()),
                Some((_, hi)) => set(hi, value.to_radians()),
                None => false,
            }),
            _ => false,
        }
    }

    /// A switch of the cards: Rotation Limits (on at 60° either way), Independent Rotation,
    /// Ignored by IK.
    pub(super) fn set_bone_flag(&mut self, control: EffectControl, on: bool) -> bool {
        use EffectControl as C;
        let flip = |slot: &mut bool| std::mem::replace(slot, on) != on;
        match control {
            C::BoneRotationLimits => self.change_bone(None, |b| {
                let limits = on.then_some((-DEFAULT_LIMIT, DEFAULT_LIMIT));
                if b.constraints.limits.is_some() == on {
                    return false;
                }
                b.constraints.limits = limits;
                true
            }),
            C::BoneIndependentRotation => self.change_bone(None, |b| flip(&mut b.constraints.independent_rotation)),
            C::BoneIgnoredByIk => self.change_bone(None, |b| flip(&mut b.constraints.ignored_by_ik)),
            _ => false,
        }
    }

    /// A pick from a list of the cards: the bone's IK target (0 None, then the other bones in
    /// order), or the rig's Vector Skinning Mode.
    pub(super) fn choose_bone_option(&mut self, control: EffectControl, index: usize) -> bool {
        use EffectControl as C;
        match control {
            C::BoneIkTarget => {
                let Some((host, i)) = self.card_bone() else { return false };
                let Some(n) = self.rig_of_host(host).map(|(r, _)| r.bones.len()) else { return false };
                let target = match index {
                    0 => NONE,
                    k => match (0..n).filter(|j| *j != i).nth(k - 1) {
                        Some(j) => j as i64,
                        None => return false,
                    },
                };
                self.change_bone(None, |b| std::mem::replace(&mut b.constraints.ik_target, target) != target)
            }
            C::BoneVectorSkinning => {
                let Some(host) = self.rig_host().filter(|_| self.tool == Tool::Bone) else { return false };
                let Some(&(_, mode)) = SKINNING.get(index) else { return false };
                self.step(Step::Bone, |e| {
                    e.edit_rig(host, |rig, _| std::mem::replace(&mut rig.vector_skinning, mode) != mode)
                })
            }
            _ => false,
        }
    }

    /// The bone's name typed.
    pub(super) fn set_bone_text(&mut self, control: EffectControl, name: &str) -> bool {
        control == EffectControl::BoneName
            && self.change_bone(None, |b| std::mem::replace(&mut b.name, name.to_owned()) != name)
    }

    /// The warning's button: what it means shown over the canvas.
    pub(super) fn press_bone_button(&mut self, control: EffectControl) -> bool {
        if control != EffectControl::BoneFeedbackLoop || self.tool != Tool::Bone || self.rig_host().is_none() {
            return false;
        }
        self.notice = Some(FEEDBACK_NOTICE.into());
        self.changed();
        true
    }

    // ---- the hierarchy page ----

    /// The Bone Hierarchy page's rows, top first: each bone followed by those under it (none with
    /// no rig selected).
    pub fn bone_hierarchy(&self) -> Vec<BoneHierarchyRow> {
        let Some((rig, _)) = self.rig_host().and_then(|h| self.rig_of_host(h)) else { return Vec::new() };
        let selected = self.selected_bone();
        hierarchy::tree(rig)
            .into_iter()
            .filter_map(|n| {
                Some(BoneHierarchyRow {
                    bone: n.bone as u32,
                    name: rig.bones.get(n.bone)?.name.clone(),
                    depth: n.depth as u32,
                    selected: Some(n.bone) == selected,
                })
            })
            .collect()
    }

    /// A row of the page tapped: its bone selected.
    pub fn select_hierarchy_bone(&mut self, bone: usize) {
        let n = self.rig_host().and_then(|h| self.rig_of_host(h)).map_or(0, |(r, _)| r.bones.len());
        if bone < n && self.selected_bone() != Some(bone) {
            self.select_bone(Some(bone));
            self.changed();
        }
    }

    /// The page's rows as a list that can be dragged: each bone (its index as its id) able to
    /// take others under it.
    pub(super) fn bone_entries(&self) -> Vec<Entry> {
        let Some((rig, _)) = self.rig_host().and_then(|h| self.rig_of_host(h)) else { return Vec::new() };
        hierarchy::tree(rig)
            .into_iter()
            .map(|n| Entry {
                id: n.bone as Id,
                depth: n.depth,
                group: Some(Group::default()),
                locked: false,
                name: rig.bones.get(n.bone).map(|b| b.name.clone()).unwrap_or_default(),
            })
            .collect()
    }

    /// The selected bone's place on the page (past the end with none).
    pub(super) fn bone_place(&self) -> usize {
        let entries = self.bone_entries();
        self.selected_bone().and_then(|b| entries.iter().position(|e| e.id == b as Id)).unwrap_or(entries.len())
    }

    /// Bone `bone` dropped on the page `to`: moved there with the bones under it (one undo step),
    /// the selection following it. Each bone's new index by its old one; none when nothing moved.
    pub(super) fn drop_bone(&mut self, bone: usize, to: Place) -> Option<Vec<usize>> {
        let host = self.rig_host()?;
        let selected = self.selected_bone();
        let mut map = None;
        self.step(Step::BoneHierarchy, |e| {
            e.edit_rig(host, |rig, keys| {
                map = rig.move_bone(keys, bone, to);
                map.is_some()
            })
        });
        let map = map?;
        self.select_bone(selected.and_then(|s| map.get(s).copied()));
        self.close_bone_menu();
        Some(map)
    }
}

#[cfg(test)]
mod tests;
