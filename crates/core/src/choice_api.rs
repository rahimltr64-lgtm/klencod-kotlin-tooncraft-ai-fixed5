//! The page a settings card's list row pushes over its panel, as the Blend Mode row's does: back
//! to the panel, the list's heading (when it has one, in capitals), its items (each with its
//! picture when the list has them), the current one lit and brought into view; a pick takes at
//! once and the page stays. Every list row of the Properties panel's cards (an effect's, the
//! camera's, a path or text layer's, a rig's), of the Edit Guides and crop pages and of the Liquify
//! popover pushes one; the Typeface row pushes its own page.

use crate::Session;
use crate::blend_api::BlendPicker;
use crate::brush_editor::ChoiceGroup;
use crate::editor::{EffectControl, EffectRowKind};
use crate::icons::Icon;

/// The lists' headings.
pub(crate) const STROKE_ALIGNMENTS: &str = "STROKE ALIGNMENTS";
pub(crate) const CAP_STYLES: &str = "CAP STYLES";
pub(crate) const JOIN_STYLES: &str = "JOIN STYLES";

/// The pictures of a path's stroke alignments (Inside, Center, Outside), its line's caps (Butt,
/// Round, Square) and joins (Miter, Round, Bevel), in their lists' order.
pub(crate) const ALIGN_ICONS: [Icon; 3] = [Icon::AlignInside, Icon::AlignCenter, Icon::AlignOutside];
pub(crate) const CAP_ICONS: [Icon; 3] = [Icon::CapButt, Icon::CapRound, Icon::CapSquare];
pub(crate) const JOIN_ICONS: [Icon; 3] = [Icon::JoinMiter, Icon::JoinRound, Icon::JoinBevel];

/// The Liquify popover's filters (Nearest, Bilinear).
const FILTER_ICONS: [Icon; 2] = [Icon::FilterNearest, Icon::FilterBilinear];

/// One list group: its heading, its items and their pictures (none, or one for each item).
pub(crate) fn group(title: Option<&str>, items: Vec<&str>, icons: &[Icon]) -> ChoiceGroup {
    ChoiceGroup {
        title: title.map(str::to_owned),
        items: items.into_iter().map(str::to_owned).collect(),
        icons: icons.to_vec(),
    }
}

/// The heading and the items' pictures of the list row `control` pushes. An effect's stroke list
/// has a heading but no pictures; a path's has both.
fn look(control: EffectControl) -> (Option<&'static str>, &'static [Icon]) {
    use EffectControl as C;
    match control {
        C::Alignment => (Some(STROKE_ALIGNMENTS), &[]),
        C::PathAlignment => (Some(STROKE_ALIGNMENTS), &ALIGN_ICONS),
        C::PathCap => (Some(CAP_STYLES), &CAP_ICONS),
        C::PathJoin => (Some(JOIN_STYLES), &JOIN_ICONS),
        C::GuideType | C::RulerType => (Some("TYPE"), &[]),
        C::GuidePerspectiveMode => (Some("PERSPECTIVE MODE"), &[]),
        C::GuideSymmetryMode => (Some("SYMMETRY MODE"), &[]),
        C::LiquifyFilter => (None, &FILTER_ICONS),
        _ => (None, &[]),
    }
}

/// The page of a list row whose items are `options`, `chosen` the current one.
fn page(control: EffectControl, options: Vec<String>, chosen: u32) -> BlendPicker {
    let (title, icons) = look(control);
    // pictures only when there is one for each item
    let icons = if icons.len() == options.len() { icons.to_vec() } else { Vec::new() };
    let label = options.get(chosen as usize).cloned().unwrap_or_default();
    let chosen = ((chosen as usize) < options.len()).then_some(chosen);
    BlendPicker { label, groups: vec![ChoiceGroup { title: title.map(str::to_owned), items: options, icons }], chosen }
}

#[uniffi::export]
impl Session {
    /// The page list row `control` of settings card `id` pushes (an effect's card of the selected
    /// row when `row`): its heading, items, pictures and the current item. None when no card shown
    /// has that list row (the page goes back). A pick goes to [`Session::choose_effect_option`].
    pub fn choice_picker(&self, row: bool, id: u64, control: EffectControl) -> Option<BlendPicker> {
        let found = self.edit(|e| e.card_row(row, id, control))?;
        match found.kind {
            EffectRowKind::Choice { options, chosen } => Some(page(control, options, chosen)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
