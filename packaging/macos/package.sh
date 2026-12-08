#!/usr/bin/env bash
# Packages the desktop app for macOS into $DIST (default dist/):
#
#   <name>-macos-universal.dmg   ToonCraft.app for Apple silicon and Intel Macs (macOS 11+), beside
#                                a link to Applications to drag it onto
#
# Usage: packaging/macos/package.sh [--skip-build]
#
# NAME is the file's stem (default tooncraft-<version>); VERSION the release's (default
# tooncraft.version in android/gradle.properties). The app's own version is its numbers alone (a
# beta's suffix left out, as the MSI's), its build number BUILD (default the commits counted, as
# the Android version code counts them). Runs on a Mac with Xcode's command line tools (lipo,
# codesign, hdiutil), Rust with the aarch64-apple-darwin and x86_64-apple-darwin targets, and
# python3 (the icon, from assets/app-icon/tooncraft-1024.png).
#
# Signing: ad hoc by default, which a Mac runs once the user allows it (System Settings › Privacy &
# Security › Open Anyway). APPLE_SIGN_IDENTITY names a "Developer ID Application" identity in the
# keychain to sign with instead (signing.sh --setup sets it on CI); with APPLE_API_KEY_PATH (an App
# Store Connect API key, .p8), APPLE_API_KEY_ID and APPLE_API_ISSUER_ID as well, the DMG is
# notarized and its ticket stapled.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
HERE="$ROOT/packaging/macos"
SKIP_BUILD=0
while [ $# -gt 0 ]; do
  case "$1" in
    --skip-build) SKIP_BUILD=1; shift ;;
    -h | --help) sed -n '2,20p' "$0"; exit 0 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done
VERSION="${VERSION:-$(sed -n 's/^tooncraft\.version=//p' "$ROOT/android/gradle.properties" | tr -d '\r')}"
[ -n "$VERSION" ] || { echo "no version: set VERSION or tooncraft.version in android/gradle.properties" >&2; exit 2; }
NAME="${NAME:-tooncraft-$VERSION}"
# the bundle's own version is numbers only
SHORT="${VERSION%%-*}"
BUILD="${BUILD:-$(git -C "$ROOT" rev-list --count HEAD 2>/dev/null || echo "$SHORT")}"
DIST="$(mkdir -p "${DIST:-$ROOT/dist}" && cd "${DIST:-$ROOT/dist}" && pwd)"
TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
TARGETS="aarch64-apple-darwin x86_64-apple-darwin"
DMG="$DIST/$NAME-macos-universal.dmg"
echo "==> ToonCraft $VERSION ($SHORT, build $BUILD) for macOS, universal: $DMG"

# the oldest macOS the app runs on, as Info.plist says
export MACOSX_DEPLOYMENT_TARGET=11.0
if [ "$SKIP_BUILD" = 0 ]; then
  for target in $TARGETS; do
    (cd "$ROOT" && cargo build --release --locked -p tooncraft-desktop --target "$target")
  done
fi

# ---- ToonCraft.app -------------------------------------------------------------------------------
WORK="$TARGET_DIR/macos-package"
APP="$WORK/ToonCraft.app"
rm -rf "$WORK"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
slices=()
for target in $TARGETS; do slices+=("$TARGET_DIR/$target/release/tooncraft"); done
# one binary for both kinds of Mac
lipo -create -output "$APP/Contents/MacOS/tooncraft" "${slices[@]}"
strip -x "$APP/Contents/MacOS/tooncraft"
lipo -info "$APP/Contents/MacOS/tooncraft"
sed -e "s|@VERSION@|$SHORT|g" -e "s|@BUILD@|$BUILD|g" "$HERE/Info.plist" >"$APP/Contents/Info.plist"
plutil -lint "$APP/Contents/Info.plist"
printf 'APPL????' >"$APP/Contents/PkgInfo"
python3 "$HERE/icns.py" "$ROOT/assets/app-icon/tooncraft-1024.png" "$APP/Contents/Resources/tooncraft.icns"
for f in LICENSE-MIT LICENSE-APACHE NOTICE ATTRIBUTION.md; do
  cp "$ROOT/$f" "$APP/Contents/Resources/$f"
done

# ---- signing -------------------------------------------------------------------------------------
if [ -n "${APPLE_SIGN_IDENTITY:-}" ]; then
  # the hardened runtime and a timestamp, as notarization wants; it asks to reach the microphone
  # (sound recording) and to compile plugins' code as it runs
  codesign --force --options runtime --timestamp --entitlements "$HERE/entitlements.plist" \
    --sign "$APPLE_SIGN_IDENTITY" "$APP"
else
  # ad hoc: an Apple silicon Mac runs nothing unsigned
  codesign --force --sign - "$APP"
fi
codesign --verify --strict --verbose=2 "$APP"

# ---- .dmg ----------------------------------------------------------------------------------------
STAGE="$WORK/dmg"
mkdir -p "$STAGE"
ditto "$APP" "$STAGE/ToonCraft.app"
ln -s /Applications "$STAGE/Applications"
rm -f "$DMG"
# hdiutil's own guess at the image's size can fall short of a large app (no space left on the
# device while copying), so it is given one: the stage's size and a fifth more, plus 20 MB
STAGE_MB=$(du -sm "$STAGE" | cut -f1)
DMG_MB=$((STAGE_MB + STAGE_MB / 5 + 20))
# hdiutil now and then finds its disk busy: tried again
for try in 1 2 3; do
  if hdiutil create -size "${DMG_MB}m" -volname ToonCraft -srcfolder "$STAGE" -ov -format UDZO "$DMG"; then break; fi
  [ "$try" = 3 ] && { echo "error: hdiutil failed" >&2; exit 1; }
  sleep 5
done
if [ -n "${APPLE_SIGN_IDENTITY:-}" ]; then
  codesign --force --timestamp --sign "$APPLE_SIGN_IDENTITY" "$DMG"
fi

# ---- notarization --------------------------------------------------------------------------------
if [ -n "${APPLE_SIGN_IDENTITY:-}" ] && [ -n "${APPLE_API_KEY_PATH:-}" ]; then
  : "${APPLE_API_KEY_ID:?set APPLE_API_KEY_ID with APPLE_API_KEY_PATH}"
  : "${APPLE_API_ISSUER_ID:?set APPLE_API_ISSUER_ID with APPLE_API_KEY_PATH}"
  xcrun notarytool submit "$DMG" --key "$APPLE_API_KEY_PATH" --key-id "$APPLE_API_KEY_ID" \
    --issuer "$APPLE_API_ISSUER_ID" --wait
  xcrun stapler staple "$DMG"
  xcrun stapler validate "$DMG"
  spctl --assess --type open --context context:primary-signature --verbose=2 "$DMG"
fi

echo "wrote $DMG"
echo "==> done"
ls -l "$DIST"
