//! The app's version, the one number a release is tagged with (tooncraft.version in
//! android/gradle.properties: the Android app's version name, the desktop app's and its packages'),
//! given to the core's code as TOONCRAFT_VERSION, so the Help card and the log say the version
//! the app was released as. The crates' own version in Cargo.toml isn't the app's.

use std::path::Path;

fn main() {
    let properties = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../android/gradle.properties");
    println!("cargo:rerun-if-changed={}", properties.display());
    let version = std::fs::read_to_string(&properties)
        .ok()
        .and_then(|text| text.lines().find_map(|l| l.trim().strip_prefix("tooncraft.version=").map(str::to_owned)))
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| std::env::var("CARGO_PKG_VERSION").unwrap_or_default());
    println!("cargo:rustc-env=TOONCRAFT_VERSION={version}");
}
