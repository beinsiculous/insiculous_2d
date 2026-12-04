//! A boot that cannot read the store stops before it writes anything, and one that
//! can opens what it read. Every record here is written through the store's own `put`
//! or `replace_project`; the faults stand for what the browser's store hands back.

use common::vfs::MemFs;

use super::boot::{is_move_boot, memory_fallback_refusal, plan_boot, BootPlan, OpenedProject, MOVE_BOOT_STORAGE_REFUSAL};
use crate::migration::{Baseline, MigrationDescriptor};
use super::memory::MemoryStore;
use super::{ManifestList, ProjectStore, StoredFile, StoreError};
use crate::projects::{ProjectManifest, ProjectOrigin};

const BUNDLE_VERSION: &str = "v6";
const SCENE: &str = "assets/scenes/main.scene.ron";
const EVERY_SLUG: [&str; 5] = ["examples", "pong", "mine", "third", "lost"];

fn manifest(slug: &str, origin: ProjectOrigin) -> ProjectManifest {
    ProjectManifest::new(slug, slug.to_uppercase(), BUNDLE_VERSION, "", origin)
}

fn bundled() -> Vec<ProjectManifest> {
    vec![manifest("examples", ProjectOrigin::Bundled), manifest("pong", ProjectOrigin::Bundled)]
}

fn scene(slug: &str, bytes: &[u8]) -> StoredFile {
    StoredFile {
        project: slug.to_string(),
        path: SCENE.to_string(),
        bytes: bytes.to_vec(),
        revision: 0,
        bundle_version: BUNDLE_VERSION.to_string(),
        deleted: false,
    }
}

/// A visitor's store: an edit over the bundled pong, two imported projects, and the
/// files of an import an older release interrupted before its manifest.
fn visitors_store() -> MemoryStore {
    let store = MemoryStore::new();
    pollster::block_on(async {
        store.put(scene("pong", b"pong edited"), 0, &manifest("pong", ProjectOrigin::Bundled)).await.expect("pong saved");
        for slug in ["mine", "third"] {
            let mut imported = scene(slug, format!("{slug} imported").as_bytes());
            imported.revision = 1;
            store
                .replace_project(slug, vec![imported], manifest(slug, ProjectOrigin::Imported))
                .await
                .expect("imported");
        }
        store.put(scene("lost", b"half an import"), 0, &manifest("lost", ProjectOrigin::Imported)).await.expect("lost saved");
    });
    store.lose_manifest("lost");
    store
}

/// Everything the store holds, read with every fault lifted.
fn everything(store: &MemoryStore) -> (ManifestList, Vec<Vec<StoredFile>>) {
    store.clear_read_faults();
    pollster::block_on(async {
        let manifests = store.manifests().await.expect("manifests read");
        let mut records = Vec::new();
        for slug in EVERY_SLUG {
            records.push(store.load_project(slug).await.expect("records read"));
        }
        (manifests, records)
    })
}

fn boot(store: &MemoryStore, requested: Option<&str>) -> Result<BootPlan, String> {
    let no_files = |_source: &str, _path: &str| None;
    let baseline = crate::migration::Baseline::new(&no_files);
    pollster::block_on(plan_boot(store, &bundled(), requested, &[], &baseline, BUNDLE_VERSION))
}

fn opened(plan: Result<BootPlan, String>) -> OpenedProject {
    match plan {
        Ok(BootPlan::Open(project)) => *project,
        other => panic!("expected the project to open, got {other:?}"),
    }
}

fn stored_scene(project: &OpenedProject) -> Vec<u8> {
    project.stored_files.iter().find(|file| file.path == SCENE).expect("the stored scene").bytes.clone()
}

#[test]
fn a_failed_manifest_read_stops_the_boot_with_every_record_intact() {
    let store = visitors_store();
    let before = everything(&store);

    store.fail_manifest_reads();
    let stopped = boot(&store, Some("pong")).expect_err("a failed manifest read stops the boot");
    assert!(stopped.contains("could not be read"), "{stopped}");

    assert_eq!(everything(&store), before, "nothing swept, removed or redirected: the orphan is still there");
}

