//! Boot decisions, picker rows and archive destinations.

use super::*;
fn boot(
    store: &MemoryStore,
    states: &[MigrationState],
    requested: &str,
    baseline: &Baseline<'_>,
) -> Result<MigrationBoot, String> {
    pollster::block_on(boot_migration(store, states, requested, baseline, "v9"))
}

fn states_for(store: &MemoryStore, baseline: &Baseline<'_>) -> Vec<MigrationState> {
    pollster::block_on(migration_states(store, &[descriptor()], baseline))
}

fn occupy(store: &MemoryStore, slug: &str) {
    pollster::block_on(store.put(
        StoredFile {
            project: slug.to_string(),
            path: SCENE.to_string(),
            bytes: b"an occupant".to_vec(),
            revision: 0,
            bundle_version: "v9".to_string(),
            deleted: false,
        },
        0,
        &ProjectManifest::new(slug, slug, "v9", "", ProjectOrigin::Saved),
    ))
    .expect("occupied");
}

#[test]
fn an_old_source_url_with_no_saved_data_redirects_to_the_fresh_project() {
    let store = MemoryStore::new();
    let files = baseline_files();
    let reader = baseline_reader(&files, BUNDLE_ROOT);
    let baseline = Baseline::new(&reader);
    let states = states_for(&store, &baseline);

    assert_eq!(
        boot(&store, &states, "pong", &baseline),
        Ok(MigrationBoot::Redirect("tong".to_string()))
    );
    assert_eq!(
        pollster::block_on(store.source_snapshot("pong-classic")).unwrap(),
        SourceSnapshot::default(),
        "no Classic is created"
    );
}

#[test]
fn a_saved_source_migrates_once_then_opens_its_existing_classic() {
    let store = MemoryStore::new();
    save_source(&store, source_after_edit());
    let before = pollster::block_on(store.source_snapshot("pong")).unwrap();
    let files = baseline_files();
    let reader = baseline_reader(&files, BUNDLE_ROOT);
    let baseline = Baseline::new(&reader);

    let states = states_for(&store, &baseline);
    assert!(states[0].source_saved);
    assert!(states[0].status().needs_migration);
    assert_eq!(
        boot(&store, &states, "pong", &baseline),
        Ok(MigrationBoot::Redirect("pong-classic".to_string()))
    );

    let classic = pollster::block_on(store.source_snapshot("pong-classic")).unwrap();
    let manifest = classic.manifest.clone().expect("the Classic manifest");
    assert!(manifest.self_contained);
    assert_eq!(manifest.entry_scene.as_deref(), Some(SCENE));
    let compatibility = manifest.compatibility.expect("the source relationship");
    assert_eq!(compatibility.source_slug, "pong");
    assert_eq!(compatibility.consumed, Some(source_stamp(&before.files)));
    assert!(!compatibility.suppressed);
    assert_eq!(
        files_of(&classic),
        [
            "assets/images/ball_8px.png",
            "assets/images/paddle_16px.png",
            SCENE,
            PADDLE_SCRIPT,
            PADDLE_SPRITE,
        ],
        "the saved edits and selected aliases use baseline bytes even when a replacement is tombstoned"
    );

    let classic_before = classic;
    let states = states_for(&store, &baseline);
    assert!(!states[0].status().needs_migration);
    assert!(!states[0].status().recovery_available, "the source is unchanged");
    assert_eq!(
        boot(&store, &states, "pong", &baseline),
        Ok(MigrationBoot::Redirect("pong-classic".to_string()))
    );
    assert_eq!(
        pollster::block_on(store.source_snapshot("pong-classic")).unwrap(),
        classic_before,
        "a second request never rewrites the Classic"
    );
    assert_eq!(
        pollster::block_on(store.source_snapshot("pong")).unwrap(),
        before,
        "the source is byte-for-byte unchanged"
    );
}

