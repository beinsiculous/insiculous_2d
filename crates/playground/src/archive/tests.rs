use std::io::{Cursor, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::*;
use crate::projects::{ProjectManifest, ProjectOrigin};

pub(super) fn valid_manifest_ron(slug: &str) -> String {
    let manifest = ProjectManifest::new(slug, "Test", "v1", "", ProjectOrigin::Bundled);
    ron::ser::to_string_pretty(&manifest, ron::ser::PrettyConfig::default()).unwrap()
}

pub(super) fn create_test_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut buffer = Cursor::new(Vec::new());
    let mut writer = ZipWriter::new(&mut buffer);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, content) in entries {
        writer.start_file(*name, options).unwrap();
        writer.write_all(content).unwrap();
    }
    writer.finish().unwrap();
    buffer.into_inner()
}

#[test]
fn an_imported_project_can_load_and_play_a_sprite_master_without_a_png() {
    let manifest = valid_manifest_ron("master-sprite");
    let master = include_bytes!("../../../engine_core/fixtures/aseprite/two_layers.aseprite");
    let scene = br#"SceneData(name: "Master", entities: [EntityData(components: [
        Sprite(texture: "sprites/hero.aseprite"),
        SpriteAnimation(sheet: Some("sprites/hero.aseprite"), autoplay: Some("idle")),
    ])])"#;
    let archive = create_test_zip(&[
        ("project.ron", manifest.as_bytes()),
        ("assets/scenes/master.scene.ron", scene),
        ("assets/sprites/hero.aseprite", master),
    ]);
    let (_, files) = import_project(&archive, "v1").unwrap();
    let root = tempfile::tempdir().unwrap();
    for file in files {
        common::vfs::write(&root.path().join(file.path), &file.bytes).unwrap();
    }
    let asset_root = root.path().join("assets");
    let mut assets = engine_core::AssetManager::headless(engine_core::AssetConfig {
        base_path: asset_root.to_string_lossy().into_owned(),
        ..Default::default()
    });
    let mut world = ecs::World::new();
    let instance = engine_core::scene_loader::SceneLoader::load_and_instantiate(
        asset_root.join("scenes/master.scene.ron"), &mut world, &mut assets,
    ).unwrap();
    let animation = world.get_mut::<ecs::SpriteAnimation>(instance.entities[0]).unwrap();
    let first_frame = animation.current_uv().unwrap();
    animation.update(0.11);
    assert_ne!(animation.current_uv(), Some(first_frame));
}

#[test]
fn test_an_empty_folder_marker_survives_export_import_and_reappears_in_memory() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    common::vfs::write(&root.join("assets/scenes/levels/.keep"), b"").unwrap();
    let manifest: ProjectManifest = ron::from_str(&valid_manifest_ron("empty-folder")).unwrap();

    let archive = export_project(root, &manifest).unwrap();
    let (_, imported) = import_project(&archive, "v1").unwrap();
    assert_eq!(imported.len(), 1);
    assert_eq!(imported[0].path, "assets/scenes/levels/.keep");

    let mut files = common::vfs::MemFs::default();
    for file in imported {
        files.insert(root.join(file.path).to_string_lossy().into_owned(), file.bytes);
    }
    let entries = files.list_entries(&root.join("assets/scenes")).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].path, root.join("assets/scenes/levels"));
    assert!(entries[0].is_dir);
}

