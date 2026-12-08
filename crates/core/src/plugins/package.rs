//! A plugin's file (`docs/plugins.md`): a `.craft-plugin` zip (`.tooncraft-plugin` and
//! `.procraft-plugin` are read the same) holding `manifest.json`, `plugin.wasm` built against
//! `craft@1` (or its older names), and optionally `assets/…`, `README.md`, `LICENSE` and
//! `CHANGELOG.md`. The format is the Craft apps' own: the shared plugin host reads and checks files
//! and kept folders (`craft_plugin_host::package`, its size, entry, path, bomb and module checks,
//! the manifest and the apps a plugin runs in). Kept here: where plugins are kept (a folder by id
//! and version, `files.json` the app writes beside each, so a kept plugin whose files changed on the
//! disk counts as absent), and what ToonCraft asks of a manifest beyond the host (its settings rows
//! as its card takes them).

use std::path::{Path, PathBuf};

pub(crate) use craft_plugin_host::digest::sha256;
use craft_plugin_host::format::App;
pub(crate) use craft_plugin_host::manifest::Manifest;
pub(crate) use craft_plugin_host::package::{
    DATA, FILES, KEPT_BESIDE, MANIFEST, MODULE, MOST_FILE, MOST_MANIFEST, Package, Refusal, STORAGE, read_capped,
};
pub(crate) use craft_plugin_host::text::{safe_path, shows_plainly, valid_id, valid_version, version_is_older};

/// Another app's older plugin manifest: a file holding it is for that app.
const OTHER_MANIFEST: &str = "craft-extension.json";
/// The app plugins are told they run in (`app.info`), as their manifests' `apps` name it.
pub(crate) const APP_ID: &str = "tooncraft";
/// The newest plugin interface this app gives: `craft@1`. Every older one stays.
pub(crate) const API: u32 = craft_plugin_host::abi::API;
/// The app's version, which a plugin's `apps.tooncraft` (or `minAppVersion`) is held to.
pub(crate) const APP_VERSION: &str = env!("TOONCRAFT_VERSION");

/// This app, as the plugin host knows it.
pub(crate) fn app() -> App {
    App::new(APP_ID, "ToonCraft", APP_VERSION)
}

/// What the import screen says of `refusal`.
pub(crate) fn refusal_text(refusal: Refusal) -> String {
    refusal.text(&app())
}

/// A setting's or a menu item's key: one plain word.
pub(crate) fn valid_key(key: &str) -> bool {
    let mut bytes = key.bytes();
    key.len() <= 32
        && bytes.next().is_some_and(|b| b.is_ascii_lowercase())
        && bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

// ---- the file

/// `bytes` as a plugin file: every entry checked for what it claims (sizes, paths, how far it
/// shrinks), its manifest read, the apps it runs in asked and its module checked; nothing run.
pub(crate) fn read_package(bytes: &[u8]) -> Result<Package, Refusal> {
    let zip = craft_plugin_host::package::open(bytes, &[OTHER_MANIFEST])?;
    if zip.size(MANIFEST).is_none() {
        let theirs = zip.names().any(|n| n == OTHER_MANIFEST);
        return Err(if theirs { Refusal::OtherApp } else { Refusal::NotAPlugin });
    }
    let package = craft_plugin_host::package::read(&zip, &app(), &[OTHER_MANIFEST])?;
    settings_hold_up(&package.manifest)?;
    super::card::read(&package.text).ok_or(Refusal::Described)?;
    Ok(package)
}

/// `text` as a manifest of a plugin with `files`, as the host reads one for this app.
#[cfg(test)]
pub(crate) fn read_manifest(text: &[u8], files: Vec<craft_plugin_host::digest::Listed>) -> Result<Manifest, Refusal> {
    craft_plugin_host::manifest::read(text, files, &app())
}

/// Whether `manifest`'s settings rows are rows its card takes (as `ui.settings` would).
fn settings_hold_up(manifest: &Manifest) -> Result<(), Refusal> {
    let read = super::api::read_settings(&manifest.settings, &manifest.id, &serde_json::Map::new());
    read.map(|_| ()).map_err(|_| Refusal::Described)
}

/// What a plugin file at `path` holds, read if it is a plain file of a size worth reading: a pipe
/// would block for ever, a device has no end.
pub(crate) fn read_plugin_file(path: &Path) -> Option<Vec<u8>> {
    use std::io::Read;
    if !std::fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path).ok()?.take(MOST_FILE as u64 + 1).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

// ---- kept on the disk

/// `bytes` written to `path` whole: beside it first, then moved into place, its folder made.
pub(crate) fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    crate::write_whole(path, bytes)
}

/// How the plugin host writes the plugin folder's notes (Restricted mode, safe mode's): whole, as
/// the app writes its own files.
pub(crate) struct ToonStorage;

impl craft_plugin_host::app::Storage for ToonStorage {
    fn write_whole(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        write_whole(path, bytes)
    }
}

