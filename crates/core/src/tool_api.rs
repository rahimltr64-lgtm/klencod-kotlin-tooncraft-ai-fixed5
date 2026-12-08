//! What the interfaces ask of the tools' settings: the fill tool's (the top bar's Threshold, and
//! the Fill card of Settings › Tools, whose rows `settings_api` lists).

use tooncraft_engine::fill::{FillBlend, FillSettings, MAX_BLUR, MAX_EXPAND, MAX_GAP, VectorFillMode};

use crate::Session;
use crate::settings_api::{SettingsKind, keep_settings};

/// How a fill's colour goes into the layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum FillBlendMode {
    Automatic,
    InFront,
    Behind,
    Erase,
}

impl From<FillBlend> for FillBlendMode {
    fn from(b: FillBlend) -> FillBlendMode {
        match b {
            FillBlend::Automatic => FillBlendMode::Automatic,
            FillBlend::InFront => FillBlendMode::InFront,
            FillBlend::Behind => FillBlendMode::Behind,
            FillBlend::Erase => FillBlendMode::Erase,
        }
    }
}

impl From<FillBlendMode> for FillBlend {
    fn from(b: FillBlendMode) -> FillBlend {
        match b {
            FillBlendMode::Automatic => FillBlend::Automatic,
            FillBlendMode::InFront => FillBlend::InFront,
            FillBlendMode::Behind => FillBlend::Behind,
            FillBlendMode::Erase => FillBlend::Erase,
        }
    }
}

/// The fill tool's settings as the interfaces show them.
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct FillOptions {
    /// The Threshold slider, 0..1 (out of 255).
    pub threshold: f32,
    /// Source: All Layers (else Selected Layer).
    pub all_layers: bool,
    /// Pixels, 0..20.
    pub expand: u32,
    pub blend: FillBlendMode,
    pub anti_aliasing: bool,
    /// Pixels, 0..20.
    pub blur: u32,
    pub smart_recolor: bool,
    pub close_gaps: bool,
    /// Pixels, 0..50.
    pub gap_size: u32,
}

impl From<FillSettings> for FillOptions {
    fn from(s: FillSettings) -> FillOptions {
        FillOptions {
            threshold: f32::from(s.threshold) / 255.0,
            all_layers: s.all_layers,
            expand: s.expand,
            blend: s.blend.into(),
            anti_aliasing: s.anti_aliasing,
            blur: s.blur,
            smart_recolor: s.smart_recolor,
            close_gaps: s.close_gaps,
            gap_size: s.gap_size,
        }
    }
}

impl FillOptions {
    /// The settings these give, the vector ones kept from `now`.
    fn settings(self, now: FillSettings) -> FillSettings {
        let t = if self.threshold.is_finite() { self.threshold.clamp(0.0, 1.0) } else { 90.0 / 255.0 };
        FillSettings {
            threshold: (t * 255.0).round() as u8,
            all_layers: self.all_layers,
            expand: self.expand,
            blend: self.blend.into(),
            anti_aliasing: self.anti_aliasing,
            blur: self.blur,
            smart_recolor: self.smart_recolor,
            close_gaps: self.close_gaps,
            gap_size: self.gap_size,
            ..now
        }
        .clamped()
    }
}

/// A row of the Fill card.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum FillControl {
    Source,
    Expand,
    BlendMode,
    AntiAliasing,
    Blur,
    SmartRecolor,
    CloseGaps,
    GapSize,
    VectorFillMode,
    MergeShapes,
}