#[test]
fn a_failed_file_read_stops_the_boot_with_every_record_intact() {
    let store = visitors_store();
    let before = everything(&store);

    store.mark_file_undecodable("pong", SCENE);
    let stopped = boot(&store, Some("pong")).expect_err("an unreadable record of the opened project stops the boot");
    assert!(stopped.contains("\"pong\""), "{stopped}");

    assert_eq!(everything(&store), before, "the sweep never ran and the record kept its bytes");
}

#[test]
fn two_healthy_projects_beside_an_undecodable_manifest_both_open_and_its_files_survive() {
    let store = visitors_store();
    let before = everything(&store);
    store.mark_manifest_undecodable("third");

    let pong = opened(boot(&store, Some("pong")));
    assert_eq!(stored_scene(&pong), b"pong edited");
    let mine = opened(boot(&store, Some("mine")));
    assert_eq!(stored_scene(&mine), b"mine imported");
    assert_eq!(mine.stored_manifest.map(|manifest| manifest.origin), Some(ProjectOrigin::Imported));
    assert!(
        !mine.stored_manifests.iter().any(|manifest| manifest.slug == "third"),
        "the picker lists what decoded"
    );

    assert_eq!(
        everything(&store),
        before,
        "the third project's files survive, and no sweep ran while a manifest would not decode"
    );
}

#[test]
fn an_unknown_slug_while_a_manifest_will_not_decode_stops_instead_of_redirecting() {
    let store = visitors_store();
    let before = everything(&store);
    store.mark_manifest_undecodable("third");

    for requested in ["third", "nowhere"] {
        let stopped = boot(&store, Some(requested)).expect_err("the requested slug may be the undecodable one");
        assert!(stopped.contains(requested), "{stopped}");
    }

    assert_eq!(everything(&store), before);
}

#[test]
fn a_bundled_project_whose_own_manifest_will_not_decode_stops_the_boot_even_with_no_files() {
    let store = MemoryStore::new();
    pollster::block_on(store.replace_project("examples", Vec::new(), manifest("examples", ProjectOrigin::Bundled)))
        .expect("a manifest with no files");
    store.mark_manifest_undecodable("examples");

    for requested in [Some("examples"), None] {
        let stopped = boot(&store, requested).expect_err("a save here would lock the project out of every later boot");
        assert!(stopped.contains("\"examples\""), "{stopped}");
    }
    assert!(matches!(boot(&store, Some("pong")), Ok(BootPlan::Open(_))), "another bundled project still opens");
}

#[test]
fn stored_files_with_no_manifest_while_a_manifest_will_not_decode_stop_the_boot() {
    let store = visitors_store();
    store.lose_manifest("pong");
    let before = everything(&store);
    store.mark_manifest_undecodable("third");

    let stopped = boot(&store, Some("pong")).expect_err("pong's manifest may be the record that will not decode");
    assert!(stopped.contains("\"pong\""), "{stopped}");

    assert_eq!(everything(&store), before, "pong's files are not taken for an interrupted import");
}

#[test]
fn with_every_manifest_decoded_the_sweep_and_the_interrupted_import_removal_still_run() {
    let store = visitors_store();
    store.lose_manifest("pong");

    let pong = opened(boot(&store, Some("pong")));
    assert!(pong.stored_files.is_empty(), "an interrupted import loads the bundle only");

    let (manifests, records) = everything(&store);
    assert_eq!(
        manifests.manifests.iter().map(|manifest| manifest.slug.as_str()).collect::<Vec<_>>(),
        ["mine", "third"]
    );
    let count_of = |slug: &str| records[EVERY_SLUG.iter().position(|known| *known == slug).expect("listed")].len();
    assert_eq!(count_of("pong"), 0, "the interrupted import was removed");
    assert_eq!(count_of("lost"), 0, "the orphan was swept");
    assert_eq!((count_of("mine"), count_of("third")), (1, 1));
}

#[test]
fn an_unknown_slug_with_every_manifest_decoded_redirects_to_the_first_bundled_project() {
    let store = visitors_store();
    match boot(&store, Some("nowhere")) {
        Ok(BootPlan::Redirect(slug)) => assert_eq!(slug, "examples"),
        other => panic!("expected a redirect, got {other:?}"),
    }
    let first = opened(boot(&store, None));
    assert_eq!(first.slug, "examples", "no parameter opens the first bundled project");
}