#[test]
fn a_later_source_write_is_noticeable_and_recoverable_as_another_copy() {
    let store = MemoryStore::new();
    save_source(&store, source_after_edit());
    let files = baseline_files();
    let reader = baseline_reader(&files, BUNDLE_ROOT);
    let baseline = Baseline::new(&reader);
    let states = states_for(&store, &baseline);
    boot(&store, &states, "pong", &baseline).unwrap();
    let classic_before = pollster::block_on(store.source_snapshot("pong-classic")).unwrap();

    // A tab left open saves the source again.
    pollster::block_on(store.put(stored(SCENE, "newer scene", 0, false), 1, &source_manifest()))
        .expect("the source advances");
    let before = pollster::block_on(store.source_snapshot("pong")).unwrap();

    let states = states_for(&store, &baseline);
    assert!(states[0].status().recovery_available, "changed source offers recovery");
    assert_eq!(
        boot(&store, &states, "pong", &baseline),
        Ok(MigrationBoot::Redirect("pong-classic".to_string())),
        "the old URL still opens the existing Classic"
    );
    assert_eq!(
        pollster::block_on(store.source_snapshot("pong-classic")).unwrap(),
        classic_before,
        "the Classic is untouched by a changed source"
    );
    assert_eq!(
        pollster::block_on(store.source_snapshot("pong")).unwrap(),
        before,
        "the source keeps its bytes"
    );
}

#[test]
fn a_reset_suppresses_automatic_migration_and_keeps_the_source() {
    let store = MemoryStore::new();
    save_source(&store, source_after_edit());
    let files = baseline_files();
    let reader = baseline_reader(&files, BUNDLE_ROOT);
    let baseline = Baseline::new(&reader);
    let states = states_for(&store, &baseline);
    boot(&store, &states, "pong", &baseline).unwrap();
    let source_before = pollster::block_on(store.source_snapshot("pong")).unwrap();

    let mut marker = ProjectManifest::new(
        "pong-classic",
        "Pong Classic",
        "v9",
        "",
        ProjectOrigin::Saved,
    );
    marker.self_contained = true;
    marker.entry_scene = Some(SCENE.to_string());
    marker.compatibility = Some(ProjectCompatibility {
        source_slug: "pong".to_string(),
        consumed: Some(source_stamp(&source_before.files)),
        recovered: None,
        suppressed: true,
    });
    pollster::block_on(store.replace_project("pong-classic", Vec::new(), marker)).unwrap();

    let states = states_for(&store, &baseline);
    assert!(states[0].suppressed);
    assert_eq!(
        boot(&store, &states, "pong", &baseline),
        Ok(MigrationBoot::Redirect("tong".to_string())),
        "a suppressed source never resurrects its Classic"
    );
    assert_eq!(
        boot(&store, &states, "pong-classic", &baseline),
        Ok(MigrationBoot::Redirect("tong".to_string()))
    );
    let target = pollster::block_on(store.source_snapshot("pong-classic")).unwrap();
    assert!(target.files.is_empty(), "the suppression marker holds no files");
    assert_eq!(
        pollster::block_on(store.source_snapshot("pong")).unwrap(),
        source_before
    );
}

#[test]
fn a_requested_classic_with_an_unreadable_source_opens_ordinarily() {
    let store = MemoryStore::new();
    save_source(&store, source_after_edit());
    let files = baseline_files();
    let reader = baseline_reader(&files, BUNDLE_ROOT);
    let baseline = Baseline::new(&reader);
    let states = states_for(&store, &baseline);
    boot(&store, &states, "pong", &baseline).unwrap();

    store.mark_file_undecodable("pong", SCENE);
    let states = states_for(&store, &baseline);
    assert!(!states[0].source_available);
    assert_eq!(
        boot(&store, &states, "pong-classic", &baseline),
        Ok(MigrationBoot::Ordinary),
        "the decoded Classic opens instead of redirecting to itself"
    );
    assert_ne!(
        boot(&store, &states, "pong-classic", &baseline),
        Ok(MigrationBoot::Redirect("pong-classic".to_string()))
    );
}

