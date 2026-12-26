#!/usr/bin/env python3
"""Unit tests for publish_itch.sh and the paid AI-asset purge gate."""

import os
import re
import subprocess
import tempfile
import unittest
import zipfile
from pathlib import Path

ENGINE_ROOT = Path(__file__).resolve().parent.parent
PUBLISH_SCRIPT = ENGINE_ROOT / "scripts" / "publish_itch.sh"
PURGE_HELPER = ENGINE_ROOT / "scripts" / "lib" / "check_paid_assets.sh"
SNIPPET_REL = "snippets/engine_core-1234567890abcdef/src/players_menu/access/controls.js"


def make_fake_game(games_dir: Path, dir_name: str, slug: str, version: str, include_ai: bool) -> Path:
    game_dir = games_dir / dir_name
    (game_dir / "src").mkdir(parents=True)
    (game_dir / "src" / "web_entry.rs").write_text(
        f'const ASSET_BASE: &str = "/games/{slug}/{version}/assets";\n',
        encoding="utf-8",
    )
    (game_dir / "src" / "constants.rs").write_text(
        "pub(crate) const WIN_W: f32 = 720.0;\npub(crate) const WIN_H: f32 = 768.0;\n",
        encoding="utf-8",
    )
    bundle = game_dir / "dist" / "games" / slug / version
    (bundle / "assets" / "sprites").mkdir(parents=True)
    snippet = bundle / SNIPPET_REL
    snippet.parent.mkdir(parents=True)
    snippet.write_text("export function present_players() {}\n", encoding="utf-8")
    (bundle / "game.js").write_text(
        f"import {{ present_players }} from './{SNIPPET_REL}';\n"
        "export default async function init() { present_players(); }\n",
        encoding="utf-8",
    )
    (bundle / "game_bg.wasm").write_bytes(b"\0asm\x01\0\0\0")
    (bundle / "achievements.json").write_text("[]\n", encoding="utf-8")
    sprite_name = "ai_standin.png" if include_ai else "hero.png"
    (bundle / "assets" / "sprites" / sprite_name).write_bytes(b"png")
    (bundle / "assets" / "manifest.json").write_text(f'["sprites/{sprite_name}"]\n', encoding="utf-8")
    (bundle / "assets" / "manifest.deferred.json").write_text("[]\n", encoding="utf-8")
    return game_dir


class PublishItchTests(unittest.TestCase):
    def test_free_itch_dry_run_packages_zip_and_allows_ai_standins(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            games_dir = root / "games"
            out_dir = root / "out"
            make_fake_game(games_dir, "frogger", "chicken-coop", "v16", include_ai=True)

            result = subprocess.run(
                [
                    "bash",
                    str(PUBLISH_SCRIPT),
                    "--games-dir",
                    str(games_dir),
                    "--out-dir",
                    str(out_dir),
                    "--owner",
                    "beinsiculous",
                    "--dry-run",
                    "frogger",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertIn("beinsiculous/chicken-coop:html5", result.stdout)
            self.assertIn("--userversion \"v16\"", result.stdout)

            zip_path = out_dir / "chicken-coop-html5.zip"
            self.assertTrue(zip_path.is_file())
            with zipfile.ZipFile(zip_path) as archive:
                names = set(archive.namelist())
                self.assertIn("index.html", names)
                self.assertIn("game.js", names)
                self.assertIn("game_bg.wasm", names)
                self.assertIn("assets/manifest.json", names)
                self.assertIn("assets/sprites/ai_standin.png", names)
                self.assertIn(SNIPPET_REL, names)
                self.assertNotIn("achievements.json", names)
                game_js = archive.read("game.js").decode("utf-8")
                for imported in re.findall(r"from\s+['\"]\./([^'\"]+)['\"]", game_js):
                    self.assertIn(imported, names, f"imported JS module {imported} missing from zip")
                index_html = archive.read("index.html").decode("utf-8")
                self.assertIn('name="insiculous-asset-base" content="./assets"', index_html)
                self.assertIn('width="720" height="768"', index_html)

    def test_paid_itch_release_rejects_ai_standins_and_accepts_clean_assets(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            games_dir = root / "games"
            out_dir = root / "out"
            make_fake_game(games_dir, "pong", "tong", "v16", include_ai=True)
            make_fake_game(games_dir, "snake", "bratdog", "v16", include_ai=False)

            blocked = subprocess.run(
                [
                    "bash",
                    str(PUBLISH_SCRIPT),
                    "--games-dir",
                    str(games_dir),
                    "--out-dir",
                    str(out_dir),
                    "--paid",
                    "--dry-run",
                    "pong",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertNotEqual(blocked.returncode, 0, "paid publish must fail on ai_* assets")
            self.assertIn("AI stand-in", blocked.stderr)
            self.assertFalse((out_dir / "tong-html5.zip").exists())

            allowed = subprocess.run(
                [
                    "bash",
                    str(PUBLISH_SCRIPT),
                    "--games-dir",
                    str(games_dir),
                    "--out-dir",
                    str(out_dir),
                    "--paid",
                    "--dry-run",
                    "bratdog",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(allowed.returncode, 0, allowed.stderr)
            self.assertTrue((out_dir / "bratdog-html5.zip").is_file())

    def test_paid_gate_fails_loudly_when_check_script_is_missing(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            env = os.environ.copy()
            env["INSICULOUS_NO_AI_ASSETS_SCRIPT"] = os.path.join(tmp, "missing.sh")
            result = subprocess.run(
                ["bash", "-c", f'source "{PURGE_HELPER}" && run_paid_asset_purge_gate "{tmp}"'],
                capture_output=True,
                text=True,
                env=env,
                check=False,
            )
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("check_no_ai_assets.sh", result.stderr)


if __name__ == "__main__":
    unittest.main()