/// The plugin `package` kept in `store` (`<store>/<id>/<version>/`): written beside its place and
/// moved in whole, its older versions let go of, what it keeps beside them left as it is. False if
/// it couldn't be.
pub(crate) fn keep(store: &Path, package: &Package) -> bool {
    let m = &package.manifest;
    let home = store.join(&m.id);
    let fresh = home.join(format!(".{}.incoming", m.version));
    let _ = std::fs::remove_dir_all(&fresh);
    let written = (|| -> std::io::Result<()> {
        std::fs::create_dir_all(&fresh)?;
        for (path, data) in &package.files {
            let to = fresh.join(path);
            if let Some(folder) = to.parent() {
                std::fs::create_dir_all(folder)?;
            }
            std::fs::write(&to, data)?;
        }
        std::fs::write(fresh.join(MANIFEST), &package.text)?;
        std::fs::write(fresh.join(FILES), craft_plugin_host::package::files_list(&m.files))?;
        let place = home.join(&m.version);
        let _ = std::fs::remove_dir_all(&place);
        std::fs::rename(&fresh, &place)
    })();
    if let Err(e) = written {
        log::warn!("a plugin couldn't be kept: {}: {e}", m.id);
        let _ = std::fs::remove_dir_all(&fresh);
        return false;
    }
    // the other versions go (and the looks its brush engines gave); what it keeps beside them
    // stays (its files, settings, the folders granted to it and their notes)
    if let Ok(entries) = std::fs::read_dir(&home) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name != m.version && !KEPT_BESIDE.contains(&name.as_str()) && !name.starts_with('.') {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }
    true
}

/// Plugin `id` gone from `store`, with everything it kept. False if some of it stayed.
pub(crate) fn forget(store: &Path, id: &str) -> bool {
    if !valid_id(id) {
        return false;
    }
    let home = store.join(id);
    match std::fs::remove_dir_all(&home) {
        Ok(()) => true,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => true,
        Err(e) => {
            log::warn!("a plugin couldn't be removed: {id}: {e}");
            false
        }
    }
}

/// The paths of the files under `folder`, `prefix` before each.
fn paths_under(folder: &Path, prefix: &str, found: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_dir() {
            paths_under(&entry.path(), &format!("{prefix}{name}/"), found);
        } else {
            found.push(format!("{prefix}{name}"));
        }
        if found.len() > craft_plugin_host::package::MOST_ENTRIES + 2 {
            return;
        }
    }
}

/// The plugin kept in `folder`, if all of it is as the list written as it was kept says, it is `id`
/// at `version`, and it runs in this app.
pub(crate) fn read_folder(folder: &Path, id: &str, version: &str) -> Option<Manifest> {
    let mut found = Vec::new();
    paths_under(folder, "", &mut found);
    let kept = craft_plugin_host::package::read_folder(folder, id, version, &found, &app())?;
    settings_hold_up(&kept.manifest).ok()?;
    super::card::read(&kept.text)?;
    Some(kept.manifest)
}

/// Every plugin kept in `store` that holds up, the newest of each, by id. What was left half done
/// goes; a folder that doesn't hold up is passed over and left, in case the fault is ours.
pub(crate) fn read_all(store: &Path) -> Vec<Manifest> {
    let mut kept = Vec::new();
    let Ok(entries) = std::fs::read_dir(store) else { return kept };
    for entry in entries.flatten() {
        let Some(id) = entry.file_name().to_str().map(str::to_owned) else { continue };
        if !valid_id(&id) || !entry.file_type().is_ok_and(|k| k.is_dir()) {
            continue;
        }
        let mut newest: Option<Manifest> = None;
        let Ok(versions) = std::fs::read_dir(entry.path()) else { continue };
        for version in versions.flatten() {
            let name = version.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                let _ = std::fs::remove_dir_all(version.path());
                continue;
            }
            if KEPT_BESIDE.contains(&name.as_str()) || !valid_version(&name) {
                continue;
            }
            match read_folder(&version.path(), &id, &name) {
                Some(m) if newest.as_ref().is_none_or(|n| version_is_older(&n.version, &m.version)) => newest = Some(m),
                Some(_) => {}
                None => log::warn!("a kept plugin doesn't hold up: {id} {name}"),
            }
        }
        kept.extend(newest);
    }
    kept.sort_by(|a, b| a.id.cmp(&b.id));
    kept
}

/// The card plugin `id` at `version` kept in `store` carries (its manifest's actions, brush
/// engines and folder controls); an empty one if it can't be read.
pub(crate) fn read_card(store: &Path, id: &str, version: &str) -> super::card::Card {
    let text = read_capped(&version_folder(store, id, version).join(MANIFEST), MOST_MANIFEST);
    text.and_then(|t| super::card::read(&t)).unwrap_or_default()
}

/// The folder plugin `id` at `version` is kept in.
pub(crate) fn version_folder(store: &Path, id: &str, version: &str) -> PathBuf {
    store.join(id).join(version)
}

/// The module of plugin `id` at `version` kept in `store`, if all of it holds up as it did.
pub(crate) fn read_code(store: &Path, id: &str, version: &str) -> Option<Vec<u8>> {
    let folder = version_folder(store, id, version);
    let manifest = read_folder(&folder, id, version)?;
    let listed = manifest.files.iter().find(|f| f.path == MODULE)?;
    let data = read_capped(&folder.join(MODULE), listed.size)?;
    (sha256(&data) == listed.sha256).then_some(data)
}

/// File `path` of plugin `id` at `version`'s `assets/`, if it is one it was kept with.
pub(crate) fn read_asset(store: &Path, id: &str, version: &str, path: &str) -> Option<Vec<u8>> {
    if !safe_path(path) {
        return None;
    }
    let full = format!("assets/{path}");
    let folder = version_folder(store, id, version);
    let list = read_capped(&folder.join(FILES), MOST_MANIFEST)?;
    let listed: serde_json::Value = serde_json::from_slice(&list).ok()?;
    let item = listed.as_array()?.iter().find(|i| i.get("path").and_then(serde_json::Value::as_str) == Some(&full))?;
    let size = usize::try_from(item.get("size")?.as_u64()?).ok()?;
    let sha = item.get("sha256")?.as_str()?;
    let data = read_capped(&folder.join(&full), size)?;
    (sha256(&data) == sha).then_some(data)
}
