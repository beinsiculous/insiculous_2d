#!/usr/bin/env bash
# The no-physics gate: engine_core must keep compiling, and stay clippy-clean,
# with its default features off. The workspace gates never build that
# configuration, so a broken `cfg(not(feature = "physics"))` arm slips past
# `cargo check --workspace` until someone builds a physics-less game. It was
# green when the arms were written (the Sep 2026 cleanup) and nothing has
# checked it since; this script is the standing check, run on every batch.
#
# Deliberately `-p engine_core` alone: it is the one crate with a physics
# feature, and a workspace-wide --no-default-features would turn off features
# other crates need to build at all.
set -euo pipefail
cd "$(dirname "$0")/.."

echo "==> cargo check -p engine_core --no-default-features --all-targets"
cargo check -p engine_core --no-default-features --all-targets

echo "==> cargo clippy -p engine_core --no-default-features --all-targets -- -D warnings"
cargo clippy -p engine_core --no-default-features --all-targets -- -D warnings

echo "==> testing the optional local player menu"
cargo test -p engine_core --features player-menu --lib players_menu

# NativeActivity compiles C glue, even for cargo check. Keep a desktop
# checkout usable without installing Rust's Android target or an NDK.
android_libraries=$(rustc --print target-libdir --target aarch64-linux-android)
compiler=${CC_aarch64_linux_android:-}
if [[ -z "$compiler" ]]; then
    sdk=${ANDROID_HOME:-"$HOME/Android/sdk"}
    for tools in "$sdk"/ndk/*/toolchains/llvm/prebuilt/*/bin "${ANDROID_NDK_HOME:-$sdk/ndk-bundle}"/toolchains/llvm/prebuilt/*/bin; do
        if [[ -x "$tools/aarch64-linux-android26-clang" ]]; then
            compiler="$tools/aarch64-linux-android26-clang"
        fi
    done
fi
if [[ -d "$android_libraries" && -x "$compiler" ]]; then
    echo "==> checking the Android player menu"
    CC_aarch64_linux_android="$compiler" AR_aarch64_linux_android="${AR_aarch64_linux_android:-$(dirname "$compiler")/llvm-ar}" \
        cargo check --locked -p engine_core --lib --target aarch64-linux-android --features player-menu
else
    echo "Android player menu skipped (needs the aarch64-linux-android target and an Android NDK)"
fi

echo "features gate: clean"
