#!/usr/bin/env bash
# Build a game's debug APK, signed with a key made on this machine and good for nothing else.
#
#   scripts/build_android.sh <game-dir> [--abi arm64-v8a|x86_64]...
#
# Phones are arm64-v8a and this machine's emulator is x86_64; without --abi the APK holds both.
# The game needs a mobile.env and an `android_main` (docs/MOBILE.md). No Gradle and no Java code:
# the activity is Android's own NativeActivity, so the SDK's packaging tools are all it takes.
#
# ANDROID_HOME (default ~/Android/sdk) needs build-tools, a platform and an NDK; JAVA_HOME (default
# ~/Android/jdk) a JDK. docs/MOBILE.md says how to install them without root.
set -euo pipefail

ENGINE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export ANDROID_HOME="${ANDROID_HOME:-$HOME/Android/sdk}"
export JAVA_HOME="${JAVA_HOME:-$HOME/Android/jdk}"
export PATH="$JAVA_HOME/bin:$PATH"
# AAudio, which the sound goes through, begins at 26. From 35 on a window is drawn under the
# system's bars and the notch, which the engine's insets do not measure yet.
MIN_SDK=26
TARGET_SDK=34

usage() { sed -n '2,13s/^# \{0,1\}//p' "${BASH_SOURCE[0]}" >&2; exit 2; }
fail() { echo "build_android: $*" >&2; exit 1; }
newest() { find "$1" -mindepth 1 -maxdepth 1 -name "$2" 2>/dev/null | sort -V | tail -1; }

game=""
paid=""
abis=()
while [ $# -gt 0 ]; do
    case "$1" in
        --abi) [ $# -ge 2 ] || usage; abis+=("$2"); shift 2 ;;
        --paid) paid="--paid"; shift ;;
        -*) usage ;;
        *) [ -z "$game" ] || usage; game="$1"; shift ;;
    esac
done
[ -n "$game" ] || usage
game="$(cd "$game" && pwd)"
[ "${#abis[@]}" -gt 0 ] || abis=(arm64-v8a x86_64)

[ -f "$game/mobile.env" ] || fail "$game has no mobile.env"
# shellcheck source=/dev/null
. "$game/mobile.env"
for name in APP_ID APP_NAME APP_VERSION APP_BUILD APP_ICON; do
    [ -n "${!name:-}" ] || fail "$game/mobile.env sets no $name"
done
library="$(sed -n '/^\[package\]/,/^\[/s/^name *= *"\(.*\)"/\1/p' "$game/Cargo.toml" | head -1)"

tools="$(newest "$ANDROID_HOME/build-tools" '*')"
platform="$(newest "$ANDROID_HOME/platforms" 'android-*')"
ndk="$(newest "$ANDROID_HOME/ndk" '*')"
[ -x "$tools/aapt2" ] || fail "no build-tools in $ANDROID_HOME (docs/MOBILE.md, Setup)"
[ -f "$platform/android.jar" ] || fail "no platform in $ANDROID_HOME (docs/MOBILE.md, Setup)"
[ -d "$ndk" ] || fail "no NDK in $ANDROID_HOME (docs/MOBILE.md, Setup)"
clang="$(newest "$ndk/toolchains/llvm/prebuilt" '*')/bin"

out="$game/target/android"
stage="$out/stage"
rm -rf "$stage"
mkdir -p "$stage/assets" "$stage/res/drawable"

for abi in "${abis[@]}"; do
    case "$abi" in
        arm64-v8a) target=aarch64-linux-android ;;
        x86_64) target=x86_64-linux-android ;;
        *) fail "no ABI $abi: arm64-v8a or x86_64" ;;
    esac
    variable="$(tr 'a-z-' 'A-Z_' <<< "$target")"
    compiler="$clang/$target$MIN_SDK-clang"
    echo "== $library for $abi"
    # From Android 15 a phone may load libraries in pages of 16 KiB.
    env "CARGO_TARGET_${variable}_LINKER=$compiler" \
        "CARGO_TARGET_${variable}_RUSTFLAGS=-C link-arg=-Wl,-z,max-page-size=16384" \
        "CC_${target//-/_}=$compiler" "AR_${target//-/_}=$clang/llvm-ar" \
        cargo rustc --manifest-path "$game/Cargo.toml" --release --lib --crate-type cdylib --target "$target"
    mkdir -p "$stage/lib/$abi"
    "$clang/llvm-strip" -o "$stage/lib/$abi/lib$library.so" "$game/target/$target/release/lib$library.so"
    symbols="$("$clang/llvm-nm" -D --defined-only "$stage/lib/$abi/lib$library.so")"
    grep -q ' ANativeActivity_onCreate$' <<< "$symbols" || fail "lib$library.so has no activity to start"
    if "$clang/llvm-readelf" -d "$stage/lib/$abi/lib$library.so" | grep -q 'libc++_shared'; then
        fail "lib$library.so needs libc++_shared.so, which the APK does not hold"
    fi
done

# The assets, and the list the engine unpacks them by (engine_core's native/asset_bundle.rs). Its
# first line names the contents, so another build's copy on the phone is never taken for this one.
cp -R "$game/assets/." "$stage/assets/"
if [ -n "$paid" ]; then
    # shellcheck source=lib/check_paid_assets.sh
    . "$ENGINE/scripts/lib/check_paid_assets.sh"
    run_paid_asset_purge_gate "$stage/assets"
fi
(
    cd "$stage/assets"
    find . -type f -printf '%s %P\n' | LC_ALL=C sort -k2 > "$stage/files"
    digest="$(find . -type f -print0 | LC_ALL=C sort -z | xargs -0 sha256sum | sha256sum | cut -c1-32)"
    { echo "$digest"; cat "$stage/files"; } > assets.list
)

cp "$game/assets/$APP_ICON" "$stage/res/drawable/icon.png"
sed -e "s|@APP_ID@|$APP_ID|" -e "s|@APP_NAME@|$APP_NAME|" -e "s|@APP_VERSION@|$APP_VERSION|" \
    -e "s|@APP_BUILD@|$APP_BUILD|" -e "s|@LIBRARY@|$library|" \
    -e "s|@MIN_SDK@|$MIN_SDK|" -e "s|@TARGET_SDK@|$TARGET_SDK|" \
    "$ENGINE/mobile/android/AndroidManifest.xml.in" > "$stage/AndroidManifest.xml"
"$tools/aapt2" compile --dir "$stage/res" -o "$stage/res.zip"
"$tools/aapt2" link -o "$stage/unaligned.apk" --manifest "$stage/AndroidManifest.xml" \
    -I "$platform/android.jar" -A "$stage/assets" "$stage/res.zip"
# Stored, not deflated: Android maps the library straight out of the APK.
(cd "$stage" && zip -q -0 -r unaligned.apk lib)

key="$out/debug.keystore"
if [ ! -f "$key" ]; then
    keytool -genkeypair -keystore "$key" -storepass android -keypass android -alias debug \
        -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=Local debug build" >/dev/null 2>&1
fi
apk="$out/$library-debug.apk"
"$tools/zipalign" -f -P 16 4 "$stage/unaligned.apk" "$stage/aligned.apk"
"$tools/apksigner" sign --ks "$key" --ks-pass pass:android --key-pass pass:android --out "$apk" "$stage/aligned.apk"
"$tools/apksigner" verify "$apk"
echo "APK: $apk ($(du -h "$apk" | cut -f1))"