#[test]
fn a_failed_sweep_stops_the_boot() {
    let store = visitors_store();
    let before = everything(&store);

    store.fail_sweeps();
    let stopped = boot(&store, Some("pong")).expect_err("the sweep's own failure stops the boot");
    assert!(stopped.contains("injected sweep failure"), "{stopped}");

    assert_eq!(everything(&store), before);
}

#[test]
fn a_move_boot_never_falls_back_to_the_memory_store() {
    assert!(is_move_boot(Some("1")));
    assert!(!is_move_boot(None));
    assert!(!is_move_boot(Some("0")));
    assert_eq!(memory_fallback_refusal(true), Some(MOVE_BOOT_STORAGE_REFUSAL));
    assert_eq!(memory_fallback_refusal(false), None, "an ordinary boot keeps today's fallback");
}

#[test]
fn a_record_that_will_not_decode_is_never_written_over_and_never_replaced() {
    let store = visitors_store();
    let before = everything(&store);
    store.mark_file_undecodable("pong", SCENE);

    let pong_manifest = manifest("pong", ProjectOrigin::Bundled);
    for base_revision in [0, 1] {
        let refused = pollster::block_on(store.put(scene("pong", b"over it"), base_revision, &pong_manifest));
        assert!(
            matches!(refused, Err(StoreError::Backend(_))),
            "an unknown revision is never read as absent or as a match: {refused:?}"
        );
    }
    let removed = pollster::block_on(store.remove_file("pong", SCENE, 1, &pong_manifest));
    assert!(matches!(removed, Err(StoreError::Backend(_))), "{removed:?}");
    let replaced = pollster::block_on(store.replace_project("pong", vec![scene("pong", b"import")], pong_manifest));
    assert!(matches!(replaced, Err(StoreError::Backend(_))), "{replaced:?}");

    assert_eq!(everything(&store), before);
}

// --- Migration boot ------------------------------------------------------

const MIGRATION_SCENE: &str = "assets/scenes/pong.scene.ron";
const BUNDLE_ROOT: &str = "/bundle";

fn migration_descriptor() -> MigrationDescriptor {
    MigrationDescriptor {
        target: "pong-classic".to_string(),
        source: "pong".to_string(),
        title: "Pong Classic".to_string(),
        fresh: "tong".to_string(),
        entry_scene: MIGRATION_SCENE.to_string(),
        files: vec![MIGRATION_SCENE.to_string()],
    }
}

fn migration_bundle() -> Vec<ProjectManifest> {
    vec![
        manifest("examples", ProjectOrigin::Bundled),
        manifest("pong", ProjectOrigin::Bundled),
        manifest("tong", ProjectOrigin::Bundled),
    ]
}

fn migration_baseline() -> MemFs {
    let mut files = MemFs::default();
    files.insert(
        format!("{BUNDLE_ROOT}/projects/pong/{MIGRATION_SCENE}"),
        b"SceneData(name: \"pong\", entities: [])".to_vec(),
    );
    files
}

fn boot_migrating(
    store: &MemoryStore,
    requested: &str,
    baseline_files: &MemFs,
) -> Result<BootPlan, String> {
    let read = |source: &str, path: &str| -> Option<Vec<u8>> {
        baseline_files
            .read(&std::path::PathBuf::from(format!("{BUNDLE_ROOT}/projects/{source}/{path}")))
            .ok()
    };
    let baseline = Baseline::new(&read);
    pollster::block_on(plan_boot(
        store,
        &migration_bundle(),
        Some(requested),
        &[migration_descriptor()],
        &baseline,
        BUNDLE_VERSION,
    ))
}

fn save_migration_source(store: &MemoryStore) {
    pollster::block_on(store.put(
        StoredFile {
            project: "pong".to_string(),
            path: MIGRATION_SCENE.to_string(),
            bytes: b"saved scene".to_vec(),
            revision: 0,
            bundle_version: BUNDLE_VERSION.to_string(),
            deleted: false,
        },
        0,
        &manifest("pong", ProjectOrigin::Bundled),
    ))
    .expect("the source saved");
}

