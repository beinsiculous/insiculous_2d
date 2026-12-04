//! The boot's VFS lay-down and the entry scene it starts on.

use super::*;

#[test]
fn a_stored_only_project_clears_its_bundled_root_before_its_snapshot_goes_in() {
    let mut bundle = MemFs::default();
    bundle.insert(
        "/bundle/projects/tong/assets/scenes/bundled.scene.ron".to_string(),
        b"the fresh project's scene".to_vec(),
    );
    bundle.insert(
        "/bundle/projects/tong/assets/sprites/only_fresh.png".to_string(),
        b"the fresh project's sprite".to_vec(),
    );
    let files = std::cell::RefCell::new(bundle);
    let records = vec![StoredFile {
        project: "tong".to_string(),
        path: "assets/scenes/stored.scene.ron".to_string(),
        bytes: b"the stored scene".to_vec(),
        revision: 1,
        bundle_version: "v9".to_string(),
        deleted: false,
    }];

    lay_project(
        &ProjectLaydown {
            root: "/bundle/projects/tong",
            stored_only: true,
            aliases: &[],
            records: &records,
        },
        |path| files.borrow().read(path),
        |path| files.borrow().read(path).is_ok(),
        |prefix| {
            files.borrow_mut().remove_prefix(PathBuf::from(prefix).as_path());
        },
        |path, bytes| files.borrow_mut().insert(path, bytes),
    );

    let read = |path: &str| files.borrow().read(std::path::Path::new(path)).ok();
    assert_eq!(
        read("/bundle/projects/tong/assets/scenes/stored.scene.ron").as_deref(),
        Some(b"the stored scene".as_slice())
    );
    assert_eq!(
        read("/bundle/projects/tong/assets/scenes/bundled.scene.ron"),
        None,
        "no bundled file from the fresh project bleeds into a stored-only project"
    );
    assert_eq!(
        read("/bundle/projects/tong/assets/sprites/only_fresh.png"),
        None,
        "and no unreferenced bundled asset survives either"
    );
}

#[test]
fn a_bundled_project_layers_its_records_over_the_bundle_and_tombstones_remove_copies() {
    let mut bundle = MemFs::default();
    for path in ["assets/scenes/main.scene.ron", "assets/sprites/ball.png"] {
        bundle.insert(format!("/bundle/projects/pong/{path}"), b"bundled".to_vec());
    }
    let files = std::cell::RefCell::new(bundle);
    let records = vec![
        StoredFile {
            project: "pong".to_string(),
            path: "assets/scenes/main.scene.ron".to_string(),
            bytes: b"stored".to_vec(),
            revision: 2,
            bundle_version: "v9".to_string(),
            deleted: false,
        },
        StoredFile {
            project: "pong".to_string(),
            path: "assets/sprites/ball.png".to_string(),
            bytes: Vec::new(),
            revision: 2,
            bundle_version: "v9".to_string(),
            deleted: true,
        },
    ];

    lay_project(
        &ProjectLaydown {
            root: "/bundle/projects/pong",
            stored_only: false,
            aliases: &[],
            records: &records,
        },
        |path| files.borrow().read(path),
        |path| files.borrow().read(path).is_ok(),
        |prefix| {
            files.borrow_mut().remove_prefix(PathBuf::from(prefix).as_path());
        },
        |path, bytes| files.borrow_mut().insert(path, bytes),
    );

    let read = |path: &str| files.borrow().read(std::path::Path::new(path)).ok();
    assert_eq!(
        read("/bundle/projects/pong/assets/scenes/main.scene.ron").as_deref(),
        Some(b"stored".as_slice()),
        "a stored edit wins over the bundled copy"
    );
    assert_eq!(
        read("/bundle/projects/pong/assets/sprites/ball.png"),
        None,
        "a tombstone removes the bundled copy"
    );
}

#[test]
fn the_boot_aliases_are_laid_before_the_stored_records() {
    let mut bundle = MemFs::default();
    bundle.insert(
        "/bundle/projects/pong/assets/sprites/paddle_16px.png".to_string(),
        b"bundle paddle".to_vec(),
    );
    let files = std::cell::RefCell::new(bundle);
    let stored_scene = stored(
        SCENE,
        "SceneData(name: \"pong\", entities: [], texture: \"images/paddle_16px.png\")",
        1,
        false,
    );
    let records = vec![stored_scene];
    let aliases = crate::legacy_paths::selected_aliases("pong", &records);

    lay_project(
        &ProjectLaydown {
            root: "/bundle/projects/pong",
            stored_only: false,
            aliases: &aliases,
            records: &records,
        },
        |path| files.borrow().read(path),
        |path| files.borrow().read(path).is_ok(),
        |prefix| {
            files.borrow_mut().remove_prefix(PathBuf::from(prefix).as_path());
        },
        |path, bytes| files.borrow_mut().insert(path, bytes),
    );

    let alias = files
        .borrow()
        .read(std::path::Path::new("/bundle/projects/pong/assets/images/paddle_16px.png"))
        .expect("the old key the stored scene names");
    assert_eq!(alias, b"bundle paddle");
}

#[test]
fn a_live_entry_scene_wins_over_the_sorted_first_and_a_tombstoned_one_falls_back_to_it() {
    let directory = tempfile::tempdir().unwrap();
    let scenes = directory.path().join("assets/scenes");
    std::fs::create_dir_all(&scenes).unwrap();
    std::fs::write(scenes.join("alpha.scene.ron"), "SceneData(name: \"alpha\", entities: [])").unwrap();
    std::fs::write(scenes.join("zeta.scene.ron"), "SceneData(name: \"zeta\", entities: [])").unwrap();

    let first = || engine_core::scene_loader::SceneLoader::first_scene_in(&scenes);
    assert_eq!(
        first(),
        Some(scenes.join("alpha.scene.ron")),
        "the loader's fallback is the sorted first scene"
    );
    assert_eq!(
        choose_entry_scene(
            directory.path(),
            Some("assets/scenes/zeta.scene.ron"),
            |path| path.is_file(),
            first
        ),
        Some(scenes.join("zeta.scene.ron")),
        "a live entry scene opens by name, not by sort order"
    );
    assert_eq!(
        choose_entry_scene(
            directory.path(),
            Some("assets/scenes/tombstoned.scene.ron"),
            |path| path.is_file(),
            first
        ),
        Some(scenes.join("alpha.scene.ron")),
        "a tombstoned entry scene falls back to the sorted first of the live ones"
    );
}

#[test]
fn only_a_bundled_overlay_keeps_the_bundle_under_its_records() {
    assert!(lays_whole_project(false, false), "a stored-only slug is whole even when v8 dropped the field");
    assert!(lays_whole_project(false, true), "a stored-only self-contained project is whole");
    assert!(lays_whole_project(true, true), "an imported archive over a bundled slug is whole");
    assert!(!lays_whole_project(true, false), "a bundled project's ordinary saved edits are an overlay");
}