/// The Fill card's parts (their titles) and rows for settings `f`.
/// A row of the Fill card: what it sets, its label and how it looks.
pub(crate) type FillRow = (FillControl, &'static str, SettingsKind);

pub(crate) fn fill_rows(f: &FillSettings) -> Vec<(&'static str, Vec<FillRow>)> {
    let px = |v: u32, most: u32| SettingsKind::Slider { position: v as f32 / most as f32, text: format!("{v}px") };
    vec![
        (
            "Fill",
            vec![(
                FillControl::Source,
                "Source",
                SettingsKind::Segments {
                    labels: vec!["Selected Layer".into(), "All Layers".into()],
                    chosen: u32::from(f.all_layers),
                },
            )],
        ),
        (
            "Pixel Fill",
            vec![
                (FillControl::Expand, "Expand", px(f.expand, MAX_EXPAND)),
                (FillControl::BlendMode, "Blend Mode", SettingsKind::Choice { value: f.blend.label().into() }),
                (FillControl::AntiAliasing, "Anti-Aliasing", SettingsKind::Toggle { on: f.anti_aliasing }),
                (FillControl::Blur, "Blur", px(f.blur, MAX_BLUR)),
                (FillControl::SmartRecolor, "Smart Recolor", SettingsKind::Toggle { on: f.smart_recolor }),
                (FillControl::CloseGaps, "Close Gaps", SettingsKind::Toggle { on: f.close_gaps }),
                (FillControl::GapSize, "Gap Size", px(f.gap_size, MAX_GAP)),
            ],
        ),
        (
            "Vector Fill",
            vec![
                (
                    FillControl::VectorFillMode,
                    "Vector Fill Mode",
                    SettingsKind::Choice { value: f.vector_mode.label().into() },
                ),
                (
                    FillControl::MergeShapes,
                    "Merge New Shapes If Possible",
                    SettingsKind::Toggle { on: f.merge_vector_shapes },
                ),
            ],
        ),
    ]
}

/// A slider row of the Fill card moved to `position` (0..1 along its track).
pub(crate) fn fill_slider(f: &mut FillSettings, control: FillControl, position: f32) {
    if !position.is_finite() {
        return;
    }
    let at = |most: u32| (position.clamp(0.0, 1.0) * most as f32).round() as u32;
    match control {
        FillControl::Expand => f.expand = at(MAX_EXPAND),
        FillControl::Blur => f.blur = at(MAX_BLUR),
        FillControl::GapSize => f.gap_size = at(MAX_GAP),
        _ => {}
    }
}

pub(crate) fn fill_toggle(f: &mut FillSettings, control: FillControl, on: bool) {
    match control {
        FillControl::AntiAliasing => f.anti_aliasing = on,
        FillControl::SmartRecolor => f.smart_recolor = on,
        FillControl::CloseGaps => f.close_gaps = on,
        FillControl::MergeShapes => f.merge_vector_shapes = on,
        _ => {}
    }
}

pub(crate) fn fill_segment(f: &mut FillSettings, control: FillControl, index: u32) {
    if control == FillControl::Source {
        f.all_layers = index == 1;
    }
}

/// The list a choice row of the Fill card pushes, and the chosen item.
pub(crate) fn fill_choices(f: &FillSettings, control: FillControl) -> (Vec<String>, Option<u32>) {
    match control {
        FillControl::BlendMode => (
            FillBlend::ALL.iter().map(|b| b.label().to_owned()).collect(),
            FillBlend::ALL.iter().position(|b| *b == f.blend).map(|i| i as u32),
        ),
        FillControl::VectorFillMode => (
            VectorFillMode::ALL.iter().map(|m| m.label().to_owned()).collect(),
            VectorFillMode::ALL.iter().position(|m| *m == f.vector_mode).map(|i| i as u32),
        ),
        _ => (Vec::new(), None),
    }
}

/// Item `index` of a Fill card choice row's list was picked.
pub(crate) fn fill_choose(f: &mut FillSettings, control: FillControl, index: u32) {
    match control {
        FillControl::BlendMode => {
            if let Some(b) = FillBlend::ALL.get(index as usize) {
                f.blend = *b;
            }
        }
        FillControl::VectorFillMode => {
            if let Some(m) = VectorFillMode::ALL.get(index as usize) {
                f.vector_mode = *m;
            }
        }
        _ => {}
    }
}

#[uniffi::export]
impl Session {
    pub fn fill_options(&self) -> FillOptions {
        self.edit(|e| e.fill_settings().into())
    }

    pub fn set_fill_options(&self, options: FillOptions) {
        self.with(|st| {
            let now = st.editor.fill_settings();
            st.editor.set_fill_settings(options.settings(now));
            keep_settings(st);
        });
    }

    /// The top bar's Threshold slider moved to `slider` (0..1).
    pub fn set_fill_threshold(&self, slider: f32) {
        self.with(|st| {
            st.editor.set_fill_threshold(slider);
            keep_settings(st);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Phase, PointerEvent, PointerKind, Tool};

    fn tap(s: &Session, x: f32, y: f32) {
        for phase in [Phase::Down, Phase::Up] {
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
    }

    #[test]
    fn the_fill_settings_start_at_their_defaults_and_are_kept_between_runs() {
        let dir = std::env::temp_dir().join(format!("tooncraft-tool-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let s = Session::new();
        s.set_settings_folder(dir.to_string_lossy().into_owned());
        let o = s.fill_options();
        assert_eq!((o.threshold * 255.0).round(), 90.0);
        assert_eq!((o.blend, o.gap_size, o.anti_aliasing, o.smart_recolor), (FillBlendMode::Automatic, 40, true, true));
        s.set_fill_threshold(0.5);
        s.set_fill_options(FillOptions { close_gaps: true, expand: 99, ..s.fill_options() });
        let again = Session::new();
        again.set_settings_folder(dir.to_string_lossy().into_owned());
        let o = again.fill_options();
        assert_eq!(((o.threshold * 255.0).round(), o.close_gaps, o.expand), (128.0, true, 20));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_tap_with_the_fill_tool_fills_and_undoes_in_one_step() {
        let s = Session::with_canvas(200, 100, 12);
        s.set_viewport(200.0, 100.0, 1.0, 0.0, 0.0, 0.0, 0.0);
        s.fit();
        s.tap_tool(Tool::Fill);
        assert!(!s.tool_state().can_undo);
        tap(&s, 100.0, 50.0);
        assert!(s.tool_state().can_undo);
        assert!(!s.timeline().rows[0].cells[0].clear);
        assert!(s.undo());
        assert!(s.timeline().rows[0].cells[0].clear);
        assert!(!s.tool_state().can_undo);
    }
}
