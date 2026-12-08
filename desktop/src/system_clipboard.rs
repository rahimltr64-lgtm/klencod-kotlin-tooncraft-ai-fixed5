//! Pictures copied in other apps: the system's clipboard looked at as the window comes to the
//! front (the core told whether it holds a picture, and which copy), and the picture read in when
//! a Paste asks for it. The app never puts pictures on the system's clipboard itself.

use tooncraft_core::Session;

/// A picture on the system's clipboard, straight RGBA: its width, height and pixels.
type Picture = (u32, u32, Vec<u8>);

fn read() -> Option<Picture> {
    let mut clipboard = arboard::Clipboard::new().ok()?;
    let image = clipboard.get_image().ok()?;
    let (w, h) = (u32::try_from(image.width).ok()?, u32::try_from(image.height).ok()?);
    Some((w, h, image.bytes.into_owned()))
}

/// What tells one copy from the next: its size and a hash of its pixels (FNV-1a over a sample).
pub fn stamp((w, h, px): &Picture) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64 ^ (u64::from(*w) << 32 | u64::from(*h));
    let step = (px.len() / 4096).max(1);
    for b in px.iter().step_by(step) {
        hash = (hash ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// The window came to the front: the core hears whether the clipboard holds a picture.
pub fn look(session: &Session) {
    session.note_system_picture(read().as_ref().map(stamp));
}

/// A Paste asked for the clipboard's picture: read in and pasted.
pub fn paste_if_asked(session: &Session) {
    if !session.take_system_paste() {
        return;
    }
    if let Some((w, h, px)) = read() {
        session.paste_picture_rgba(w, h, px);
    } else {
        // gone since: Paste looks at what was copied here
        session.note_system_picture(None);
        session.paste();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_is_told_from_the_next_by_its_stamp() {
        let a = (2, 1, vec![255, 0, 0, 255, 0, 0, 255, 255]);
        let b = (2, 1, vec![255, 0, 0, 255, 0, 255, 0, 255]);
        let c = (1, 2, a.2.clone());
        assert_eq!(stamp(&a), stamp(&a.clone()));
        assert_ne!(stamp(&a), stamp(&b));
        assert_ne!(stamp(&a), stamp(&c), "the same pixels another shape");
    }
}
