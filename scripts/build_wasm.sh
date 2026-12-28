#!/usr/bin/env bash
# Build a game's or the playground's web (wasm) bundle in the site's drop-in layout.
#
# A game builds under two kinds: `games`, the plain game the site plays at
# /games/<slug>/, and `editor`, the same game compiled with --features editor so
# it runs inside the scene editor at /playground/<slug>/. The kind names the
# layout and turns the feature on together — a separate --features flag would let
# the two disagree and sync an editor bundle over a deployed game.
#
# For a game, also runs a host build of it to export its achievements manifest (the
# playground has no binary and registers no achievements, so that step is games-only)
# (requires pkg-config, libasound2-dev and libudev-dev for alsa and libudev).
#
# Bundles check pinned sprites against deion_assets before compilation and after
# copying them. Local builds can run without that private clone. Site sync requires it.
#
# Usage: scripts/build_wasm.sh <crate_dir> <slug> [--kind games|playground|editor] [--project <slug>=<title>=<dir>]... [--migration <target>=<source>=<title>=<fresh>]... [--version vN] [--serve] [--sync <site_public_dir>]
#   crate_dir  path to the crate (e.g. ../games/pong or crates/playground)
#   slug       the site slug — for a game it names the output dir
#              dist/games/<slug>/<version>/ or dist/playground/<slug>/<version>/;
#              for the playground it names the bundle in messages only (the
#              output dir has no slug segment)
#   --kind     games (default), playground or editor
#   --project  playground only, repeatable: <slug>=<title>=<dir>. <dir>/assets
#              (relative to the caller's cwd) is copied to
#              assets/projects/<slug>/assets/ and listed in assets/projects.json
#              with a content hash. At least one is required.
#   --migration playground only, repeatable: <target>=<source>=<title>=<fresh>.
#              `target` is a stored-only project, `source` and `fresh` must be
#              declared --project entries. Every descriptor is validated before
#              compilation; the bundle carries assets/migrations.json listing the
#              source's sorted-first entry scene and complete sorted file list.
#   --version  bundle version dir, default v1. The version is a FOUR-place
#              contract for a game (its src/web_entry.rs ASSET_BASE, this
#              script's output dir, the site's <slug>.md wasm: path, the
#              deployed public/games/<slug>/<version>/ dir), a FOUR-place one
#              for the editor bundle (the entry's EDITOR_ASSET_BASE, this
#              script's output dir, the site's <slug>.md editor: path, the
#              deployed public/playground/<slug>/<version>/ dir — independent
#              of the game's own version) and a FIVE-place one for the
#              playground (ASSET_BASE, BUNDLE_VERSION, the output dir,
#              projects.json's bundle_version, the deployed
#              public/playground/<version>/ dir); this script hard-fails if
#              the crate's constants disagree, so drift is loud.
#   --serve    serve dist/ on http://127.0.0.1:8080 after building
#   --sync     also copy the bundle into <site_public_dir>/games/<slug>/<version>,
#              <site_public_dir>/playground/<slug>/<version> or
#              <site_public_dir>/playground/<version> (e.g.
#              ../insiculous_web/public). A target that already holds files
#              refuses unless --force is passed — remember the site rule: a
#              version dir is immutable once DEPLOYED, so overwriting one is
#              either a pre-deploy re-sync (--force, deliberately) or a
#              mistake the refusal catches before a live bundle is replaced.
#   --force    allow --sync to overwrite a non-empty target
#   --paid     run the paid-release AI-asset purge gate against the staged
#              assets before syncing (free web builds skip it by design)
#
# Output (mirrors production URLs so the hardcoded asset base works both
# locally and deployed):
#   games:      <crate_dir>/dist/games/<slug>/<version>/{game.js, game_bg.wasm, achievements.json, wardrobe.json and wardrobe/ when it has them, assets/...}
#               <crate_dir>/dist/games/<slug>/index.html   (local test page — NOT deployed)
#   editor:     <crate_dir>/dist/playground/<slug>/<version>/{game.js, game_bg.wasm, assets/...}
#               <crate_dir>/dist/playground/<slug>/index.html (local test page — NOT deployed)
#   playground: <crate_dir>/dist/playground/<version>/{game.js, game_bg.wasm, assets/...}
#               <crate_dir>/dist/playground/index.html     (local test page — NOT deployed)
set -euo pipefail

