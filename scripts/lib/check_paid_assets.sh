#!/usr/bin/env bash
# Shared AI-asset purge gate for paid / marketplace release builds.
#
# Per deion_assets/DEION_STYLE.md §6, free web builds (site, free itch.io)
# may carry AI stand-ins and skip this gate; paid storefront builds (Steam,
# mobile stores, paid itch.io) MUST run check_no_ai_assets.sh against the
# staged asset tree and fail on any ai_* file, ai/ directory, or editable
# Aseprite master.

run_paid_asset_purge_gate() {
    local assets_dir="$1"
    local engine_root
    engine_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
    local check_script="${INSICULOUS_NO_AI_ASSETS_SCRIPT:-$engine_root/../deion_assets/scripts/check_no_ai_assets.sh}"
    if [[ ! -f "$check_script" ]]; then
        echo "ERROR: paid build requires deion_assets/scripts/check_no_ai_assets.sh (not found at $check_script)." >&2
        echo "Fix:   clone deion_assets beside the engine before building a paid release." >&2
        return 1
    fi
    bash "$check_script" "$assets_dir"
}
