#!/usr/bin/env bash
set -euo pipefail

test_root=$(mktemp -d)
trap 'rm -rf "$test_root"' EXIT
engine_scripts="$test_root/engine/scripts"
assets_scripts="$test_root/deion_assets/scripts"
mkdir -p "$engine_scripts" "$assets_scripts" "$test_root/bin"
cp "$(dirname "$0")/../build_wasm.sh" "$(dirname "$0")/../build_migrations.py" "$engine_scripts/"

# The preflight cases stop at Cargo. The packaging cases stub the compilation
# and change the source at the point where a real build would be running.
cat > "$test_root/bin/cargo" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
if [[ -z "${SPRITE_TEST_SOURCE:-}" ]]; then
    echo "reached Cargo" >&2
    exit 42
fi
case "$1" in
    locate-project) printf '%s\n' "$3" ;;
    metadata) printf '{"target_directory":"unused"}\n' ;;
    build)
        case "${SPRITE_TEST_MUTATION:-}" in
            sprite) printf 'changed\n' > "$SPRITE_TEST_SOURCE/sprite.png" ;;
            pin) rm "$SPRITE_TEST_SOURCE/sync.list" ;;
        esac
        ;;
    *) exit 2 ;;
esac
EOF
chmod +x "$test_root/bin/cargo"
cat > "$assets_scripts/sync_sprites.py" <<'EOF'
from pathlib import Path
import sys

assert len(sys.argv) == 4 and sys.argv[1] == "--list" and sys.argv[3] == "--check"
sync_list = Path(sys.argv[2])
print(f"checked {sync_list}")
if sync_list.with_name("sprite.png").read_text().strip() != sync_list.read_text().strip():
    sys.exit("sprite content differs from pin")
EOF

cd "$test_root"
mkdir -p "first game/assets/sprites" "second=game/assets/sprites" unpinned
printf 'pinned\n' > "first game/assets/sprites/sync.list"
printf 'pinned\n' > "first game/assets/sprites/sprite.png"
printf 'pinned\n' > "second=game/assets/sprites/sync.list"
printf 'changed\n' > "second=game/assets/sprites/sprite.png"

expect_build() {
    local expected_status=$1 expected_output=$2 output status=0
    shift 2
    output=$(PATH="$test_root/bin:$PATH" bash "$engine_scripts/build_wasm.sh" "$@" 2>&1) || status=$?
    if [[ "$status" != "$expected_status" || "$output" != *"$expected_output"* ]]; then
        printf 'Expected status %s and %s, got %s\n%s\n' "$expected_status" "$expected_output" "$status" "$output" >&2
        exit 1
    fi
}

for kind in games editor; do
    expect_build 42 "reached Cargo" "first game" first --kind "$kind"
    expect_build 1 "sprite content differs from pin" "second=game" second --kind "$kind"
done

expect_build 1 "sprite content differs from pin" unpinned playground --kind playground \
    --project 'first=The First=first game' --project 'second=The Second=second=game'
printf 'pinned\n' > "second=game/assets/sprites/sprite.png"
expect_build 42 "reached Cargo" unpinned playground --kind playground \
    --project 'first=The First=first game' --project 'second=The Second=second=game'

mv "$assets_scripts/sync_sprites.py" "$test_root/unavailable.py"
expect_build 42 "Skipping verification" "first game" first
expect_build 1 "Cannot verify" "first game" first --sync "$test_root/site"
expect_build 42 "reached Cargo" unpinned plain --sync "$test_root/site"
mv "$test_root/unavailable.py" "$assets_scripts/sync_sprites.py"

cat > "$test_root/bin/wasm-bindgen" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
if [[ "$1" == --version ]]; then
    echo "wasm-bindgen 0.2.126"
else
    while [[ "$1" != --out-dir ]]; do shift; done
    printf 'fixture' > "$2/game_bg.wasm"
fi
EOF
chmod +x "$test_root/bin/wasm-bindgen"
printf '[package]\nname = "playground"\n[profile.wasm-release]\n' > unpinned/Cargo.toml
printf '[[package]]\nname = "wasm-bindgen"\nversion = "0.2.126"\n' > unpinned/Cargo.lock

packaging_args=(unpinned playground --kind playground --project 'first=The First=first game' --sync "$test_root/site")
export SPRITE_TEST_SOURCE="$test_root/first game/assets/sprites"
site_sprite="$test_root/site/playground/v1/assets/projects/first/assets/sprites/sprite.png"
expect_build 0 "synced bundle" "${packaging_args[@]}"
SPRITE_TEST_MUTATION=sprite expect_build 1 "sprite content differs from pin" "${packaging_args[@]}" --force
[[ "$(cat "$site_sprite")" == pinned ]]
printf 'pinned\n' > "$SPRITE_TEST_SOURCE/sprite.png"
SPRITE_TEST_MUTATION=pin expect_build 1 "Sprite pin disappeared during build" "${packaging_args[@]}" --force
[[ "$(cat "$site_sprite")" == pinned ]]

# A playground migration is validated before the build and lands in the bundle beside
# projects.json, with the source's exact files listed by the full manifest.
mkdir -p "migration-source/assets/scenes" "migration-fresh/assets/scenes"
printf 'SceneData(name: "main", entities: [])\n' > "migration-source/assets/scenes/main.scene.ron"
printf 'SceneData(name: "fresh", entities: [])\n' > "migration-fresh/assets/scenes/main.scene.ron"
migration_args=(unpinned playground --kind playground
    --project 'migration-source=Source=migration-source'
    --project 'migration-fresh=Fresh=migration-fresh'
    --migration 'classic=migration-source=Classic=migration-fresh')
expect_build 0 "synced bundle" "${migration_args[@]}" --sync "$test_root/migration-site"
migrations_json="$test_root/migration-site/playground/v1/assets/migrations.json"
manifest_json="$test_root/migration-site/playground/v1/assets/manifest.json"
python3 - "$migrations_json" "$manifest_json" <<'EOF'
import json, sys
migrations = json.load(open(sys.argv[1]))
assert migrations == [{
    "target": "classic",
    "source": "migration-source",
    "title": "Classic",
    "fresh": "migration-fresh",
    "entry_scene": "assets/scenes/main.scene.ron",
    "files": ["assets/scenes/main.scene.ron"],
}], migrations
manifest = json.load(open(sys.argv[2]))
assert "migrations.json" in manifest, manifest
assert "projects/migration-source/assets/scenes/main.scene.ron" in manifest, manifest
assert "projects/migration-fresh/assets/scenes/main.scene.ron" in manifest, manifest
EOF

# A refused descriptor stops before Cargo runs.
expect_build 1 "is not a declared --project" unpinned playground --kind playground \
    --project 'migration-source=Source=migration-source' \
    --migration 'classic=nowhere=Classic=migration-source'

echo "wasm sprite sync build gate: clean"