#[test]
fn an_old_source_url_migrates_and_redirects_to_the_classic() {
    let store = MemoryStore::new();
    save_migration_source(&store);
    let source_before = pollster::block_on(store.source_snapshot("pong")).unwrap();

    match boot_migrating(&store, "pong", &migration_baseline()) {
        Ok(BootPlan::Redirect(slug)) => assert_eq!(slug, "pong-classic"),
        other => panic!("expected a redirect to the Classic, got {other:?}"),
    }
    let classic = pollster::block_on(store.source_snapshot("pong-classic")).unwrap();
    assert!(classic.manifest.as_ref().unwrap().self_contained);
    assert_eq!(
        classic
            .manifest
            .as_ref()
            .unwrap()
            .compatibility
            .as_ref()
            .unwrap()
            .source_slug,
        "pong"
    );
    assert_eq!(
        pollster::block_on(store.source_snapshot("pong")).unwrap(),
        source_before,
        "the source is unchanged by its migration"
    );
}

#[test]
fn an_old_source_url_with_no_saved_source_redirects_to_the_fresh_project() {
    let store = MemoryStore::new();
    match boot_migrating(&store, "pong", &migration_baseline()) {
        Ok(BootPlan::Redirect(slug)) => assert_eq!(slug, "tong"),
        other => panic!("expected a redirect to fresh Tong, got {other:?}"),
    }
    assert!(pollster::block_on(store.load_project("pong-classic")).unwrap().is_empty());
}

#[test]
fn a_manifest_less_target_and_its_files_survive_the_boot_instead_of_being_swept() {
    let store = MemoryStore::new();
    save_migration_source(&store);
    pollster::block_on(store.put(
        StoredFile {
            project: "pong-classic".to_string(),
            path: MIGRATION_SCENE.to_string(),
            bytes: b"an interrupted migration".to_vec(),
            revision: 0,
            bundle_version: BUNDLE_VERSION.to_string(),
            deleted: false,
        },
        0,
        &manifest("pong-classic", ProjectOrigin::Saved),
    ))
    .expect("the target's files");
    store.lose_manifest("pong-classic");

    match boot_migrating(&store, "pong", &migration_baseline()) {
        Ok(BootPlan::Redirect(slug)) => assert_eq!(slug, "tong", "an unfinished target is not opened"),
        other => panic!("expected a redirect to fresh Tong, got {other:?}"),
    }
    assert_eq!(
        pollster::block_on(store.load_project("pong-classic")).unwrap().len(),
        1,
        "integrity decisions precede the split between sweep and interrupted-import removal"
    );
}

#[test]
fn every_possible_recovery_slug_survives_the_orphan_sweep() {
    let store = MemoryStore::new();
    for slug in ["pong-recovered", "pong-recovered-4", "unrelated"] {
        pollster::block_on(store.put(
            StoredFile {
                project: slug.to_string(),
                path: MIGRATION_SCENE.to_string(),
                bytes: b"x".to_vec(),
                revision: 0,
                bundle_version: BUNDLE_VERSION.to_string(),
                deleted: false,
            },
            0,
            &manifest(slug, ProjectOrigin::Saved),
        ))
        .expect("saved");
        store.lose_manifest(slug);
    }

    boot_migrating(&store, "tong", &migration_baseline()).expect("fresh Tong boots");
    assert_eq!(pollster::block_on(store.load_project("pong-recovered")).unwrap().len(), 1);
    assert_eq!(pollster::block_on(store.load_project("pong-recovered-4")).unwrap().len(), 1);
    assert!(
        pollster::block_on(store.load_project("unrelated")).unwrap().is_empty(),
        "the sweep still removes ordinary orphans"
    );
}

#[test]
fn fresh_tong_opens_while_the_source_cannot_be_read_and_an_existing_classic_still_opens() {
    let store = MemoryStore::new();
    save_migration_source(&store);
    store.mark_file_undecodable("pong", MIGRATION_SCENE);

    let plan = boot_migrating(&store, "tong", &migration_baseline()).expect("Tong opens");
    let tong = opened(Ok(plan));
    assert_eq!(tong.slug, "tong");

    match boot_migrating(&store, "pong", &migration_baseline()) {
        Ok(BootPlan::Redirect(slug)) => assert_eq!(slug, "tong", "no Classic can be made"),
        other => panic!("expected fresh Tong, got {other:?}"),
    }
}