#[test]
fn test_export_then_import_round_trip_valid_project() {
    let temp_dir = tempfile::tempdir().unwrap();
    let root = temp_dir.path();
    let scenes_dir = root.join("assets/scenes");
    let images_dir = root.join("assets/images");
    std::fs::create_dir_all(&scenes_dir).unwrap();
    std::fs::create_dir_all(&images_dir).unwrap();

    let scene_content = include_str!("../../../../examples/assets/scenes/hello_world.scene.ron");
    let image_bytes = vec![1, 2, 3, 4, 5];
    let sheet_content = r#"SheetFile(
    version: 1,
    cell: (16, 16),
    clips: [
        ("idle", (frames: [0, 1], fps: 6.0, looping: true)),
    ],
)"#;

    std::fs::write(scenes_dir.join("hello.scene.ron"), scene_content).unwrap();
    std::fs::write(images_dir.join("x.png"), &image_bytes).unwrap();
    std::fs::write(images_dir.join("x.sheet.ron"), sheet_content).unwrap();

    let manifest = ProjectManifest::new("round-trip", "Round Trip", "v1", "initial_hash", ProjectOrigin::Bundled);

    let zip_bytes = export_project(root, &manifest).unwrap();
    let (imported_manifest, stored_files) = import_project(&zip_bytes, "v1").unwrap();

    assert_eq!(imported_manifest.slug, "round-trip");
    assert_eq!(imported_manifest.title, "Round Trip");
    assert_eq!(imported_manifest.content_hash, "");
    assert_eq!(imported_manifest.origin, ProjectOrigin::Imported);
    assert_eq!(imported_manifest.bundle_version, "v1");

    let mut paths: Vec<String> = stored_files.iter().map(|file| file.path.clone()).collect();
    paths.sort();
    assert_eq!(
        paths,
        vec![
            "assets/images/x.png".to_string(),
            "assets/images/x.sheet.ron".to_string(),
            "assets/scenes/hello.scene.ron".to_string(),
        ]
    );

    let png_file = stored_files.iter().find(|file| file.path == "assets/images/x.png").unwrap();
    assert_eq!(png_file.bytes, image_bytes);
    assert_eq!(png_file.revision, 1);
    assert_eq!(png_file.project, "round-trip");

    let sheet_file = stored_files.iter().find(|file| file.path == "assets/images/x.sheet.ron").unwrap();
    assert_eq!(sheet_file.bytes, sheet_content.as_bytes());

    let scene_file = stored_files.iter().find(|file| file.path == "assets/scenes/hello.scene.ron").unwrap();
    assert_eq!(scene_file.bytes, scene_content.as_bytes());
}

#[test]
fn test_tree_holding_own_project_ron_exports_without_duplicate_entry() {
    let temp_dir = tempfile::tempdir().unwrap();
    let root = temp_dir.path();
    let assets_dir = root.join("assets");
    std::fs::create_dir_all(&assets_dir).unwrap();
    std::fs::write(root.join("project.ron"), "existing manifest").unwrap();
    std::fs::write(root.join("README.md"), "existing readme").unwrap();
    std::fs::write(assets_dir.join("test.txt"), b"test").unwrap();

    let manifest = ProjectManifest::new("tree-test", "Tree Test", "v1", "hash", ProjectOrigin::Saved);

    let zip_bytes = export_project(root, &manifest).unwrap();
    let (imported_manifest, files) = import_project(&zip_bytes, "v1").unwrap();
    assert_eq!(imported_manifest.slug, "tree-test");
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].path, "assets/test.txt");
}

#[test]
fn test_leading_dot_slash_imports_as_normalized_path() {
    let manifest_text = valid_manifest_ron("dot-slash");
    let zip_bytes = create_test_zip(&[
        ("./project.ron", manifest_text.as_bytes()),
        ("./assets/data.txt", b"hello"),
    ]);

    let (manifest, files) = import_project(&zip_bytes, "v1").unwrap();
    assert_eq!(manifest.slug, "dot-slash");
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].path, "assets/data.txt");
}

#[test]
fn test_mid_path_dot_and_repeated_slash_import_canonical() {
    let manifest_text = valid_manifest_ron("dotty");
    let zip_bytes = create_test_zip(&[
        ("project.ron", manifest_text.as_bytes()),
        ("assets/./images//x.png", b"png"),
    ]);

    let (_, files) = import_project(&zip_bytes, "v1").unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].path, "assets/images/x.png");
}

#[test]
fn test_unsafe_traversal_path_refused() {
    let manifest_text = valid_manifest_ron("unsafe-test");
    let zip_bytes = create_test_zip(&[
        ("project.ron", manifest_text.as_bytes()),
        ("assets/../x.txt", b"danger"),
    ]);

    let result = import_project(&zip_bytes, "v1");
    assert_eq!(result, Err(ArchiveError::UnsafePath("assets/../x.txt".to_string())));
}

