//! Copies, stamps, aliases and descriptor validation, over a real baseline.

use super::*;

#[test]
fn a_source_stamp_is_sorted_and_equal_for_equal_records_whatever_the_bytes() {
    let first = vec![
        stored(PADDLE_SCRIPT, "a", 2, false),
        stored(SCENE, "b", 1, false),
    ];
    let second = vec![
        stored(SCENE, "different bytes", 1, false),
        stored(PADDLE_SCRIPT, "also different", 2, true),
    ];
    let stamp = source_stamp(&first);
    assert_eq!(
        stamp.records.iter().map(|record| record.path.as_str()).collect::<Vec<_>>(),
        [SCENE, PADDLE_SCRIPT],
        "records sort by path"
    );
    assert_eq!(source_stamp(&first), source_stamp(&first));
    assert_ne!(
        source_stamp(&first),
        source_stamp(&second),
        "a deleted flip or a revision change is a different source"
    );
    assert_ne!(
        source_stamp(&[stored(SCENE, "b", 1, false)]),
        source_stamp(&[stored(SCENE, "b", 2, false)]),
        "a later store write advances the revision, so the stamps differ"
    );
}

#[test]
fn a_copy_overlays_edits_and_tombstones_and_lays_the_legacy_aliases() {
    let files = baseline_files();
    let reader = baseline_reader(&files, BUNDLE_ROOT);
    let baseline = Baseline::new(&reader);
    let source = SourceSnapshot {
        manifest: Some(source_manifest()),
        files: vec![
            stored(SCENE, "saved scene naming images/paddle_16px.png", 3, false),
            stored(BALL_SPRITE, "", 2, true),
            stored("assets/scripts/added.rhai", "added", 1, false),
        ],
    };

    let copied = copy_files(&descriptor(), &source, &baseline, "pong-classic", "v9").unwrap();
    let by_path: std::collections::HashMap<&str, &StoredFile> =
        copied.iter().map(|file| (file.path.as_str(), file)).collect();

    assert_eq!(
        copied.iter().map(|file| file.path.as_str()).collect::<Vec<_>>(),
        [
            "assets/images/paddle_16px.png",
            SCENE,
            "assets/scripts/added.rhai",
            PADDLE_SCRIPT,
            PADDLE_SPRITE,
        ],
        "every unmodified baseline file, the edit, the added file, the alias, no tombstone"
    );
    assert_eq!(by_path[SCENE].bytes, b"saved scene naming images/paddle_16px.png");
    assert_eq!(
        by_path["assets/images/paddle_16px.png"].bytes,
        b"bundle paddle",
        "the alias carries the bundle file's bytes"
    );
    assert!(!by_path.contains_key(BALL_SPRITE), "a tombstone removes the bundled file");
    assert!(copied.iter().all(|file| file.project == "pong-classic" && file.revision == 1));
}

#[test]
fn an_alias_keeps_bundle_bytes_when_its_replacement_is_overridden_or_tombstoned() {
    let files = baseline_files();
    let reader = baseline_reader(&files, BUNDLE_ROOT);
    let baseline = Baseline::new(&reader);
    for override_record in [
        stored(PADDLE_SPRITE, "the visitor's replacement", 2, false),
        stored(PADDLE_SPRITE, "", 2, true),
    ] {
        let source = SourceSnapshot {
            manifest: Some(source_manifest()),
            files: vec![
                stored(SCENE, "saved scene naming images/paddle_16px.png", 3, false),
                override_record,
            ],
        };
        let copied = copy_files(&descriptor(), &source, &baseline, "pong-classic", "v9").unwrap();
        let alias = copied
            .iter()
            .find(|file| file.path == "assets/images/paddle_16px.png")
            .expect("the old boot's alias survives a replacement-path edit");
        assert_eq!(alias.bytes, b"bundle paddle");
    }
}