#[test]
fn fresh_and_unrelated_boots_read_no_legacy_state_or_baseline() {
    let store = MemoryStore::new();
    save_migration_source(&store);
    let files = migration_baseline();
    let baseline_reads = std::cell::Cell::new(0);
    let read = |source: &str, path: &str| -> Option<Vec<u8>> {
        baseline_reads.set(baseline_reads.get() + 1);
        files
            .read(&std::path::PathBuf::from(format!("{BUNDLE_ROOT}/projects/{source}/{path}")))
            .ok()
    };
    let baseline = Baseline::new(&read);

    for requested in ["tong", "examples"] {
        store.clear_source_snapshot_reads();
        baseline_reads.set(0);
        pollster::block_on(plan_boot(
            &store,
            &migration_bundle(),
            Some(requested),
            &[migration_descriptor()],
            &baseline,
            BUNDLE_VERSION,
        ))
        .expect("an ordinary project opens");
        assert_eq!(
            store.source_snapshot_reads(),
            0,
            "{requested} makes no legacy snapshot read"
        );
        assert_eq!(baseline_reads.get(), 0, "{requested} reads no baseline file");
    }
}

#[test]
fn a_source_or_target_request_reads_legacy_state_and_the_picker_refresh_does_too() {
    let store = MemoryStore::new();
    save_migration_source(&store);
    let files = migration_baseline();
    let baseline_reads = std::cell::Cell::new(0);
    let read = |source: &str, path: &str| -> Option<Vec<u8>> {
        baseline_reads.set(baseline_reads.get() + 1);
        files
            .read(&std::path::PathBuf::from(format!("{BUNDLE_ROOT}/projects/{source}/{path}")))
            .ok()
    };
    let baseline = Baseline::new(&read);

    store.clear_source_snapshot_reads();
    baseline_reads.set(0);
    pollster::block_on(plan_boot(
        &store,
        &migration_bundle(),
        Some("pong"),
        &[migration_descriptor()],
        &baseline,
        BUNDLE_VERSION,
    ))
    .expect("the old source boot runs");
    assert!(store.source_snapshot_reads() >= 2, "target and source were read");
    assert!(baseline_reads.get() > 0, "the migration read its baseline");

    store.clear_source_snapshot_reads();
    baseline_reads.set(0);
    let states = pollster::block_on(crate::migration::migration_states(
        &store,
        &[migration_descriptor()],
        &baseline,
    ));
    assert_eq!(states.len(), 1);
    assert!(store.source_snapshot_reads() >= 2, "the picker refresh reads both projects");
    assert!(baseline_reads.get() > 0);
}

#[test]
fn a_healthy_target_request_opens_without_reading_its_source() {
    let store = MemoryStore::new();
    save_migration_source(&store);
    let files = migration_baseline();
    let read = |source: &str, path: &str| -> Option<Vec<u8>> {
        files
            .read(&std::path::PathBuf::from(format!("{BUNDLE_ROOT}/projects/{source}/{path}")))
            .ok()
    };
    let baseline = Baseline::new(&read);
    let states = pollster::block_on(crate::migration::migration_states(
        &store,
        &[migration_descriptor()],
        &baseline,
    ));
    pollster::block_on(crate::migration::boot_migration(
        &store,
        &states,
        "pong",
        &baseline,
        BUNDLE_VERSION,
    ))
    .expect("the migration");

    // A Classic exists now; requesting it must not read the source again.
    let target_state = pollster::block_on(crate::migration::migration_state(
        &store,
        &migration_descriptor(),
        &baseline,
        false,
    ));
    store.clear_source_snapshot_reads();
    assert_eq!(
        pollster::block_on(crate::migration::boot_migration(
            &store,
            &[target_state],
            "pong-classic",
            &baseline,
            BUNDLE_VERSION,
        )),
        Ok(crate::migration::MigrationBoot::Ordinary)
    );
    assert_eq!(
        store.source_snapshot_reads(),
        0,
        "the decision used the target snapshot it was handed and read no source"
    );
}