#[test]
fn test_bad_sidecar_is_invalid_sheet_naming_entry() {
    let manifest_text = valid_manifest_ron("bad-sheet");
    let zip_bytes = create_test_zip(&[
        ("project.ron", manifest_text.as_bytes()),
        ("assets/bad.sheet.ron", b"SheetFile(version: 999)"),
    ]);

    let result = import_project(&zip_bytes, "v1");
    match result {
        Err(ArchiveError::InvalidSheet { entry, .. }) => {
            assert_eq!(entry, "assets/bad.sheet.ron");
        }
        other => panic!("expected InvalidSheet, got {other:?}"),
    }
}

#[test]
fn test_scene_naming_unknown_component_is_invalid_scene_naming_entry() {
    let manifest_text = valid_manifest_ron("unknown-comp");
    let broken_scene = r#"SceneData(
    name: "Broken",
    prefabs: {
        "Test": PrefabData(
            components: [
                UnknownComponentNonExistent(value: 123),
            ],
        ),
    },
)"#;
    let zip_bytes = create_test_zip(&[
        ("project.ron", manifest_text.as_bytes()),
        ("assets/scenes/broken.scene.ron", broken_scene.as_bytes()),
    ]);

    let result = import_project(&zip_bytes, "v1");
    match result {
        Err(ArchiveError::InvalidScene { entry, .. }) => {
            assert_eq!(entry, "assets/scenes/broken.scene.ron");
        }
        other => panic!("expected InvalidScene, got {other:?}"),
    }
}

#[test]
fn test_broken_rhai_script_is_invalid_script_naming_entry() {
    let manifest_text = valid_manifest_ron("bad-script");
    let zip_bytes = create_test_zip(&[
        ("project.ron", manifest_text.as_bytes()),
        ("assets/scripts/broken.rhai", b"fn update(me, view, params, cmd, dt) { let x = ; }"),
    ]);

    let result = import_project(&zip_bytes, "v1");
    match result {
        Err(ArchiveError::InvalidScript { entry, .. }) => {
            assert_eq!(entry, "assets/scripts/broken.rhai");
        }
        other => panic!("expected InvalidScript, got {other:?}"),
    }
}

#[test]
fn test_backslash_name_imports_under_slash() {
    let manifest_text = valid_manifest_ron("backslash-test");
    let zip_bytes = create_test_zip(&[
        ("project.ron", manifest_text.as_bytes()),
        ("assets\\sub\\file.txt", b"content"),
    ]);

    let (manifest, files) = import_project(&zip_bytes, "v1").unwrap();
    assert_eq!(manifest.slug, "backslash-test");
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].path, "assets/sub/file.txt");
}

#[test]
fn test_directory_entry_is_skipped() {
    let manifest_text = valid_manifest_ron("dir-test");
    let mut buffer = Cursor::new(Vec::new());
    let mut writer = ZipWriter::new(&mut buffer);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    writer.add_directory("assets/", options).unwrap();
    writer.add_directory("assets/sub/", options).unwrap();
    writer.start_file("project.ron", options).unwrap();
    writer.write_all(manifest_text.as_bytes()).unwrap();
    writer.start_file("assets/sub/item.txt", options).unwrap();
    writer.write_all(b"item").unwrap();
    writer.finish().unwrap();

    let zip_bytes = buffer.into_inner();
    let (manifest, files) = import_project(&zip_bytes, "v1").unwrap();
    assert_eq!(manifest.slug, "dir-test");
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].path, "assets/sub/item.txt");
}

#[test]
fn test_root_file_outside_project_is_refused() {
    let manifest_text = valid_manifest_ron("outside-test");
    let zip_bytes = create_test_zip(&[
        ("project.ron", manifest_text.as_bytes()),
        ("foo.txt", b"not allowed at root"),
    ]);

    let result = import_project(&zip_bytes, "v1");
    assert_eq!(result, Err(ArchiveError::OutsideProject("foo.txt".to_string())));
}

#[test]
fn test_missing_project_ron_manifest_is_refused() {
    let zip_bytes = create_test_zip(&[
        ("assets/file.txt", b"no manifest here"),
    ]);

    let result = import_project(&zip_bytes, "v1");
    assert_eq!(result, Err(ArchiveError::MissingManifest));
}

