//! PSDs taken in: Settings' Import › PSD as the reader's options, embedded pictures read for smart
//! objects, and what is told of a PSD that can't be taken or had to be taken differently.

use tooncraft_engine::psdfile::PsdError;
use tooncraft_engine::psdfile::build::PsdOptions;

use crate::Session;
use crate::settings::{Pref, Prefs};

/// The endings of PSD files' names (the large form too).
pub const PSD_ENDINGS: [&str; 2] = ["psd", "psb"];

/// Told when Single Image was asked for and the file has no flattened picture.
pub const NO_FLATTENED_PICTURE: &str = "This PSD has no flattened picture, so its layers were imported one by one.";

/// Whether a file named `name` holding `bytes` is a PSD: by its ending, or by how it starts.
pub fn is_psd(name: &str, bytes: &[u8]) -> bool {
    let ending = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    PSD_ENDINGS.contains(&ending.as_str()) || bytes.starts_with(b"8BPS")
}

/// Settings' Import › PSD as the reader takes them.
pub(crate) fn options(prefs: &Prefs) -> PsdOptions {
    PsdOptions {
        single_image: prefs.index(Pref::PsdMode) == 1,
        clip: prefs.index(Pref::PsdLimit) == 1,
        locked_states: prefs.on(Pref::PsdLocked),
        text_as_pixels: prefs.on(Pref::PsdTextAsPixels),
    }
}

/// An embedded picture that isn't a PSD (a smart object's PNG, JPEG…): its size and straight RGBA,
/// its first frame.
pub(crate) fn picture(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let p = crate::library_import::decode_picture(bytes).ok()?;
    let (rgba, _) = p.frames.into_iter().next()?;
    Some((p.width, p.height, rgba))
}

/// Why a PSD couldn't be taken, in the words the app tells it with.
pub(crate) fn reason(e: &PsdError) -> String {
    match e {
        PsdError::Damaged(_) => "the file is damaged, or isn't a PSD the app reads".to_owned(),
        PsdError::ChannelCount(n) => format!("it has {n} channels; only PSDs of 3 or 4 can be imported"),
        PsdError::BitDepth(n) => format!("its {n}-bit channels can't be read"),
        PsdError::ColourMode(_) => "only RGB PSDs can be imported".to_owned(),
        PsdError::Compression(_) => "its pictures are packed in a way that can't be read".to_owned(),
        PsdError::Cancelled => "the import was called off".to_owned(),
    }
}

impl Session {
    /// Settings' Import › PSD as the reader takes them.
    pub(crate) fn psd_options(&self) -> PsdOptions {
        self.with(|st| options(&st.prefs))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn psds_are_known_by_ending_or_signature_and_settings_become_options() {
        assert!(is_psd("Art.PSD", b"") && is_psd("big.psb", b"") && is_psd("noname", b"8BPS\0\x01"));
        assert!(!is_psd("a.png", b"\x89PNG"));
        let mut prefs = Prefs::default();
        assert_eq!(options(&prefs), PsdOptions::default());
        for p in [Pref::PsdMode, Pref::PsdLimit, Pref::PsdLocked, Pref::PsdTextAsPixels] {
            assert!(prefs.set(p, 1.0));
        }
        assert_eq!(
            options(&prefs),
            PsdOptions { single_image: true, clip: true, locked_states: true, text_as_pixels: true }
        );
        assert_eq!(reason(&PsdError::ChannelCount(5)), "it has 5 channels; only PSDs of 3 or 4 can be imported");
    }
}