# Hard ceiling, in MiB, for the PLAYGROUND bundle's wasm (the 20 MiB warning
# below applies to every kind and only warns). This is the size budget the
# playground's documented performance numbers are held to; Jesse sets the
# number after measuring on an ordinary laptop, and it is a one-time value
# edited here rather than a flag a caller varies per invocation. Raised from
# 12 on 2026-10-21 for the Conductor panel (Conductor batches 10 and 11), with the
# bundle at 11.83; the platform's own per-file ceiling is well above it.
PLAYGROUND_SIZE_BUDGET_MIB=16

if [[ $# -lt 2 ]]; then
    echo "usage: $0 <crate_dir> <slug> [--kind games|playground|editor] [--project <slug>=<title>=<dir>]... [--version vN] [--serve] [--sync <site_public_dir>] [--force]" >&2
    exit 2
fi

GAME_DIR="$(cd "$1" && pwd)"
SLUG="$2"
shift 2

BUILD_KIND="games"
SERVE=""
SYNC_DIR=""
SYNC_FORCE=""
PAID_RELEASE=""
VERSION="v1"
PROJECT_DEFINITIONS=()
MIGRATION_DEFINITIONS=()

while [[ $# -gt 0 ]]; do
    case "$1" in
        --kind)    BUILD_KIND="${2:?--kind needs games, playground or editor}"; shift 2 ;;
        --project) PROJECT_DEFINITIONS+=("${2:?--project needs <slug>=<title>=<dir>}"); shift 2 ;;
        --migration) MIGRATION_DEFINITIONS+=("${2:?--migration needs <target>=<source>=<title>=<fresh>}"); shift 2 ;;
        --serve)   SERVE="--serve"; shift ;;
        --sync)    SYNC_DIR="${2:?--sync needs a site public dir}"; shift 2 ;;
        --force)   SYNC_FORCE="--force"; shift ;;
        --paid)    PAID_RELEASE="--paid"; shift ;;
        --version) VERSION="${2:?--version needs a version dir like v2}"; shift 2 ;;
        *) echo "unknown arg: $1" >&2; exit 2 ;;
    esac
done

if [[ -n "$SYNC_FORCE" && -z "$SYNC_DIR" ]]; then
    echo "ERROR: --force only means something with --sync." >&2
    exit 2
fi

if [[ "$BUILD_KIND" != "games" && "$BUILD_KIND" != "playground" && "$BUILD_KIND" != "editor" ]]; then
    echo "ERROR: --kind must be 'games', 'playground' or 'editor'." >&2
    exit 2