#[test]
fn a_stored_record_at_an_old_key_owns_that_key_instead_of_its_alias() {
    let files = baseline_files();
    let reader = baseline_reader(&files, BUNDLE_ROOT);
    let baseline = Baseline::new(&reader);
    let source = SourceSnapshot {
        manifest: Some(source_manifest()),
        files: vec![
            stored(SCENE, "saved scene naming images/paddle_16px.png", 1, false),
            stored("assets/images/paddle_16px.png", "the visitor's own paddle", 1, false),
        ],
    };
    let copied = copy_files(&descriptor(), &source, &baseline, "pong-classic", "v9").unwrap();
    let alias = copied
        .iter()
        .find(|file| file.path == "assets/images/paddle_16px.png")
        .expect("the stored override is present");
    assert_eq!(alias.bytes, b"the visitor's own paddle");
}

#[test]
fn a_missing_baseline_file_fails_the_copy_whole() {
    let complete = baseline_files();
    let mut files = MemFs::default();
    for path in [SCENE, PADDLE_SCRIPT, BALL_SPRITE] {
        let key = format!("{BUNDLE_ROOT}/projects/pong/{path}");
        files.insert(key.clone(), complete.read(Path::new(&key)).unwrap());
    }
    let reader = baseline_reader(&files, BUNDLE_ROOT);
    let baseline = Baseline::new(&reader);
    let source = SourceSnapshot { manifest: Some(source_manifest()), files: vec![stored(SCENE, "s", 1, false)] };
    let error = copy_files(&descriptor(), &source, &baseline, "pong-classic", "v9").unwrap_err();
    assert!(error.contains(PADDLE_SPRITE), "{error}");
}

#[test]
fn descriptors_are_refused_before_anything_is_copied() {
    let bundled = bundled();
    let mut bad = descriptor();
    bad.target = "pong".to_string();
    assert!(validate_descriptors(&[bad], &bundled).unwrap_err().contains("bundled"));

    let mut bad = descriptor();
    bad.target = "Not A Slug".to_string();
    assert!(validate_descriptors(&[bad], &bundled).unwrap_err().contains("valid slug"));

    let mut bad = descriptor();
    bad.source = "nowhere".to_string();
    assert!(validate_descriptors(&[bad], &bundled).unwrap_err().contains("not bundled"));

    let mut bad = descriptor();
    bad.fresh = "nowhere".to_string();
    assert!(validate_descriptors(&[bad], &bundled).unwrap_err().contains("not bundled"));

    let mut bad = descriptor();
    bad.entry_scene = "assets/scripts/paddle.rhai".to_string();
    assert!(
        validate_descriptors(&[bad], &bundled)
            .unwrap_err()
            .contains("not a safe project-relative scene")
    );

    let mut bad = descriptor();
    bad.files.clear();
    assert!(validate_descriptors(&[bad], &bundled).unwrap_err().contains("no files"));

    let first = descriptor();
    let mut second = descriptor();
    second.target = "another-classic".to_string();
    assert!(
        validate_descriptors(&[first, second], &bundled)
            .unwrap_err()
            .contains("duplicate migration source")
    );
}

#[test]
fn the_entry_scene_is_the_manifests_when_live_and_the_sorted_first_otherwise() {
    let root = Path::new("/project");
    let only_entry = |candidate: &Path| candidate == Path::new("/project/assets/scenes/entry.scene.ron");
    assert_eq!(
        choose_entry_scene(
            root,
            Some("assets/scenes/entry.scene.ron"),
            only_entry,
            || Some(PathBuf::from("/project/assets/scenes/first.scene.ron"))
        ),
        Some(PathBuf::from("/project/assets/scenes/entry.scene.ron"))
    );
    assert_eq!(
        choose_entry_scene(
            root,
            Some("assets/scenes/tombstoned.scene.ron"),
            only_entry,
            || Some(PathBuf::from("/project/assets/scenes/first.scene.ron"))
        ),
        Some(PathBuf::from("/project/assets/scenes/first.scene.ron")),
        "a tombstoned entry scene falls back to the sorted first"
    );
    assert_eq!(
        choose_entry_scene(root, None, only_entry, || None),
        None,
        "a project with no scenes has no entry"
    );
}