#[test]
fn a_requested_or_sourced_classic_with_an_unreadable_target_stops_without_writes() {
    let store = MemoryStore::new();
    save_source(&store, source_after_edit());
    let files = baseline_files();
    let reader = baseline_reader(&files, BUNDLE_ROOT);
    let baseline = Baseline::new(&reader);
    let states = states_for(&store, &baseline);
    boot(&store, &states, "pong", &baseline).unwrap();
    let source_before = pollster::block_on(store.source_snapshot("pong")).unwrap();
    let target_before = pollster::block_on(store.source_snapshot("pong-classic")).unwrap();

    store.mark_file_undecodable("pong-classic", SCENE);
    let states = states_for(&store, &baseline);
    assert!(!states[0].target_available);
    for requested in ["pong-classic", "pong"] {
        let stopped = boot(&store, &states, requested, &baseline)
            .expect_err("an unreadable target is not absent");
        assert!(stopped.contains("pong-classic"), "{stopped}");
    }

    store.clear_read_faults();
    assert_eq!(
        pollster::block_on(store.source_snapshot("pong-classic")).unwrap(),
        target_before,
        "the target kept every record"
    );
    assert_eq!(
        pollster::block_on(store.source_snapshot("pong")).unwrap(),
        source_before,
        "and the source was never touched by a failed decision"
    );

    // The same stop when the manifest itself, rather than a file record, will not decode.
    store.mark_manifest_undecodable("pong-classic");
    let states = states_for(&store, &baseline);
    assert!(!states[0].target_available);
    for requested in ["pong-classic", "pong"] {
        assert!(boot(&store, &states, requested, &baseline).is_err());
    }
    store.clear_read_faults();
    assert_eq!(
        pollster::block_on(store.source_snapshot("pong-classic")).unwrap(),
        target_before
    );
}

#[test]
fn a_file_only_target_request_redirects_fresh_and_keeps_its_records() {
    let store = MemoryStore::new();
    save_source(&store, source_after_edit());
    occupy(&store, "pong-classic");
    store.lose_manifest("pong-classic");
    let files = baseline_files();
    let reader = baseline_reader(&files, BUNDLE_ROOT);
    let baseline = Baseline::new(&reader);
    let states = states_for(&store, &baseline);

    assert_eq!(
        boot(&store, &states, "pong-classic", &baseline),
        Ok(MigrationBoot::Redirect("tong".to_string()))
    );
    assert_eq!(
        pollster::block_on(store.load_project("pong-classic")).unwrap().len(),
        1,
        "the unfinished target's records survive"
    );
}

#[test]
fn an_unreadable_source_keeps_an_existing_classic_and_otherwise_redirects_fresh() {
    let store = MemoryStore::new();
    save_source(&store, source_after_edit());
    let files = baseline_files();
    let reader = baseline_reader(&files, BUNDLE_ROOT);
    let baseline = Baseline::new(&reader);
    let states = states_for(&store, &baseline);
    boot(&store, &states, "pong", &baseline).unwrap();

    store.mark_file_undecodable("pong", SCENE);
    let states = states_for(&store, &baseline);
    assert!(!states[0].source_available);
    assert!(states[0].status().unavailable_reason.is_some());
    assert_eq!(
        boot(&store, &states, "pong", &baseline),
        Ok(MigrationBoot::Redirect("pong-classic".to_string())),
        "the existing Classic still opens"
    );

    // With no Classic, the same unreadable source sends the visitor to fresh Tong.
    let empty = MemoryStore::new();
    save_source(&empty, source_after_edit());
    empty.mark_file_undecodable("pong", SCENE);
    let states = states_for(&empty, &baseline);
    assert_eq!(
        boot(&empty, &states, "pong", &baseline),
        Ok(MigrationBoot::Redirect("tong".to_string()))
    );
    assert_eq!(
        pollster::block_on(empty.source_snapshot("pong-classic")).unwrap(),
        SourceSnapshot::default()
    );
}

#[test]
fn an_incomplete_baseline_migrates_nothing_and_changes_nothing() {
    let store = MemoryStore::new();
    save_source(&store, source_after_edit());
    let source_before = pollster::block_on(store.source_snapshot("pong")).unwrap();

    let complete = baseline_files();
    let mut files = MemFs::default();
    for path in [SCENE, PADDLE_SCRIPT, BALL_SPRITE] {
        let key = format!("{BUNDLE_ROOT}/projects/pong/{path}");
        files.insert(key.clone(), complete.read(Path::new(&key)).unwrap());
    }
    let reader = baseline_reader(&files, BUNDLE_ROOT);
    let baseline = Baseline::new(&reader);

    let states = states_for(&store, &baseline);
    assert!(!states[0].baseline_available);
    assert_eq!(
        boot(&store, &states, "pong", &baseline),
        Ok(MigrationBoot::Redirect("tong".to_string()))
    );
    assert_eq!(
        pollster::block_on(store.source_snapshot("pong-classic")).unwrap(),
        SourceSnapshot::default()
    );
    assert_eq!(
        pollster::block_on(store.source_snapshot("pong")).unwrap(),
        source_before
    );
}

