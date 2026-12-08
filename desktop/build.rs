//! The desktop app's version is the Android app's (tooncraft.version in android/gradle.properties,
//! the one number a release is tagged with), given to the code as TOONCRAFT_VERSION. The Windows
//! .exe carries it with the app's name and icon, for Explorer, the task bar and shortcuts.

const PROPERTIES: &str = "../android/gradle.properties";
/// The app's icon at every size Windows shows (drawn by tools/app-icon/make_icon.py).
const ICON: &str = "../assets/app-icon/tooncraft.ico";

fn main() {
    println!("cargo:rerun-if-changed={PROPERTIES}");
    println!("cargo:rerun-if-changed={ICON}");
    let version = std::fs::read_to_string(PROPERTIES)
        .ok()
        .and_then(|text| text.lines().find_map(|l| l.trim().strip_prefix("tooncraft.version=").map(str::to_owned)))
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| std::env::var("CARGO_PKG_VERSION").unwrap_or_default());
    println!("cargo:rustc-env=TOONCRAFT_VERSION={version}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // the numbers Windows compares (1.2.3 of 1.2.3-beta), each in 16 bits
        let numbers = version.split(['-', '+']).next().unwrap_or_default();
        let packed = numbers
            .split('.')
            .take(3)
            .chain(std::iter::repeat("0"))
            .take(4)
            .fold(0u64, |packed, part| (packed << 16) | part.parse::<u64>().unwrap_or(0).min(0xFFFF));
        let mut resource = winresource::WindowsResource::new();
        resource
            .set("ProductName", "ToonCraft")
            .set("FileDescription", "ToonCraft")
            .set("ProductVersion", &version)
            .set("FileVersion", &version)
            .set_version_info(winresource::VersionInfo::PRODUCTVERSION, packed)
            .set_version_info(winresource::VersionInfo::FILEVERSION, packed);
        // the resource compiler runs in another folder: the icon's whole path, in the system's form
        let manifest = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
        match manifest.parent().map(|root| root.join("assets").join("app-icon").join("tooncraft.ico")) {
            Some(icon) if icon.is_file() => {
                resource.set_icon(&icon.to_string_lossy());
            }
            _ => println!("cargo:warning=no app icon at {ICON}: run tools/app-icon/make_icon.py"),
        }
        if let Err(e) = resource.compile() {
            println!("cargo:warning=the app's version and icon weren't put in the .exe: {e}");
        }
    }
}