#[test]
fn test_import_project_refuses_archive_exceeding_decompressed_cap() {
    let manifest_text = valid_manifest_ron("zeros-test");
    let mut buffer = Cursor::new(Vec::new());
    let mut writer = ZipWriter::new(&mut buffer);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    writer.start_file("project.ron", options).unwrap();
    writer.write_all(manifest_text.as_bytes()).unwrap();

    // Write 70 MiB of zeros
    writer.start_file("assets/zeros.bin", options).unwrap();
    let zero_chunk = [0u8; 64 * 1024];
    let chunks = (70 * 1024 * 1024) / zero_chunk.len();
    for _ in 0..chunks {
        writer.write_all(&zero_chunk).unwrap();
    }
    writer.finish().unwrap();

    let zip_bytes = buffer.into_inner();
    assert!(zip_bytes.len() < 100 * 1024, "70 MiB of zeros should compress to tens of KiB");

    let result = import_project(&zip_bytes, "v1");
    assert_eq!(result, Err(ArchiveError::TooLarge));
}

/// A two-scene project on disk, and the manifest that describes it.
pub(super) fn two_scene_project(root: &std::path::Path) -> ProjectManifest {
    let scenes = root.join("assets/scenes");
    std::fs::create_dir_all(&scenes).unwrap();
    std::fs::write(
        scenes.join("main.scene.ron"),
        r#"SceneData(name: "main", entities: [])"#,
    )
    .unwrap();
    std::fs::write(
        scenes.join("other.scene.ron"),
        r#"SceneData(name: "other", entities: [EntityData(name: Some("keeper"), components: [])])"#,
    )
    .unwrap();
    ProjectManifest::new("two-scenes", "Two Scenes", "v1", "", ProjectOrigin::Bundled)
}

#[test]
fn test_export_snapshot_carries_only_the_live_scene_and_reimports() {
    // Only the active scene is replaced: the export is a project backup, and
    // dropping the other scenes would lose authored work on re-import.
    let temp_dir = tempfile::tempdir().unwrap();
    let root = temp_dir.path();
    let manifest = two_scene_project(root);
    let live = r#"SceneData(name: "main", entities: [EntityData(name: Some("live"), components: [])])"#;

    let zip_bytes =
        export_snapshot(root, &manifest, "assets/scenes/main.scene.ron", live, &[]).unwrap();
    let (_, stored_files) = import_project(&zip_bytes, "v1").unwrap();

    let scene_of = |path: &str| {
        stored_files
            .iter()
            .find(|file| file.path == path)
            .map(|file| String::from_utf8(file.bytes.clone()).unwrap())
    };
    assert_eq!(
        scene_of("assets/scenes/main.scene.ron").as_deref(),
        Some(live),
        "the active scene carries the live world"
    );
    assert!(
        scene_of("assets/scenes/other.scene.ron")
            .expect("the other scene is still in the archive")
            .contains("keeper"),
        "every other file is kept as it was on disk"
    );
}

#[test]
fn test_export_snapshot_keeps_every_other_scene() {
    let temp_dir = tempfile::tempdir().unwrap();
    let root = temp_dir.path();
    let manifest = two_scene_project(root);
    let live = r#"SceneData(name: "main", entities: [])"#;

    let zip_bytes =
        export_snapshot(root, &manifest, "assets/scenes/main.scene.ron", live, &[]).unwrap();
    let (_, stored_files) = import_project(&zip_bytes, "v1").unwrap();

    let mut paths: Vec<String> = stored_files.iter().map(|file| file.path.clone()).collect();
    paths.sort();
    assert_eq!(
        paths,
        vec![
            "assets/scenes/main.scene.ron".to_string(),
            "assets/scenes/other.scene.ron".to_string(),
        ]
    );
}

#[test]
fn test_export_snapshot_refuses_a_scene_entry_outside_assets_scenes() {
    let temp_dir = tempfile::tempdir().unwrap();
    let root = temp_dir.path();
    let manifest = two_scene_project(root);
    let live = r#"SceneData(name: "main", entities: [])"#;

    for entry in ["assets/images/x.png", "../escaped.scene.ron", "project.ron", ""] {
        let result = export_snapshot(root, &manifest, entry, live, &[]);
        assert!(
            matches!(result, Err(ArchiveError::OutsideProject(_))),
            "'{entry}' must be refused, got {result:?}"
        );
    }
}