#[test]
fn a_migrated_manifest_uses_the_merged_projects_sorted_first_live_scene() {
    let files = baseline_files();
    let reader = baseline_reader(&files, BUNDLE_ROOT);
    let baseline = Baseline::new(&reader);
    let added_scene = "assets/scenes/added.scene.ron";
    let source = SourceSnapshot {
        manifest: Some(source_manifest()),
        files: vec![stored(added_scene, "the scene the old URL opened", 1, false)],
    };
    let copied = copy_files(&descriptor(), &source, &baseline, "pong-classic", "v9").unwrap();
    let manifest = classic_manifest(&descriptor(), source_stamp(&source.files), "v9", &copied);
    assert_eq!(manifest.entry_scene.as_deref(), Some(added_scene));
    assert_eq!(copied_entry_scene(&copied).as_deref(), Some(added_scene));
}

#[test]
fn copied_entry_ignores_subfolders_and_other_ron_scenes_use_the_loader_fallback() {
    let files = baseline_files();
    let reader = baseline_reader(&files, BUNDLE_ROOT);
    let baseline = Baseline::new(&reader);

    let nested = SourceSnapshot {
        manifest: Some(source_manifest()),
        files: vec![stored("assets/scenes/backup/added.scene.ron", "nested", 1, false)],
    };
    let copied = copy_files(&descriptor(), &nested, &baseline, "pong-classic", "v9").unwrap();
    assert_eq!(copied_entry_scene(&copied).as_deref(), Some(SCENE));

    for added_scene in ["assets/scenes/added.ron", "assets/scenes/ADDED.RON"] {
        let source = SourceSnapshot {
            manifest: Some(source_manifest()),
            files: vec![stored(added_scene, "the direct scene the old URL opened", 1, false)],
        };
        let copied = copy_files(&descriptor(), &source, &baseline, "pong-classic", "v9").unwrap();
        assert_eq!(copied_entry_scene(&copied), None, "no nonstandard entry is stored");
        let mut copied_vfs = MemFs::default();
        for file in &copied {
            copied_vfs.insert(format!("/project/{}", file.path), file.bytes.clone());
        }
        let scenes = PathBuf::from("/project/assets/scenes");
        assert_eq!(
            choose_entry_scene(
                Path::new("/project"),
                None,
                |_| false,
                || copied_vfs.list_dir_files(&scenes, "ron").into_iter().next()
            ),
            Some(PathBuf::from("/project").join(added_scene)),
            "the unchanged loader fallback opens the plain or uppercase RON scene"
        );
    }
}

#[test]
fn only_a_safe_project_relative_scene_is_trusted() {
    assert!(safe_entry_scene("assets/scenes/main.scene.ron"));
    assert!(safe_entry_scene("assets/scenes/nested/other.scene.ron"));
    for unsafe_value in [
        "/playground/v8/assets/projects/examples/assets/scenes/x.scene.ron",
        "assets/../other.scene.ron",
        "assets/scenes/../../x.scene.ron",
        "assets\\scenes\\x.scene.ron",
        "assets/scripts/x.scene.ron",
        "assets/scenes/x.ron",
        "images/x.scene.ron",
    ] {
        assert!(!safe_entry_scene(unsafe_value), "{unsafe_value} must not be trusted");
    }
}

#[test]
fn an_unsafe_entry_scene_never_reaches_root_join_and_falls_back() {
    let root = Path::new("/project");
    let any_exists = |_candidate: &Path| true;
    assert_eq!(
        choose_entry_scene(
            root,
            Some("/playground/v8/assets/projects/examples/assets/scenes/x.scene.ron"),
            any_exists,
            || Some(PathBuf::from("/project/assets/scenes/first.scene.ron"))
        ),
        Some(PathBuf::from("/project/assets/scenes/first.scene.ron")),
        "an absolute value is ignored even when the joined path exists"
    );
    assert_eq!(
        choose_entry_scene(
            root,
            Some("assets/../other.scene.ron"),
            any_exists,
            || Some(PathBuf::from("/project/assets/scenes/first.scene.ron"))
        ),
        Some(PathBuf::from("/project/assets/scenes/first.scene.ron"))
    );
}
