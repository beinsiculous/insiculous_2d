#!/usr/bin/env bash
# Build a game for the iPhone simulator. Needs a Mac with Xcode and XcodeGen (`brew install xcodegen`).
#
#   scripts/build_ios.sh <game-dir>
#
# Leaves the project in <game-dir>/target/ios, to open in Xcode for a phone of your own, and
# prints the .app the simulator installs. docs/MOBILE.md has the rest.
set -euo pipefail

ENGINE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PAID=""
GAME_ARG=""
while [ $# -gt 0 ]; do
    case "$1" in
        --paid) PAID="--paid"; shift ;;
        -*) sed -n '2,7s/^# \{0,1\}//p' "${BASH_SOURCE[0]}" >&2; exit 2 ;;
        *) [ -z "$GAME_ARG" ] || { sed -n '2,7s/^# \{0,1\}//p' "${BASH_SOURCE[0]}" >&2; exit 2; }; GAME_ARG="$1"; shift ;;
    esac
done
[ -n "$GAME_ARG" ] || { sed -n '2,7s/^# \{0,1\}//p' "${BASH_SOURCE[0]}" >&2; exit 2; }
if [ -n "$PAID" ]; then
    # shellcheck source=lib/check_paid_assets.sh
    . "$ENGINE/scripts/lib/check_paid_assets.sh"
    run_paid_asset_purge_gate "$(cd "$GAME_ARG" && pwd)/assets"
fi
[ "$(uname)" = Darwin ] || { echo "build_ios: Apple's tools run only on a Mac" >&2; exit 1; }
command -v xcodegen >/dev/null || { echo "build_ios: install XcodeGen: brew install xcodegen" >&2; exit 1; }

GAME_DIR="$(cd "$GAME_ARG" && pwd)"
OUTPUT_DIR="$GAME_DIR/target/ios"
APP_LIBRARY="$(sed -n '/^\[package\]/,/^\[/s/^name *= *"\(.*\)"/\1/p' "$GAME_DIR/Cargo.toml" | head -1)"
set -a
# shellcheck source=/dev/null
. "$GAME_DIR/mobile.env"
set +a
export GAME_DIR OUTPUT_DIR APP_LIBRARY

mkdir -p "$OUTPUT_DIR"
xcodegen generate --spec "$ENGINE/mobile/ios/project.yml" --project "$OUTPUT_DIR" --project-root "$OUTPUT_DIR"
xcodebuild -project "$OUTPUT_DIR/Game.xcodeproj" -scheme Game -configuration Debug \
    -sdk iphonesimulator -destination 'generic/platform=iOS Simulator' -derivedDataPath "$OUTPUT_DIR/derived" \
    ARCHS=arm64 CODE_SIGNING_ALLOWED=NO build
app="$OUTPUT_DIR/derived/Build/Products/Debug-iphonesimulator/$APP_LIBRARY.app"
[ -x "$app/$APP_LIBRARY" ] && [ -d "$app/assets" ] || { echo "build_ios: $app is not whole" >&2; exit 1; }
echo "App: $app"
