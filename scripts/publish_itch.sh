#!/usr/bin/env bash
# Package and publish the six Be Insiculous web games to itch.io via butler.
#
# Free itch.io releases use the exact same dist builds as beinsiculous.com
# (AI stand-ins allowed per deion_assets/DEION_STYLE.md §6). Passing --paid
# marks the release as a paid marketplace build and runs the AI-asset purge
# gate (check_no_ai_assets.sh) against each bundle's assets before packaging.
#
# Usage:
#   scripts/publish_itch.sh [options] [game...]
#
# Options:
#   --owner <user>      itch.io account/org slug (default: beinsiculous)
#   --channel <name>    butler channel name (default: html5)
#   --version <vN>      override dist bundle version (default: read from src/web_entry.rs)
#   --games-dir <dir>   directory holding the game repos (default: ../games)
#   --out-dir <dir>     directory for staged HTML5 zips (default: dist/itch)
#   --build             run scripts/build_wasm.sh before packaging
#   --paid              enforce the paid-release AI-asset purge gate
#   --dry-run           package zips and print butler push commands without uploading
#   -h, --help          show this help
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ENGINE_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
# shellcheck source=lib/check_paid_assets.sh
source "$SCRIPT_DIR/lib/check_paid_assets.sh"

OWNER="beinsiculous"
CHANNEL="html5"
VERSION_OVERRIDE=""
GAMES_DIR="$(cd "$ENGINE_DIR/.." && pwd)/games"
OUT_DIR="$ENGINE_DIR/dist/itch"
RUN_BUILD=""
PAID_RELEASE=""
DRY_RUN=""
REQUESTED_GAMES=()

usage() {
    sed -n '2,20s/^# \{0,1\}//p' "${BASH_SOURCE[0]}" >&2
    exit "${1:-2}"
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --owner)     OWNER="${2:?--owner needs an itch.io account slug}"; shift 2 ;;
        --channel)   CHANNEL="${2:?--channel needs a butler channel name}"; shift 2 ;;
        --version)   VERSION_OVERRIDE="${2:?--version needs a version like v16}"; shift 2 ;;
        --games-dir) GAMES_DIR="${2:?--games-dir needs a path}"; shift 2 ;;
        --out-dir)   OUT_DIR="${2:?--out-dir needs a path}"; shift 2 ;;
        --build)     RUN_BUILD="1"; shift ;;
        --paid)      PAID_RELEASE="1"; shift ;;
        --dry-run)   DRY_RUN="1"; shift ;;
        -h|--help)   usage 0 ;;
        -*)          echo "publish_itch: unknown option: $1" >&2; usage 2 ;;
        *)           REQUESTED_GAMES+=("$1"); shift ;;
    esac
done

# Game directory name -> itch.io / site slug.
readonly ALL_GAMES=(
    "pong:tong"
    "breakout:food-pyramid"
    "snake:bratdog"
    "frogger:chicken-coop"
    "asteroids:meatieroids"
    "space_invaders:toast-busters"
)

resolve_game() {
    local query="$1"
    for entry in "${ALL_GAMES[@]}"; do
        local dir_name="${entry%%:*}"
        local slug="${entry##*:}"
        if [[ "$query" == "$dir_name" || "$query" == "$slug" ]]; then
            echo "$entry"
            return 0
        fi
    done
    echo "publish_itch: unknown game '$query' (expected one of: pong, breakout, snake, frogger, asteroids, space_invaders)" >&2
    return 1
}