fi
if [[ "$BUILD_KIND" == "editor" && ${#PROJECT_DEFINITIONS[@]} -gt 0 ]]; then
    echo "ERROR: --kind editor takes no --project: the game's own assets are the bundle." >&2
    exit 2
fi
if [[ "$BUILD_KIND" != "playground" && ${#MIGRATION_DEFINITIONS[@]} -gt 0 ]]; then
    echo "ERROR: --migration is playground only." >&2
    exit 2
fi
if [[ "$BUILD_KIND" == "playground" && ${#PROJECT_DEFINITIONS[@]} -eq 0 ]]; then
    echo "ERROR: --kind playground needs at least one --project <slug>=<title>=<dir>." >&2
    echo "       A deployed bundle with no projects cannot be fixed without a version bump and a redeploy, so the build refuses early." >&2
    exit 2
fi

# Every descriptor is validated before compilation and copying, so a refused migration
# costs nothing. The helper re-reads the staged bundle for the real output.
MIGRATION_HELPER="$(dirname "${BASH_SOURCE[0]}")/build_migrations.py"
if [[ ${#MIGRATION_DEFINITIONS[@]} -gt 0 ]]; then
    project_arguments=()
    for project_definition in "${PROJECT_DEFINITIONS[@]}"; do
        project_arguments+=(--project "$project_definition")
    done
    migration_arguments=()
    for migration_definition in "${MIGRATION_DEFINITIONS[@]}"; do
        migration_arguments+=(--migration "$migration_definition")
    done
    python3 "$MIGRATION_HELPER" --check "${project_arguments[@]}" "${migration_arguments[@]}"
fi

# A source build outside the working set can use the shipped copies. A site
# sync must be able to verify them against the exact artwork commit.
SPRITE_SYNC_SCRIPT="$(dirname "${BASH_SOURCE[0]}")/../../deion_assets/scripts/sync_sprites.py"
check_sprite_sync() {
    local sync_list="$1"
    [[ -f "$sync_list" || -L "$sync_list" ]] || return 0
    if [[ -L "$sync_list" || -L "${sync_list%/*}" ]]; then
        echo "ERROR: Use a regular sprites directory and sync.list for pinned sprites ($sync_list)." >&2
        return 1
    fi
    if [[ -f "$SPRITE_SYNC_SCRIPT" ]]; then
        python3 "$SPRITE_SYNC_SCRIPT" --list "$sync_list" --check
    elif [[ -n "$SYNC_DIR" ]]; then
        echo "ERROR: Cannot verify $sync_list. Clone or update deion_assets beside the engine before syncing to the site." >&2
        return 1
    else
        echo "WARNING: Skipping verification of $sync_list because deion_assets is unavailable." >&2
    fi
}

STAGED_SPRITE_LISTS=()
REQUIRED_SPRITE_LISTS=()
preflight_sprite_sync() {
    local source_list="$1/assets/sprites/sync.list"
    local staged_list="$2/sprites/sync.list"
    STAGED_SPRITE_LISTS+=("$staged_list")
    if [[ -f "$source_list" ]]; then
        REQUIRED_SPRITE_LISTS+=("$staged_list")
    fi
    check_sprite_sync "$source_list"
}

PROJECT_FIELDS=()
if [[ "$BUILD_KIND" == "playground" ]]; then
    for project_definition in "${PROJECT_DEFINITIONS[@]}"; do
        if [[ "$project_definition" != *=*=* ]]; then
            echo "ERROR: invalid --project spec: $project_definition" >&2
            exit 1
        fi
        project_slug="${project_definition%%=*}"
        title_and_directory="${project_definition#*=}"
        project_directory="${title_and_directory#*=}"
        preflight_sprite_sync "${project_directory:-.}" "assets/projects/$project_slug/assets"
        PROJECT_FIELDS+=("$project_slug" "${title_and_directory%%=*}" "$project_directory")
    done
else
    preflight_sprite_sync "$GAME_DIR" assets
fi

# --- ASSET_BASE must agree with the version we are building ----------------
# The base URL is compiled INTO the wasm (web_entry.rs); a bundle built for
# one version dir but fetching assets from another 404s (or silently serves
# stale assets). The grep is anchored to the const declaration: the entry's
# header comment quotes the same string, and a check that matched the comment
# would pass on a stale header after a real bump. Hard fail with the exact
# remediation.
# The editor bundle checks a DIFFERENTLY NAMED constant: the game's plain
# ASSET_BASE stays in the same file under --kind editor, so a check on that name
# would pass whichever kind was asked for.
WEB_ENTRY="$GAME_DIR/src/web_entry.rs"
BASE_CONSTANT="ASSET_BASE"
case "$BUILD_KIND" in
    playground) EXPECTED_BASE="/playground/$VERSION/assets" ;;
    editor)     EXPECTED_BASE="/playground/$SLUG/$VERSION/assets"; BASE_CONSTANT="EDITOR_ASSET_BASE" ;;
    games)      EXPECTED_BASE="/games/$SLUG/$VERSION/assets" ;;
esac
if [[ -f "$WEB_ENTRY" ]]; then
    if ! grep -q "const $BASE_CONSTANT: &str = \"$EXPECTED_BASE\"" "$WEB_ENTRY"; then
        ACTUAL_BASE=$(grep "const $BASE_CONSTANT: &str = " "$WEB_ENTRY" | grep -o '"[^"]*"' | head -1 || true)
        echo "ERROR: $WEB_ENTRY $BASE_CONSTANT ($ACTUAL_BASE) != \"$EXPECTED_BASE\"." >&2
        echo "Fix:   set $BASE_CONSTANT to \"$EXPECTED_BASE\" (the version is a multi-place contract; see the header)." >&2
        exit 1
    fi
    if [[ "$BUILD_KIND" == "playground" ]] && ! grep -q "const BUNDLE_VERSION: &str = \"$VERSION\"" "$WEB_ENTRY"; then
        echo "ERROR: $WEB_ENTRY BUNDLE_VERSION != \"$VERSION\"." >&2
        echo "Fix:   set BUNDLE_VERSION to \"$VERSION\" (the playground's fifth place)." >&2
        exit 1
    fi
fi

# --- wasm-bindgen CLI must match the crate version EXACTLY -----------------
# A mismatched CLI produces silently broken output, which is worse than a
# blocked build — hard fail, with the exact remediation. The lockfile is the
# workspace's, not the crate's: a workspace member (the playground) has none
# of its own, and both queries name the manifest because this script never
# cds before them — a bare query run from the engine root would answer for the
# engine while building a game in $GAME_DIR.
ROOT_MANIFEST="$(cargo locate-project --manifest-path "$GAME_DIR/Cargo.toml" --workspace --message-format plain)"
WORKSPACE_ROOT="$(dirname "$ROOT_MANIFEST")"
LOCK_FILE="$WORKSPACE_ROOT/Cargo.lock"
LOCK_VERSION="$(awk '/^name = "wasm-bindgen"$/{getline; gsub(/"/,"",$3); print $3; exit}' "$LOCK_FILE")"
CLI_VERSION="$(wasm-bindgen --version 2>/dev/null | awk '{print $2}' || true)"
if [[ -z "$LOCK_VERSION" ]]; then
    echo "ERROR: wasm-bindgen not in $LOCK_FILE — is the wasm dep added?" >&2
    exit 1
fi
if [[ "$CLI_VERSION" != "$LOCK_VERSION" ]]; then
    echo "ERROR: wasm-bindgen CLI ($CLI_VERSION) != crate ($LOCK_VERSION)." >&2
    echo "Fix:   cargo install wasm-bindgen-cli --version $LOCK_VERSION --locked" >&2
    exit 1
fi

# --- host build prereqs for achievements export ---------------------------
# The achievements manifest export builds the game natively for the host. On
# Linux that links against alsa and libudev; other hosts use their own audio
# and gamepad backends and link neither. Hard fail fast before the wasm build.
if [[ "$BUILD_KIND" == "games" && "$(uname -s)" == "Linux" ]] && ! pkg-config --exists alsa libudev; then
    echo "ERROR: the achievements export builds the game natively and needs alsa and libudev" >&2
    echo "Fix:   sudo apt install pkg-config libasound2-dev libudev-dev" >&2
    exit 1
fi

# --- build -----------------------------------------------------------------
if ! grep -q '^\[profile\.wasm-release\]' "$ROOT_MANIFEST"; then
    echo "ERROR: $ROOT_MANIFEST has no [profile.wasm-release] section." >&2
    echo "Add the wasm port boilerplate first (see ../games/pong/Cargo.toml:" >&2
    echo "[lib] cdylib+rlib, wasm-target deps, [profile.wasm-release])." >&2
    exit 1
fi

CRATE_NAME="$(awk -F'"' '/^name = /{print $2; exit}' "$GAME_DIR/Cargo.toml")"
TARGET_DIRECTORY="$(cargo metadata --manifest-path "$GAME_DIR/Cargo.toml" --no-deps --format-version 1 | python3 -c 'import json, sys; print(json.load(sys.stdin)["target_directory"])')"
WASM_FILE="$TARGET_DIRECTORY/wasm32-unknown-unknown/wasm-release/${CRATE_NAME}.wasm"

case "$BUILD_KIND" in
    playground)
        DIST_BASE="$GAME_DIR/dist/playground"
        SYNC_SUBPATH="playground/$VERSION"
        ;;
    editor)
        DIST_BASE="$GAME_DIR/dist/playground/$SLUG"
        SYNC_SUBPATH="playground/$SLUG/$VERSION"
        ;;
    games)
        DIST_BASE="$GAME_DIR/dist/games/$SLUG"
        SYNC_SUBPATH="games/$SLUG/$VERSION"
        ;;
esac
OUT_DIR="$DIST_BASE/$VERSION"

# A version dir is immutable once deployed; a silent overwrite is how a live
# bundle gets replaced with no record of it. --force is the deliberate escape
# for a version that has not been deployed yet. Checked twice: here, before
# the build, so a refused sync costs nothing, and again right before the
# copy, because a target that was empty when the build started may not be by
# the time it ends.
refuse_non_empty_sync_target() {
    if [[ -d "$SYNC_TARGET" && -n "$(ls -A "$SYNC_TARGET")" && "$SYNC_FORCE" != "--force" ]]; then
        echo "ERROR: $SYNC_TARGET exists and is not empty." >&2
        echo "Fix:   pass --force if that version has never been deployed, or bump --version and sync the new one." >&2
        exit 1
    fi
}
if [[ -n "$SYNC_DIR" ]]; then
    SYNC_TARGET="$SYNC_DIR/$SYNC_SUBPATH"
    refuse_non_empty_sync_target
fi

# The feature goes on only under the editor kind: the playground crate has no
# such feature, and a plain game bundle must not gain the editor.
FEATURE_ARGUMENTS=()
if [[ "$BUILD_KIND" == "editor" ]]; then
    FEATURE_ARGUMENTS=(--features editor)
fi

(cd "$GAME_DIR" && cargo build --lib --target wasm32-unknown-unknown --profile wasm-release "${FEATURE_ARGUMENTS[@]+"${FEATURE_ARGUMENTS[@]}"}")

rm -rf "$DIST_BASE"
mkdir -p "$OUT_DIR"
# Without the names of its functions, which are a third of the file with the compiler's current way
# of writing them. A panic still says its file and line; only a stack trace is left without names.
wasm-bindgen --target web --no-typescript --remove-name-section --out-name game --out-dir "$OUT_DIR" "$WASM_FILE"
if grep -q '__wbg_eval_' "$OUT_DIR/game.js"; then
    echo "ERROR: the WASM bundle imports JavaScript eval, which a strict Content Security Policy blocks." >&2
    exit 1
fi

# --- assets + manifest -----------------------------------------------------
# manifest.json lists every asset file relative to assets/; the web boot
# phase fetches each entry and stores it under {base}/{entry} (the canonical
# VFS key scheme).
# The editor bundle copies assets the games way: it is a game crate, with an
# assets/ tree of its own and no projects.json.
mkdir -p "$OUT_DIR/assets"
if [[ "$BUILD_KIND" == "playground" ]]; then
    python3 - "$OUT_DIR/assets" "$VERSION" "${PROJECT_FIELDS[@]}" <<'EOF'
import hashlib
import json
import os
import sys

output_assets_dir = sys.argv[1]
bundle_version = sys.argv[2]
project_fields = sys.argv[3:]

manifests = []
for offset in range(0, len(project_fields), 3):
    project_slug, project_title, project_source_dir = project_fields[offset:offset + 3]
    assets_source_dir = os.path.join(project_source_dir, "assets")
    if not os.path.isdir(assets_source_dir):
        sys.stderr.write(f"ERROR: project assets directory not found: {assets_source_dir}\n")
        sys.exit(1)

    target_project_assets_dir = os.path.join(output_assets_dir, "projects", project_slug, "assets")
    os.makedirs(target_project_assets_dir, exist_ok=True)

    file_relative_paths = []
    for root_dir, _, filenames in os.walk(assets_source_dir):
        for filename in filenames:
            absolute_file_path = os.path.join(root_dir, filename)
            relative_path = os.path.relpath(absolute_file_path, assets_source_dir).replace("\\", "/")
            file_relative_paths.append(relative_path)
            target_file_path = os.path.join(target_project_assets_dir, relative_path)
            os.makedirs(os.path.dirname(target_file_path), exist_ok=True)
            with open(absolute_file_path, "rb") as source_file, open(target_file_path, "wb") as target_file:
                target_file.write(source_file.read())

    # The hash covers the sorted path list and the bytes, so a rename with
    # identical contents still reads as a changed bundle.
    file_relative_paths.sort()
    hasher = hashlib.sha256()
    for relative_path in file_relative_paths:
        hasher.update(relative_path.encode("utf-8"))
        hasher.update(b"\0")
        target_file_path = os.path.join(target_project_assets_dir, relative_path)
        with open(target_file_path, "rb") as file_handle:
            while chunk := file_handle.read(65536):
                hasher.update(chunk)

    manifests.append({
        "slug": project_slug,
        "title": project_title,
        "bundle_version": bundle_version,
        "content_hash": hasher.hexdigest(),
        "origin": "bundled",
    })

projects_json_path = os.path.join(output_assets_dir, "projects.json")
with open(projects_json_path, "w", encoding="utf-8") as projects_file:
    json.dump(manifests, projects_file, indent=2)
    projects_file.write("\n")
EOF
else
    if [[ -d "$GAME_DIR/assets" ]]; then
        cp -r "$GAME_DIR/assets/." "$OUT_DIR/assets/"
    fi
fi

if [[ ${#MIGRATION_DEFINITIONS[@]} -gt 0 ]]; then
    python3 "$MIGRATION_HELPER" --assets-dir "$OUT_DIR/assets" "${migration_arguments[@]}"
fi

# Cargo may run long enough for the source sprites to change. Check the copies
# that the bundle will publish, and refuse a pin that vanished during the build.
for staged_list in "${REQUIRED_SPRITE_LISTS[@]}"; do
    if [[ ! -f "$OUT_DIR/$staged_list" ]]; then
        echo "ERROR: Sprite pin disappeared during build ($staged_list)." >&2
        exit 1
    fi
done
if [[ -f "$SPRITE_SYNC_SCRIPT" || -n "$SYNC_DIR" ]]; then
    for staged_list in "${STAGED_SPRITE_LISTS[@]}"; do
        check_sprite_sync "$OUT_DIR/$staged_list"
    done
fi

if [[ -n "$PAID_RELEASE" ]]; then
    # shellcheck source=lib/check_paid_assets.sh
    source "$(dirname "${BASH_SOURCE[0]}")/lib/check_paid_assets.sh"
    run_paid_asset_purge_gate "$OUT_DIR/assets"
fi

# manifest.json is generated LAST so it lists projects.json and every copied
# file; a manifest written before the copies would leave boot fetching nothing.
# Only the top-level manifest is excluded: a project may carry its own
# assets/manifest.json (a game bundle copied in as a project), and that one
# must be preloaded like any other file.
#
# manifest.deferred.json lists those of them a game fetches after its first frame: its SoundFont,
# the largest file it has and one it starts without. `GameMusic` waits for it; a game that calls
# `play_song` itself would find it missing until it lands. An editor and the playground open a song's
# files at once, so theirs is empty.
(cd "$OUT_DIR/assets" && find . -type f ! -path ./manifest.json ! -path ./manifest.deferred.json \
    | sed 's|^\./||' | sort \
    | BUILD_KIND="$BUILD_KIND" python3 -c '
import json, os, sys
files = [line.strip() for line in sys.stdin if line.strip()]
is_game = os.environ["BUILD_KIND"] == "games"
deferred = [path for path in files if is_game and path.startswith("soundfonts/") and path.lower().endswith(".sf2")]
for name, paths in (("manifest.json", files), ("manifest.deferred.json", deferred)):
    with open(name, "w", encoding="utf-8") as manifest:
        json.dump(paths, manifest, indent=2)
        manifest.write("\n")
')

# --- achievements manifest -------------------------------------------------
# The site's /achievements/ board lists every achievement from this file (docs/WEB_SAVES.md
# § The manifest). The native binary writes it from its own registry, so the list is what the
# game registers — never a copy that can drift. This is a HOST build of the game (the preflight
# above is what makes a missing system library fail fast). The playground is a library
# with no binary and no achievements, so the step is games-only.
if [[ "$BUILD_KIND" == "games" ]]; then
    MANIFEST_ARGUMENTS=(--achievements-manifest "$OUT_DIR/achievements.json")
    # What its players can wear, with pictures, for the site's player page. A game that has no
    # listing yet gets no file, and the site leaves it out.
    if grep -rqE 'fn list_wardrobe\b' "$GAME_DIR/src"; then
        MANIFEST_ARGUMENTS+=(--wardrobe-manifest "$OUT_DIR/wardrobe.json")
    fi
    (cd "$GAME_DIR" && cargo run --quiet -- "${MANIFEST_ARGUMENTS[@]}")
    # An empty array is a game that registers nothing through Game::register_achievements — a
    # manifest the site would publish as "no achievements", so it fails here, not on the page.
    python3 -c 'import json, sys; sys.exit(0 if json.load(open(sys.argv[1])) else 1)' "$OUT_DIR/achievements.json" \
        || { echo "ERROR: the achievements manifest at $OUT_DIR is missing or empty — does the game implement Game::register_achievements?" >&2; exit 1; }
fi

# --- local test page (mirrors the site's embed contract; NOT deployed) ------
read_game_window_size() {
    python3 - "$GAME_DIR" <<'EOF'
import re, sys
# Best effort: pull WIN_W/WIN_H from the game's constants; fall back 800x600.
try:
    src = open(f"{sys.argv[1]}/src/constants.rs").read()
    w = re.search(r"WIN_W[^=\n]*=\s*([0-9]+)", src)
    h = re.search(r"WIN_H[^=\n]*=\s*([0-9]+)", src)
    print(int(w.group(1)) if w else 800, int(h.group(1)) if h else 600)
except OSError:
    print(800, 600)
EOF
}

case "$BUILD_KIND" in
    playground)
        PAGE_TITLE="playground"
        CANVAS_WIDTH=1280
        CANVAS_HEIGHT=800
        IMPORT_URL="/playground/$VERSION/game.js"
        # The site's PlaygroundEmbed provides this element; without it the
        # persistence banner is a silent no-op and the local check never sees it.
        BANNER_LINE='<p id="playground-banner" role="alert"></p>'
        ;;
    editor)
        PAGE_TITLE="$SLUG in the editor"
        # The editor enlarges any window under its usable minimum
        # (crates/editor_integration/src/constants.rs, MIN_EDITOR_WINDOW_WIDTH and
        # MIN_EDITOR_WINDOW_HEIGHT), and on wasm winit sizes its canvas from that
        # config — so the page must carry the CLAMPED size, not the game's. The
        # site page derives it the same way. The numbers below are a copy of
        # those constants, so the build asserts they still agree; the site's copy
        # (src/pages/playground/[slug].astro) is held to the same pair by hand.
        EDITOR_CONSTANTS="$(dirname "$0")/../crates/editor_integration/src/constants.rs"
        for constant_line in "MIN_EDITOR_WINDOW_WIDTH: u32 = 1024" "MIN_EDITOR_WINDOW_HEIGHT: u32 = 720"; do
            if ! grep -q "$constant_line" "$EDITOR_CONSTANTS"; then
                echo "ERROR: $EDITOR_CONSTANTS no longer says '$constant_line'." >&2
                echo "Fix:   update the clamp here and in the site's src/pages/playground/[slug].astro to the engine's new minimum." >&2
                exit 1
            fi
        done
        read -r GAME_WINDOW_WIDTH GAME_WINDOW_HEIGHT <<< "$(read_game_window_size)"
        CANVAS_WIDTH=$(( GAME_WINDOW_WIDTH > 1024 ? GAME_WINDOW_WIDTH : 1024 ))
        CANVAS_HEIGHT=$(( GAME_WINDOW_HEIGHT > 720 ? GAME_WINDOW_HEIGHT : 720 ))
        IMPORT_URL="/playground/$SLUG/$VERSION/game.js"
        BANNER_LINE=""
        ;;
    games)
        PAGE_TITLE="$SLUG"
        read -r CANVAS_WIDTH CANVAS_HEIGHT <<< "$(read_game_window_size)"
        IMPORT_URL="/games/$SLUG/$VERSION/game.js"
        BANNER_LINE=""
        ;;
esac

cat > "$DIST_BASE/index.html" <<EOF
<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>$PAGE_TITLE (wasm test page)</title>
<style>body{background:#111;color:#eee;font-family:monospace} canvas{outline:none}</style>
</head>
<body>
$BANNER_LINE
<p id="game-loading">Checking WebGPU…</p>
<canvas id="game-canvas" width="$CANVAS_WIDTH" height="$CANVAS_HEIGHT" tabindex="0"
        role="img" aria-label="$PAGE_TITLE canvas"></canvas>
<script type="module">
  const status = document.getElementById('game-loading');
  // Guard BEFORE the import, and mirror the site's embed gate: an adapter
  // alone is not proof, the engine asks for a device at the default limits.
  const adapter = navigator.gpu ? await navigator.gpu.requestAdapter().catch(() => null) : null;
  const device = adapter ? await adapter.requestDevice().catch(() => null) : null;
  device?.destroy();
  if (!adapter || !device) {
    status.textContent =
      'This needs WebGPU. Use Chrome/Edge, or enable dom.webgpu.enabled in Firefox (full restart).';
  } else {
    status.textContent = 'Loading…';
    try {
      const init = (await import('$IMPORT_URL')).default;
      await init();
      document.getElementById('game-canvas').focus();
    } catch (e) {
      status.textContent = 'Failed to start: ' + e;
      throw e;
    }
  }
</script>
</body>
</html>
EOF

# --- size gate -------------------------------------------------------------
WASM_OUT="$OUT_DIR/game_bg.wasm"
SIZE_BYTES=$(stat -c%s "$WASM_OUT")
SIZE_MIB=$(python3 -c "print(f'{$SIZE_BYTES/1048576:.2f}')")
echo "wasm size: ${SIZE_MIB} MiB ($WASM_OUT)"
if (( SIZE_BYTES > 20 * 1048576 )); then
    echo "WARNING: over the 20 MiB gate (Cloudflare hard limit 25 MiB)." >&2
    echo "Levers: trim symphonia codecs, wasm-opt -Oz, brotli at the edge." >&2
fi
# Before --sync, deliberately: a bundle over budget stages nothing, so the
# remedy is to read the size line above, decide the number, and rebuild.
if [[ "$BUILD_KIND" == "playground" ]] && (( SIZE_BYTES > PLAYGROUND_SIZE_BUDGET_MIB * 1048576 )); then
    echo "FAIL: the playground bundle is over its ${PLAYGROUND_SIZE_BUDGET_MIB} MiB budget." >&2
    echo "Raise PLAYGROUND_SIZE_BUDGET_MIB at the top of this script once the new number is decided." >&2
    exit 1
fi

if [[ -n "$SYNC_DIR" ]]; then
    refuse_non_empty_sync_target
    rm -rf "$SYNC_TARGET"
    mkdir -p "$(dirname "$SYNC_TARGET")"
    cp -r "$OUT_DIR" "$SYNC_TARGET"
    echo "synced bundle -> $SYNC_TARGET"
fi

if [[ "$SERVE" == "--serve" ]]; then
    echo "Serving http://127.0.0.1:8080/${SYNC_SUBPATH%/*}/ (Ctrl-C to stop)"
    (cd "$GAME_DIR/dist" && python3 -m http.server 8080)
fi
