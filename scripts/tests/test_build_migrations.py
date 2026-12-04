#!/usr/bin/env python3
"""Exercise descriptor refusal, exact output and both build phases."""
import contextlib
import io
import json
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import build_migrations


class MigrationBuildTests(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.assets = Path(self.directory.name) / "assets"
        self.assets.mkdir()

    def make_project(self, slug, files, projects_json=True):
        root = self.assets / "projects" / slug
        for relative, content in files.items():
            path = root / "assets" / relative
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(content, encoding="utf-8")
        return root

    def write_projects_json(self, slugs):
        manifests = [
            {
                "slug": slug,
                "title": slug,
                "bundle_version": "v9",
                "content_hash": "",
                "origin": "bundled",
            }
            for slug in slugs
        ]
        (self.assets / "projects.json").write_text(json.dumps(manifests), encoding="utf-8")

    def run_helper(self, arguments):
        stderr = io.StringIO()
        with contextlib.redirect_stderr(stderr):
            with self.assertRaises(SystemExit) as raised:
                build_migrations.main(arguments)
        return raised.exception.code, stderr.getvalue()

    def source_project(self):
        return self.make_project(
            "pong",
            {
                "scenes/zeta.scene.ron": "SceneData(name: \"zeta\", entities: [])",
                "scenes/alpha.scene.ron": "SceneData(name: \"alpha\", entities: [])",
                "scripts/paddle.rhai": "fn update(me, view, params, cmd, dt) {}",
                "sprites/ball_8px.png": "ball",
            },
        )

    def test_valid_descriptor_writes_exact_files_and_sorted_first_scene(self):
        self.source_project()
        self.make_project("tong", {"scenes/main.scene.ron": "SceneData(name: \"x\")"})
        self.write_projects_json(["pong", "tong"])

        build_migrations.main(
            [
                "--assets-dir",
                str(self.assets),
                "--migration",
                "pong-classic=pong=Pong Classic=tong",
            ]
        )

        written = json.loads((self.assets / "migrations.json").read_text())
        self.assertEqual(
            written,
            [
                {
                    "target": "pong-classic",
                    "source": "pong",
                    "title": "Pong Classic",
                    "fresh": "tong",
                    "entry_scene": "assets/scenes/alpha.scene.ron",
                    "files": [
                        "assets/scenes/alpha.scene.ron",
                        "assets/scenes/zeta.scene.ron",
                        "assets/scripts/paddle.rhai",
                        "assets/sprites/ball_8px.png",
                    ],
                }
            ],
        )

    def test_entry_scene_uses_direct_child_scene_ron_files(self):
        self.make_project(
            "pong",
            {
                "scenes/backup/a.scene.ron": "nested",
                "scenes/board.sheet.ron": "sidecar",
                "scenes/zeta.scene.ron": "direct scene",
            },
        )
        self.make_project("tong", {"scenes/main.scene.ron": "SceneData(name: \"x\")"})
        self.write_projects_json(["pong", "tong"])
        build_migrations.main(
            [
                "--assets-dir",
                str(self.assets),
                "--migration",
                "pong-classic=pong=Pong Classic=tong",
            ]
        )
        written = json.loads((self.assets / "migrations.json").read_text())
        self.assertEqual(written[0]["entry_scene"], "assets/scenes/zeta.scene.ron")

    def test_check_mode_validates_against_source_trees_and_writes_nothing(self):
        root = self.source_project()
        self.make_project("tong", {"scenes/main.scene.ron": "SceneData(name: \"x\")"})
        build_migrations.main(
            [
                "--check",
                "--project",
                f"pong=Pong={root}",
                "--project",
                f"tong=Tong={self.assets / 'projects' / 'tong'}",
                "--migration",
                "pong-classic=pong=Pong Classic=tong",
            ]
        )
        self.assertFalse((self.assets / "migrations.json").exists())

    def test_a_build_without_the_flag_writes_no_descriptor_file(self):
        self.source_project()
        self.write_projects_json(["pong"])
        build_migrations.main(["--assets-dir", str(self.assets)])
        self.assertFalse((self.assets / "migrations.json").exists())

    def test_every_refused_descriptor_names_its_reason(self):
        self.source_project()
        self.make_project("tong", {"scenes/main.scene.ron": "SceneData(name: \"x\")"})
        self.write_projects_json(["pong", "tong"])

        cases = [
            ("pong-classic=pong=Pong Classic", "invalid --migration spec"),
            ("Pong-Classic=pong=Pong Classic=tong", "not a valid slug"),
            ("pong=pong=Pong Classic=tong", "names a bundled project"),
            ("pong-classic=nowhere=Pong Classic=tong", "is not a declared --project"),
            ("pong-classic=pong=Pong Classic=nowhere", "is not a declared --project"),
        ]
        for definition, reason in cases:
            with self.subTest(definition=definition):
                code, error = self.run_helper(
                    ["--assets-dir", str(self.assets), "--migration", definition]
                )
                self.assertEqual(code, 1)
                self.assertIn(reason, error)
        self.assertFalse((self.assets / "migrations.json").exists())

    def test_duplicate_targets_and_sources_are_refused(self):
        self.source_project()
        self.make_project("other", {"scenes/main.scene.ron": "SceneData(name: \"x\")"})
        self.make_project("tong", {"scenes/main.scene.ron": "SceneData(name: \"x\")"})
        self.write_projects_json(["pong", "other", "tong"])

        code, error = self.run_helper(
            [
                "--assets-dir",
                str(self.assets),
                "--migration",
                "pong-classic=pong=Pong Classic=tong",
                "--migration",
                "pong-classic=other=Other=tong",
            ]
        )
        self.assertEqual(code, 1)
        self.assertIn("duplicate migration target", error)

        code, error = self.run_helper(
            [
                "--assets-dir",
                str(self.assets),
                "--migration",
                "classic-a=pong=A=tong",
                "--migration",
                "classic-b=pong=B=tong",
            ]
        )
        self.assertEqual(code, 1)
        self.assertIn("duplicate migration source", error)

    def test_a_source_without_assets_or_scenes_is_refused(self):
        bare = self.make_project("pong", {"scripts/only.rhai": "fn update() {}"})
        self.make_project("tong", {"scenes/main.scene.ron": "SceneData(name: \"x\")"})
        self.write_projects_json(["pong", "tong"])

        code, error = self.run_helper(
            [
                "--assets-dir",
                str(self.assets),
                "--migration",
                "pong-classic=pong=Pong Classic=tong",
            ]
        )
        self.assertEqual(code, 1)
        self.assertIn("has no scene", error)

        (bare / "assets").rename(bare / "gone")
        code, error = self.run_helper(
            [
                "--assets-dir",
                str(self.assets),
                "--migration",
                "pong-classic=pong=Pong Classic=tong",
            ]
        )
        self.assertEqual(code, 1)
        self.assertIn("has no assets directory", error)

    def test_check_and_assets_dir_are_mutually_exclusive(self):
        code, error = self.run_helper(["--check", "--assets-dir", str(self.assets)])
        self.assertEqual(code, 1)
        self.assertIn("--check takes --project", error)


if __name__ == "__main__":
    unittest.main()
