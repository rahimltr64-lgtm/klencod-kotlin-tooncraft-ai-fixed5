#!/usr/bin/env bash
# The names the Release workflow (.github/workflows/release.yml) gives what it builds, appended to
# the file named (the job's $GITHUB_OUTPUT) as key=value lines:
#
#   stem=     the files' stem: tooncraft-<version> for a release; tooncraft-test-<commit date>-
#             <commit> for a test build
#   version=  the desktop packages' version: <version> for a release; <version>-test.<commit time>
#             for a test build, so each test build's installer and .deb replace the one before
#   tag=      v<version>: a release's tag
#   release=  true for a release, false for a test build
#
# <version> is tooncraft.version in android/gradle.properties, the one place the version comes
# from (the Android app's version name, the desktop app's, the Help card's). A release is
# RELEASE=true: a pushed tag v<version>, which must name the version gradle.properties has, or a
# run by hand with release on, which must be on main. Anything else refuses, so no release goes out
# under a number the app doesn't show.
#
# Usage: packaging/release-name.sh <file>   (the GITHUB_* variables as a workflow run has them)
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT="${1:?usage: release-name.sh <file to append the names to>}"
fail() {
  echo "::error::$1"
  exit 1
}

listed="$(sed -n 's/^tooncraft\.version=//p' "$ROOT/android/gradle.properties" | tr -d '\r' | head -n 1)"
SEMVER='^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-[0-9A-Za-z-]+(\.[0-9A-Za-z-]+)*)?$'
printf '%s' "$listed" | grep -Eq "$SEMVER" ||
  fail "android/gradle.properties says tooncraft.version=$listed, not a version like 1.2.3 or 1.2.3-beta"

if [ "${RELEASE:-false}" = true ]; then
  if [ "${GITHUB_REF_TYPE:-}" = tag ]; then
    tag="${GITHUB_REF_NAME:-}"
    case "$tag" in v*) ;; *) fail "a release's tag starts with v (v$listed), not '$tag'" ;; esac
    [ "${tag#v}" = "$listed" ] ||
      fail "the tag is $tag but android/gradle.properties says tooncraft.version=$listed: set it there (one commit), then tag that commit v<version>"
  else
    [ "${GITHUB_REF:-}" = refs/heads/main ] ||
      fail "a release run by hand is made from main, not ${GITHUB_REF:-an unknown ref}"
    tag="v$listed"
  fi
  {
    echo "stem=tooncraft-$listed"
    echo "version=$listed"
    echo "tag=$tag"
    echo "release=true"
  } >>"$OUT"
  echo "ToonCraft $listed: release $tag"
else
  commit="${GITHUB_SHA:-$(git -C "$ROOT" rev-parse HEAD)}"
  {
    echo "stem=tooncraft-test-$(git -C "$ROOT" log -1 --format=%cs)-${commit::7}"
    echo "version=$listed-test.$(TZ=UTC git -C "$ROOT" log -1 --date=format-local:%Y%m%d%H%M --format=%cd)"
    echo "tag=v$listed"
    echo "release=false"
  } >>"$OUT"
  echo "ToonCraft $listed: test build of ${commit::7}"
fi
