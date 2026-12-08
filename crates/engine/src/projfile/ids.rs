//! What ties a project to its file: the project's UUID, its creation date, the UUID each of its
//! objects had in the file it was read from, and everything else that file held (see `kept`).
//! Objects made since get UUIDs worked out from a random number kept with the project and their
//! own id, so saving twice gives them the same ones.

use std::collections::HashMap;
use std::hash::{BuildHasher, Hasher};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use super::kept::Kept;
use crate::project::Id;

/// What a UUID names: the project's own objects share one id space, a scene's paper and a
/// drawing layer's picture are named after the object they belong to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A scene, row, drawing or drawing layer.
    Object,
    /// A scene's background layer.
    Background,
    /// A drawing layer's picture.
    Texture,
}

#[derive(Clone, Debug)]
pub struct FileIds {
    /// The project's UUID (upper case, hyphenated).
    pub project: String,
    /// When the project was made, as the file writes dates; none for a project never read from a
    /// file.
    pub created: Option<String>,
    /// Mixed into the UUIDs of objects the file didn't have.
    salt: u64,
    /// The UUIDs read, shared between copies of the project (undo steps keep one each).
    read: Arc<HashMap<(Kind, Id), String>>,
    /// What else the file held, shared the same way (never changed once read).
    kept: Arc<Kept>,
}

impl PartialEq for FileIds {
    fn eq(&self, other: &FileIds) -> bool {
        self.project == other.project
            && self.created == other.created
            && self.salt == other.salt
            && self.read == other.read
            && Arc::ptr_eq(&self.kept, &other.kept)
    }
}

impl Default for FileIds {
    fn default() -> FileIds {
        FileIds::new()
    }
}

impl FileIds {
    /// For a new project: a new UUID of its own.
    pub fn new() -> FileIds {
        FileIds {
            project: random_uuid(),
            created: None,
            salt: random_u64(),
            read: Arc::new(HashMap::new()),
            kept: Arc::new(Kept::default()),
        }
    }

    /// For a project read from a file with UUID `project`.
    pub fn read(project: String, created: Option<String>, read: HashMap<(Kind, Id), String>) -> FileIds {
        FileIds { project, created, salt: random_u64(), read: Arc::new(read), kept: Arc::new(Kept::default()) }
    }

    /// With what else the file held.
    pub(crate) fn with_kept(mut self, kept: Kept) -> FileIds {
        self.kept = Arc::new(kept);
        self
    }

    /// What else the file held.
    pub(crate) fn kept(&self) -> &Kept {
        &self.kept
    }

    /// The same, but for the files at `paths` among those kept from the file (see
    /// `projfile::write_cleaned`).
    pub fn without_files(&self, paths: &[String]) -> FileIds {
        let mut out = self.clone();
        if paths.is_empty() {
            return out;
        }
        let mut kept = (*self.kept).clone();
        if let Some(pk) = kept.project.as_mut() {
            for p in paths {
                pk.files.remove(p);
            }
        }
        out.kept = Arc::new(kept);
        out
    }

    /// The UUID of the `kind` of thing belonging to object `id`: the one read, else one worked out.
    pub fn uuid(&self, kind: Kind, id: Id) -> String {
        match self.read.get(&(kind, id)) {
            Some(u) => u.clone(),
            None => self.worked_out(kind, id),
        }
    }

    /// Names object `id` `uuid` in the file from now on (a name the app gives in a form of its own,
    /// as a video's clip's).
    pub fn assign(&mut self, kind: Kind, id: Id, uuid: String) {
        Arc::make_mut(&mut self.read).insert((kind, id), uuid);
    }

    /// A UUID for the `kind` of thing belonging to object `id` worked out afresh, whatever was read.
    pub fn worked_out(&self, kind: Kind, id: Id) -> String {
        let tag = match kind {
            Kind::Object => 1u64,
            Kind::Background => 2,
            Kind::Texture => 3,
        };
        let a = mix(self.salt ^ mix(id.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ tag));
        let b = mix(a ^ self.salt.rotate_left(29) ^ tag.wrapping_mul(0xD1B5_4A32_D192_ED03));
        format_uuid(a, b)
    }
}

/// SplitMix64's finaliser: every input bit moves every output bit.
fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// A random number: the process's randomly keyed hasher over a counter and the clock.
pub fn random_u64() -> u64 {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u64(COUNTER.fetch_add(1, Ordering::Relaxed));
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    h.write_u128(nanos);
    h.write_u32(std::process::id());
    mix(h.finish())
}

/// A new random (version 4) UUID.
pub fn random_uuid() -> String {
    format_uuid(random_u64(), random_u64())
}

/// 128 bits as an upper-case, hyphenated version 4 UUID.
fn format_uuid(hi: u64, lo: u64) -> String {
    let hi = (hi & !0xF000) | 0x4000; // version 4
    let lo = (lo & !(0xC000 << 48)) | (0x8000 << 48); // the RFC variant
    format!(
        "{:08X}-{:04X}-{:04X}-{:04X}-{:012X}",
        hi >> 32,
        (hi >> 16) & 0xFFFF,
        hi & 0xFFFF,
        lo >> 48,
        lo & 0xFFFF_FFFF_FFFF
    )
}

/// Whether `s` is safe as a file name inside the project folder: letters, digits and hyphens.
pub fn is_plain(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// Whether `s` can name a clip: a plain name, or a video's clip's (its video's name, a slash, a
/// plain name of its own).
pub fn is_clip_name(s: &str) -> bool {
    match s.split_once('/') {
        Some((video, own)) => is_plain(video) && is_plain(own),
        None => is_plain(s),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_video_clip_is_named_after_its_video() {
        assert!(is_clip_name("3F2C9A10-7B41-4E0D-9C55-0A1B2C3D4E5F"));
        assert!(is_clip_name("3F2C9A10-7B41/4E0D-9C55"));
        assert!(!is_clip_name("a/b/c"));
        assert!(!is_clip_name("../data"));
        assert!(!is_clip_name("/a"));
    }

    #[test]
    fn uuids_are_version_4_upper_case_and_stable_for_one_project() {
        let ids = FileIds::new();
        let u = ids.uuid(Kind::Object, 7);
        assert_eq!(u.len(), 36);
        assert_eq!(&u[14..15], "4");
        assert!("89AB".contains(&u[19..20]));
        assert_eq!(u, u.to_uppercase());
        assert_eq!(ids.uuid(Kind::Object, 7), u);
        assert_ne!(ids.uuid(Kind::Texture, 7), u);
        assert_ne!(ids.uuid(Kind::Object, 8), u);
        // another project (or this one read again) works out other ones
        assert_ne!(FileIds::new().uuid(Kind::Object, 7), u);
        let read = FileIds::read("P".into(), None, HashMap::from([((Kind::Object, 7), "A-B".to_owned())]));
        assert_eq!(read.uuid(Kind::Object, 7), "A-B");
        assert_ne!(random_uuid(), random_uuid());
    }

    #[test]
    fn only_plain_names_go_into_paths() {
        assert!(is_plain("3F2C9A10-7B41-4E0D-9C55-0A1B2C3D4E5F"));
        assert!(!is_plain("../data"));
        assert!(!is_plain("a/b"));
        assert!(!is_plain(""));
    }
}