SELECTED=()
if [[ ${#REQUESTED_GAMES[@]} -eq 0 ]]; then
    SELECTED=("${ALL_GAMES[@]}")
else
    for query in "${REQUESTED_GAMES[@]}"; do
        SELECTED+=("$(resolve_game "$query")")
    done
fi

if [[ -z "$DRY_RUN" ]] && ! command -v butler >/dev/null 2>&1; then
    echo "ERROR: butler is not installed or not on PATH." >&2
    echo "Fix:   install butler (https://itch.io/docs/butler/) or pass --dry-run to package zips locally." >&2
    exit 1
fi

read_bundle_version() {
    local game_dir="$1"
    local slug="$2"
    local web_entry="$game_dir/src/web_entry.rs"
    if [[ ! -f "$web_entry" ]]; then
        echo "v1"
        return 0
    fi
    python3 - "$web_entry" "$slug" <<'EOF'
import re, sys
src = open(sys.argv[1], encoding="utf-8").read()
slug = re.escape(sys.argv[2])
match = re.search(rf'const ASSET_BASE:\s*&str\s*=\s*"/games/{slug}/([^/"]+)/assets"', src)
if not match:
    sys.stderr.write(f"ERROR: could not read ASSET_BASE version for {sys.argv[2]} from {sys.argv[1]}\n")
    sys.exit(1)
print(match.group(1))
EOF
}

read_window_size() {
    local game_dir="$1"
    python3 - "$game_dir" <<'EOF'
import re, sys
try:
    src = open(f"{sys.argv[1]}/src/constants.rs", encoding="utf-8").read()
    width = re.search(r"WIN_W[^=\n]*=\s*([0-9]+)", src)
    height = re.search(r"WIN_H[^=\n]*=\s*([0-9]+)", src)
    print(int(width.group(1)) if width else 800, int(height.group(1)) if height else 600)
except OSError:
    print(800, 600)
EOF
}

write_itch_index_html() {
    local target_html="$1"
    local slug="$2"
    local width="$3"
    local height="$4"
    cat > "$target_html" <<EOF
<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="insiculous-asset-base" content="./assets">
<title>$slug — Be Insiculous</title>
<style>
  html, body { margin: 0; padding: 0; width: 100%; height: 100%; background: #111; color: #eee; font-family: system-ui, sans-serif; display: flex; flex-direction: column; align-items: center; justify-content: center; overflow: hidden; }
  canvas { max-width: 100%; max-height: 100%; outline: none; display: block; }
  #game-loading { position: fixed; bottom: 0.75rem; margin: 0; font-size: 0.9rem; }
</style>
</head>
<body>
<p id="game-loading" role="status" aria-live="polite">Checking WebGPU…</p>
<canvas id="game-canvas" width="$width" height="$height" tabindex="0"
        role="img" aria-label="$slug game canvas"></canvas>
<script type="module">
  const status = document.getElementById('game-loading');
  const adapter = navigator.gpu ? await navigator.gpu.requestAdapter().catch(() => null) : null;
  const device = adapter ? await adapter.requestDevice().catch(() => null) : null;
  device?.destroy();
  if (!adapter || !device) {
    status.textContent =
      'This game needs WebGPU. Use Chrome or Edge, or enable dom.webgpu.enabled in Firefox.';
  } else {
    status.textContent = 'Loading…';
    try {
      const init = (await import('./game.js')).default;
      await init();
      document.getElementById('game-canvas').focus();
    } catch (error) {
      status.textContent = 'Failed to start: ' + error;
      throw error;
    }
  }
</script>
</body>
</html>
EOF
}

package_zip() {
    local stage_dir="$1"
    local zip_path="$2"
    rm -f "$zip_path"
    python3 - "$stage_dir" "$zip_path" <<'EOF'
import os, sys, zipfile
stage_dir, zip_path = sys.argv[1], sys.argv[2]
os.makedirs(os.path.dirname(zip_path), exist_ok=True)
with zipfile.ZipFile(zip_path, "w", compression=zipfile.ZIP_DEFLATED) as archive:
    for root, dirs, files in os.walk(stage_dir):
        dirs.sort()
        for filename in sorted(files):
            full_path = os.path.join(root, filename)
            rel_path = os.path.relpath(full_path, stage_dir).replace("\\", "/")
            archive.write(full_path, rel_path)
EOF
}

mkdir -p "$OUT_DIR"
TMP_WORK="$(mktemp -d)"
trap 'rm -rf "$TMP_WORK"' EXIT

for entry in "${SELECTED[@]}"; do
    dir_name="${entry%%:*}"
    slug="${entry##*:}"
    game_dir="$GAMES_DIR/$dir_name"
    if [[ ! -d "$game_dir" ]]; then
        echo "ERROR: game directory not found: $game_dir" >&2
        exit 1
    fi

    version="${VERSION_OVERRIDE:-$(read_bundle_version "$game_dir" "$slug")}"
    if [[ -n "$RUN_BUILD" ]]; then
        build_args=("$game_dir" "$slug" --kind games --version "$version")
        if [[ -n "$PAID_RELEASE" ]]; then
            build_args+=(--paid)
        fi
        bash "$SCRIPT_DIR/build_wasm.sh" "${build_args[@]}"
    fi

    bundle_dir="$game_dir/dist/games/$slug/$version"
    for required in game.js game_bg.wasm assets/manifest.json; do
        if [[ ! -f "$bundle_dir/$required" ]]; then
            echo "ERROR: missing $bundle_dir/$required — run with --build or run scripts/build_wasm.sh first." >&2
            exit 1
        fi
    done

    if [[ -n "$PAID_RELEASE" ]]; then
        run_paid_asset_purge_gate "$bundle_dir/assets"
    fi

    read -r canvas_width canvas_height <<< "$(read_window_size "$game_dir")"
    stage_dir="$TMP_WORK/$slug"
    rm -rf "$stage_dir"
    mkdir -p "$stage_dir"
    # Copy the full dist output — including wasm-bindgen's generated snippets/
    # directory alongside game.js, game_bg.wasm, and assets/ — so every JS
    # module imported by game.js survives packaging.
    cp -r "$bundle_dir/." "$stage_dir/"
    rm -f "$stage_dir/achievements.json"
    write_itch_index_html "$stage_dir/index.html" "$slug" "$canvas_width" "$canvas_height"

    zip_path="$OUT_DIR/$slug-$CHANNEL.zip"
    package_zip "$stage_dir" "$zip_path"

    target="$OWNER/$slug:$CHANNEL"
    if [[ -n "$DRY_RUN" ]]; then
        echo "DRY RUN: packaged $zip_path -> butler push \"$zip_path\" \"$target\" --userversion \"$version\""
    else
        echo "Pushing $zip_path -> $target ($version)"
        butler push "$zip_path" "$target" --userversion "$version"
    fi
done