#[test]
fn test_export_project_refuses_compressible_project_exceeding_decompressed_cap() {
    let temp_dir = tempfile::tempdir().unwrap();
    let root = temp_dir.path();
    let assets_dir = root.join("assets");
    std::fs::create_dir_all(&assets_dir).unwrap();

    let half_exceeding_bytes = vec![0u8; 33 * 1024 * 1024];
    std::fs::write(assets_dir.join("first.bin"), &half_exceeding_bytes).unwrap();
    std::fs::write(assets_dir.join("second.bin"), &half_exceeding_bytes).unwrap();

    let manifest: ProjectManifest = ron::from_str(&valid_manifest_ron("compressible-cap")).unwrap();
    let result = export_project(root, &manifest);
    assert_eq!(result, Err(ArchiveError::TooLarge));
}

#[test]
fn test_export_snapshot_refuses_live_entry_exceeding_decompressed_cap() {
    let temp_dir = tempfile::tempdir().unwrap();
    let root = temp_dir.path();
    let manifest = two_scene_project(root);
    let live = r#"SceneData(name: "main", entities: [])"#;
    let oversized_bytes = vec![0u8; (MAX_DECOMPRESSED_BYTES as usize) + 1];
    let live_files = vec![("assets/zeros.bin".to_string(), oversized_bytes)];

    let result = export_snapshot(root, &manifest, "assets/scenes/main.scene.ron", live, &live_files);
    assert_eq!(result, Err(ArchiveError::TooLarge));
}

#[test]
fn test_write_archive_accepts_exact_decompressed_cap_and_refuses_one_byte_over() {
    let manifest: ProjectManifest = ron::from_str(&valid_manifest_ron("exact-cap")).unwrap();
    let ron_manifest =
        ron::ser::to_string_pretty(&manifest, ron::ser::PrettyConfig::default()).unwrap();
    let overhead_bytes = ron_manifest.len() as u64;
    let remaining_budget = (MAX_DECOMPRESSED_BYTES - overhead_bytes) as usize;

    let at_cap = vec![("assets/zeros.bin".to_string(), vec![0u8; remaining_budget])];
    let zip_bytes = write_archive(at_cap, &manifest).unwrap();
    let (imported_manifest, stored_files) = import_project(&zip_bytes, "v1").unwrap();
    assert_eq!(imported_manifest.slug, "exact-cap");
    assert_eq!(stored_files.len(), 1);
    assert_eq!(stored_files[0].bytes.len(), remaining_budget);

    let one_over = vec![("assets/zeros.bin".to_string(), vec![0u8; remaining_budget + 1])];
    let over_result = write_archive(one_over, &manifest);
    assert_eq!(over_result, Err(ArchiveError::TooLarge));
}

#[test]
fn an_archive_carries_self_containment_and_entry_scene_but_not_local_compatibility() {
    let temp_dir = tempfile::tempdir().unwrap();
    let root = temp_dir.path();
    let mut manifest = two_scene_project(root);
    manifest.self_contained = true;
    manifest.entry_scene = Some("assets/scenes/main.scene.ron".to_string());
    manifest.generation = 3;
    manifest.compatibility = Some(crate::projects::ProjectCompatibility {
        source_slug: "pong".to_string(),
        consumed: None,
        recovered: None,
        suppressed: true,
    });

    let zip_bytes = export_project(root, &manifest).unwrap();
    let (imported_manifest, _) = import_project(&zip_bytes, "v9").unwrap();

    assert!(imported_manifest.self_contained, "a whole-project archive is self-contained");
    assert_eq!(
        imported_manifest.entry_scene.as_deref(),
        Some("assets/scenes/main.scene.ron"),
        "the entry scene is portable"
    );
    assert_eq!(imported_manifest.generation, 0, "nor this browser's generation");
    assert_eq!(
        imported_manifest.compatibility, None,
        "suppression and source stamps are this browser's state, never an archive's"
    );
}

