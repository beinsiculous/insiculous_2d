#!/usr/bin/env python3
"""Validate `--migration` descriptors and write the bundle's `migrations.json`.

Each descriptor is `target=source=title=fresh` with at most four `=`-separated fields, so
a title may contain spaces. The target is a stored-only project, the source and the fresh
project must be declared bundled projects, and the source's complete sorted file list and
its sorted-first scene are recorded. Nothing is written unless every descriptor is valid.

Two phases keep the build honest: `--check` validates against the source project trees
before compilation and copying; without it the descriptors are re-read from the staged
bundle under `--assets-dir` and `migrations.json` is written there.
"""

import argparse
import json
import os
import re
import sys

SLUG = re.compile(r"^[a-z0-9_-]{1,32}$")
OUTPUT_NAME = "migrations.json"


def fail(message):
    sys.stderr.write(f"ERROR: {message}\n")
    raise SystemExit(1)


def split_migration(definition):
    fields = definition.split("=", 3)
    if len(fields) != 4:
        fail(f"invalid --migration spec: {definition} (expected target=source=title=fresh)")
    return fields


def project_roots_from_definitions(definitions):
    roots = {}
    for definition in definitions:
        fields = definition.split("=", 2)
        if len(fields) != 3:
            fail(f"invalid --project spec: {definition} (expected slug=title=dir)")
        slug, _title, directory = fields
        roots[slug] = directory
    return roots


def project_roots_from_assets(assets_dir):
    projects_json = os.path.join(assets_dir, "projects.json")
    try:
        with open(projects_json, encoding="utf-8") as projects_file:
            manifests = json.load(projects_file)
    except OSError as error:
        fail(f"{projects_json} could not be read: {error}")
    except json.JSONDecodeError as error:
        fail(f"{projects_json} is not valid JSON: {error}")
    return {
        manifest["slug"]: os.path.join(assets_dir, "projects", manifest["slug"])
        for manifest in manifests
    }


def describe_source(source_slug, root):
    assets_directory = os.path.join(root, "assets")
    if not os.path.isdir(assets_directory):
        fail(f"migration source '{source_slug}' has no assets directory: {assets_directory}")

    file_paths = []
    for directory, _, filenames in os.walk(assets_directory):
        for filename in filenames:
            relative = os.path.relpath(os.path.join(directory, filename), assets_directory)
            file_paths.append("assets/" + relative.replace("\\", "/"))
    file_paths.sort()

    scenes = [
        path
        for path in file_paths
        if path.startswith("assets/scenes/")
        and "/" not in path.removeprefix("assets/scenes/")
        and path.endswith(".scene.ron")
    ]
    if not scenes:
        fail(f"migration source '{source_slug}' has no scene under assets/scenes/")
    return scenes[0], file_paths


def descriptors_from(migrations, roots, declared_slugs):
    descriptors = []
    seen_targets = set()
    seen_sources = set()
    for definition in migrations:
        target, source, title, fresh = split_migration(definition)
        if not SLUG.match(target):
            fail(f"migration target is not a valid slug: '{target}'")
        if target in declared_slugs:
            fail(f"migration target '{target}' names a bundled project")
        if source not in declared_slugs:
            fail(f"migration source '{source}' is not a declared --project")
        if fresh not in declared_slugs:
            fail(f"migration fresh slug '{fresh}' is not a declared --project")
        if target in seen_targets:
            fail(f"duplicate migration target: '{target}'")
        if source in seen_sources:
            fail(f"duplicate migration source: '{source}'")
        seen_targets.add(target)
        seen_sources.add(source)

        entry_scene, files = describe_source(source, roots[source])
        descriptors.append(
            {
                "target": target,
                "source": source,
                "title": title,
                "fresh": fresh,
                "entry_scene": entry_scene,
                "files": files,
            }
        )
    return descriptors


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="validate only; write nothing")
    parser.add_argument("--assets-dir", help="staged bundle assets directory")
    parser.add_argument(
        "--project",
        action="append",
        default=[],
        help="declared project as slug=title=dir (repeatable; --check only)",
    )
    parser.add_argument(
        "--migration",
        action="append",
        default=[],
        help="migration as target=source=title=fresh (repeatable)",
    )
    arguments = parser.parse_args(argv)

    if arguments.check:
        if arguments.assets_dir:
            fail("--check takes --project, not --assets-dir")
        roots = project_roots_from_definitions(arguments.project)
    else:
        if arguments.project:
            fail("--assets-dir mode reads projects.json; --project is --check only")
        if not arguments.assets_dir:
            fail("one of --check or --assets-dir is required")
        roots = project_roots_from_assets(arguments.assets_dir)

    if not arguments.migration:
        # A custom build without the flag carries no descriptor at all, not an empty file.
        return 0

    declared_slugs = set(roots)
    descriptors = descriptors_from(arguments.migration, roots, declared_slugs)

    if arguments.check:
        return 0

    output_path = os.path.join(arguments.assets_dir, OUTPUT_NAME)
    with open(output_path, "w", encoding="utf-8") as output_file:
        json.dump(descriptors, output_file, indent=2)
        output_file.write("\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