#[test]
fn a_save_between_two_migrators_is_kept_by_the_loser() {
    let store = MemoryStore::new();
    save_source(&store, source_after_edit());
    let files = baseline_files();
    let reader = baseline_reader(&files, BUNDLE_ROOT);
    let baseline = Baseline::new(&reader);
    let source = pollster::block_on(store.source_snapshot("pong")).unwrap();
    // States captured while the target is absent: the second migrator tries to create.
    let stale_states = states_for(&store, &baseline);
    assert!(!stale_states[0].target_exists);

    // The first migrator creates the Classic.
    assert_eq!(
        boot(&store, &stale_states, "pong", &baseline),
        Ok(MigrationBoot::Redirect("pong-classic".to_string()))
    );

    // An edit lands at the Classic's revision before the second migrator tries.
    let classic = pollster::block_on(store.source_snapshot("pong-classic")).unwrap();
    let scene_revision = classic
        .files
        .iter()
        .find(|file| file.path == SCENE)
        .unwrap()
        .revision;
    pollster::block_on(store.put(
        StoredFile {
            project: "pong-classic".to_string(),
            path: SCENE.to_string(),
            bytes: b"an edit the loser must not lose".to_vec(),
            revision: 0,
            bundle_version: "v9".to_string(),
            deleted: false,
        },
        scene_revision,
        &classic.manifest.clone().unwrap(),
    ))
    .expect("the intervening save lands");

    // The second create with the stale state meets AlreadyExists, not the early return.
    let files = copy_files(&descriptor(), &source, &baseline, "pong-classic", "v9").unwrap();
    let manifest = classic_manifest(&descriptor(), source_stamp(&source.files), "v9", &files);
    assert_eq!(
        pollster::block_on(store.create_project_if_absent(files, manifest)),
        Ok(crate::store::CreateOutcome::AlreadyExists)
    );
    assert_eq!(
        boot(&store, &stale_states, "pong", &baseline),
        Ok(MigrationBoot::Redirect("pong-classic".to_string())),
        "the loser opens the winner"
    );
    let after = pollster::block_on(store.source_snapshot("pong-classic")).unwrap();
    let scene = after.files.iter().find(|file| file.path == SCENE).unwrap();
    assert_eq!(scene.bytes, b"an edit the loser must not lose");
    assert_eq!(
        pollster::block_on(store.source_snapshot("pong")).unwrap(),
        source,
        "and the source stays exactly as it was"
    );
}


#[test]
fn a_failed_conditional_create_changes_nothing_and_never_creates_fresh_tong() {
    let store = MemoryStore::new();
    save_source(&store, source_after_edit());
    let source_before = pollster::block_on(store.source_snapshot("pong")).unwrap();
    let files = baseline_files();
    let reader = baseline_reader(&files, BUNDLE_ROOT);
    let baseline = Baseline::new(&reader);
    let states = states_for(&store, &baseline);

    store.fail_after(0);
    assert_eq!(
        boot(&store, &states, "pong", &baseline),
        Ok(MigrationBoot::Redirect("tong".to_string())),
        "a failed create sends the visitor to the fresh project"
    );

    assert_eq!(
        pollster::block_on(store.source_snapshot("pong-classic")).unwrap(),
        SourceSnapshot::default(),
        "the target is absent, not partial"
    );
    assert_eq!(
        pollster::block_on(store.source_snapshot("pong")).unwrap(),
        source_before,
        "the source is byte-for-byte unchanged"
    );
    let manifests = pollster::block_on(store.manifests()).unwrap();
    assert!(
        !manifests.manifests.iter().any(|manifest| manifest.slug == "tong"),
        "no fresh-Tong manifest is created as a side effect"
    );
}