#[test]
fn an_old_source_archive_gains_the_legacy_aliases_it_still_names() {
    let temp_dir = tempfile::tempdir().unwrap();
    let root = temp_dir.path();
    let sprites = root.join("assets/sprites");
    std::fs::create_dir_all(&sprites).unwrap();
    std::fs::create_dir_all(root.join("assets/scenes")).unwrap();
    std::fs::write(sprites.join("paddle_16px.png"), b"the sprite").unwrap();
    std::fs::write(
        root.join("assets/scenes/pong.scene.ron"),
        "SceneData(name: \"pong\", entities: [], images: [\"images/paddle_16px.png\"])",
    )
    .unwrap();
    let manifest = ProjectManifest::new("pong", "Pong", "v6", "", ProjectOrigin::Bundled);

    let zip_bytes = export_project(root, &manifest).unwrap();
    let (_, stored_files) = import_project(&zip_bytes, "v9").unwrap();
    let alias = stored_files
        .iter()
        .find(|file| file.path == "assets/images/paddle_16px.png")
        .expect("the old key is materialized from the bundle-named file");
    assert_eq!(alias.bytes, b"the sprite");
}

#[test]
fn an_archive_already_carrying_its_old_key_keeps_that_file() {
    let temp_dir = tempfile::tempdir().unwrap();
    let root = temp_dir.path();
    std::fs::create_dir_all(root.join("assets/sprites")).unwrap();
    std::fs::create_dir_all(root.join("assets/images")).unwrap();
    std::fs::create_dir_all(root.join("assets/scenes")).unwrap();
    std::fs::write(root.join("assets/sprites/paddle_16px.png"), b"new name").unwrap();
    std::fs::write(root.join("assets/images/paddle_16px.png"), b"the visitor's own").unwrap();
    std::fs::write(
        root.join("assets/scenes/pong.scene.ron"),
        "SceneData(name: \"pong\", entities: [])",
    )
    .unwrap();
    let manifest = ProjectManifest::new("pong", "Pong", "v6", "", ProjectOrigin::Bundled);

    let zip_bytes = export_project(root, &manifest).unwrap();
    let (_, stored_files) = import_project(&zip_bytes, "v9").unwrap();
    let alias = stored_files
        .iter()
        .find(|file| file.path == "assets/images/paddle_16px.png")
        .unwrap();
    assert_eq!(alias.bytes, b"the visitor's own", "the archive's own file is not replaced");
}

#[test]
fn an_unnamed_old_key_is_not_materialized() {
    let temp_dir = tempfile::tempdir().unwrap();
    let root = temp_dir.path();
    std::fs::create_dir_all(root.join("assets/sprites")).unwrap();
    std::fs::create_dir_all(root.join("assets/scenes")).unwrap();
    std::fs::write(root.join("assets/sprites/paddle_16px.png"), b"the sprite").unwrap();
    std::fs::write(
        root.join("assets/scenes/pong.scene.ron"),
        "SceneData(name: \"pong\", entities: [])",
    )
    .unwrap();
    let manifest = ProjectManifest::new("pong", "Pong", "v6", "", ProjectOrigin::Bundled);

    let zip_bytes = export_project(root, &manifest).unwrap();
    let (_, stored_files) = import_project(&zip_bytes, "v9").unwrap();
    assert!(
        stored_files
            .iter()
            .all(|file| file.path != "assets/images/paddle_16px.png"),
        "an old key no scene or script names is not copied"
    );
}

#[test]
fn materialized_aliases_count_against_the_decompressed_cap() {
    let manifest = valid_manifest_ron("pong");
    let large = vec![0u8; MAX_DECOMPRESSED_BYTES as usize - 1024];
    let zip_bytes = create_test_zip(&[
        ("project.ron", manifest.as_bytes()),
        (
            "assets/scenes/pong.scene.ron",
            b"SceneData(name: \"images/paddle_16px.png\", entities: [])",
        ),
        ("assets/sprites/paddle_16px.png", &large),
    ]);

    assert_eq!(
        import_project(&zip_bytes, "v1"),
        Err(ArchiveError::TooLarge),
        "the materialized alias would cross the decompressed budget"
    );
}
