//! Explicit Classic reset: an empty suppression marker, never the source's bytes.

use std::path::PathBuf;

use common::vfs::MemFs;

use super::reset_project;
use crate::migration::{boot_migration, migration_states, Baseline, MigrationBoot, MigrationDescriptor};
use crate::projects::ProjectOrigin;
use crate::store::memory::MemoryStore;
use crate::store::{ProjectStore, StoredFile};

const ROOT: &str = "/bundle";
const SCENE: &str = "assets/scenes/pong.scene.ron";

fn descriptor() -> MigrationDescriptor {
    MigrationDescriptor {
        target: "pong-classic".to_string(),
        source: "pong".to_string(),
        title: "Pong Classic".to_string(),
        fresh: "tong".to_string(),
        entry_scene: SCENE.to_string(),
        files: vec![SCENE.to_string()],
    }
}

fn source_manifest() -> crate::projects::ProjectManifest {
    crate::projects::ProjectManifest::new("pong", "Pong", "v9", "hash", ProjectOrigin::Bundled)
}

fn baseline() -> MemFs {
    let mut files = MemFs::default();
    files.insert(
        format!("{ROOT}/projects/pong/{SCENE}"),
        b"SceneData(name: \"pong\", entities: [])".to_vec(),
    );
    files
}

fn reader<'a>(files: &'a MemFs) -> impl Fn(&str, &str) -> Option<Vec<u8>> + 'a {
    move |source, path| {
        files
            .read(&PathBuf::from(format!("{ROOT}/projects/{source}/{path}")))
            .ok()
    }
}

fn saved_scene(bytes: &[u8]) -> StoredFile {
    StoredFile {
        project: "pong".to_string(),
        path: SCENE.to_string(),
        bytes: bytes.to_vec(),
        revision: 0,
        bundle_version: "v9".to_string(),
        deleted: false,
    }
}

/// A store with a saved source and a migrated Classic.
fn migrated() -> MemoryStore {
    let store = MemoryStore::new();
    pollster::block_on(async {
        store.put(saved_scene(b"saved"), 0, &source_manifest()).await.expect("source saved");
        let files = baseline();
        let read = reader(&files);
        let baseline = Baseline::new(&read);
        let states = migration_states(&store, &[descriptor()], &baseline).await;
        boot_migration(&store, &states, "pong", &baseline, "v9").await.unwrap();
    });
    store
}

#[test]
fn resetting_the_classic_writes_an_empty_suppression_marker_and_keeps_the_source() {
    let store = migrated();
    let source_before = pollster::block_on(store.source_snapshot("pong")).unwrap();
    pollster::block_on(reset_project(&store, "pong-classic", &[descriptor()], "v9"))
        .expect("the reset");

    let target = pollster::block_on(store.source_snapshot("pong-classic")).unwrap();
    assert!(target.files.is_empty(), "an explicit reset keeps no Classic files");
    let manifest = target.manifest.expect("the suppression marker");
    assert!(manifest.self_contained);
    assert_eq!(manifest.entry_scene.as_deref(), Some(SCENE));
    let compatibility = manifest.compatibility.clone().expect("the relationship");
    assert_eq!(compatibility.source_slug, "pong");
    assert!(compatibility.suppressed);
    assert_eq!(
        pollster::block_on(store.source_snapshot("pong")).unwrap(),
        source_before,
        "the source's bytes and revisions are preserved"
    );

    // A later save to the target keeps the marker's suppression.
    pollster::block_on(store.put(
        StoredFile {
            project: "pong-classic".to_string(),
            path: SCENE.to_string(),
            bytes: b"a new save".to_vec(),
            revision: 0,
            bundle_version: "v9".to_string(),
            deleted: false,
        },
        0,
        &manifest,
    ))
    .expect("a save over the marker");
    let after_save = pollster::block_on(store.source_snapshot("pong-classic")).unwrap();
    assert!(
        after_save
            .manifest
            .as_ref()
            .unwrap()
            .compatibility
            .as_ref()
            .unwrap()
            .suppressed
    );
}

#[test]
fn a_suppressed_source_never_auto_migrates_again_but_a_stale_write_changes_nothing() {
    let store = migrated();
    pollster::block_on(reset_project(&store, "pong-classic", &[descriptor()], "v9")).unwrap();
    let source_before = pollster::block_on(store.source_snapshot("pong")).unwrap();

    // A tab left open writes the source after the reset.
    pollster::block_on(store.put(saved_scene(b"stale tab"), 1, &source_manifest()))
        .expect("the stale source write lands on the source");
    let files = baseline();
    let read = reader(&files);
    let baseline = Baseline::new(&read);
    let (states, outcome) = pollster::block_on(async {
        let states = migration_states(&store, &[descriptor()], &baseline).await;
        let outcome = boot_migration(&store, &states, "pong", &baseline, "v9").await;
        (states, outcome)
    });
    assert!(states[0].suppressed);
    assert_eq!(
        outcome,
        Ok(MigrationBoot::Redirect("tong".to_string())),
        "the source never resurrects its Classic"
    );
    let target = pollster::block_on(store.source_snapshot("pong-classic")).unwrap();
    assert!(target.files.is_empty(), "no files were migrated back");
    assert_ne!(
        pollster::block_on(store.source_snapshot("pong")).unwrap(),
        source_before,
        "the stale write is on the source, where it belongs"
    );
    assert!(states[0].status().recovery_available, "the newer source can still be copied explicitly");
}

#[test]
fn resetting_a_target_that_was_never_created_still_suppresses_it() {
    let store = MemoryStore::new();
    pollster::block_on(store.put(saved_scene(b"saved"), 0, &source_manifest())).unwrap();
    pollster::block_on(reset_project(&store, "pong-classic", &[descriptor()], "v9"))
        .expect("the marker is written even with no Classic yet");

    let target = pollster::block_on(store.source_snapshot("pong-classic")).unwrap();
    assert!(target.files.is_empty());
    assert!(
        target
            .manifest
            .unwrap()
            .compatibility
            .unwrap()
            .suppressed
    );
    let files = baseline();
    let read = reader(&files);
    let baseline = Baseline::new(&read);
    let outcome = pollster::block_on(async {
        let states = migration_states(&store, &[descriptor()], &baseline).await;
        boot_migration(&store, &states, "pong", &baseline, "v9").await
    });
    assert_eq!(outcome, Ok(MigrationBoot::Redirect("tong".to_string())));
}

#[test]
fn an_ordinary_project_reset_still_removes_it() {
    let store = MemoryStore::new();
    pollster::block_on(async {
        store
            .put(
                StoredFile {
                    project: "mine".to_string(),
                    path: "assets/scenes/main.scene.ron".to_string(),
                    bytes: b"mine".to_vec(),
                    revision: 0,
                    bundle_version: "v9".to_string(),
                    deleted: false,
                },
                0,
                &crate::projects::ProjectManifest::new(
                    "mine",
                    "Mine",
                    "v9",
                    "",
                    ProjectOrigin::Imported,
                ),
            )
            .await
            .expect("saved");
        reset_project(&store, "mine", &[descriptor()], "v9").await.expect("reset");
    });
    assert!(pollster::block_on(store.source_snapshot("mine")).unwrap().files.is_empty());
    assert!(pollster::block_on(store.manifests()).unwrap().manifests.is_empty());
}

#[test]
fn a_reset_classic_still_offers_an_explicit_recovery_copy() {
    use super::super::recovery::{recover_source_copy, recovery_plan};

    let store = migrated();
    pollster::block_on(reset_project(&store, "pong-classic", &[descriptor()], "v9")).unwrap();
    let files = baseline();
    let read = reader(&files);
    let baseline = Baseline::new(&read);
    let plan = recovery_plan("tong", "pong-classic", &[descriptor()])
        .expect("fresh Tong exposes the explicit action");

    let destination = pollster::block_on(recover_source_copy(&store, &plan, "v9", &baseline))
        .expect("a newer source write can still be copied explicitly");
    assert_eq!(destination, "pong-recovered");
    let recovered = pollster::block_on(store.source_snapshot(&destination)).unwrap();
    assert!(!recovered.files.is_empty());
    let target = pollster::block_on(store.source_snapshot("pong-classic")).unwrap();
    assert!(target.files.is_empty(), "the suppressed Classic stays empty");
    assert!(
        target
            .manifest
            .unwrap()
            .compatibility
            .unwrap()
            .suppressed,
        "and stays suppressed"
    );
}

#[test]
fn a_failed_classic_reset_changes_neither_project() {
    let store = migrated();
    let source_before = pollster::block_on(store.source_snapshot("pong")).unwrap();
    let target_before = pollster::block_on(store.source_snapshot("pong-classic")).unwrap();
    store.mark_file_undecodable("pong-classic", SCENE);

    assert!(
        pollster::block_on(reset_project(&store, "pong-classic", &[descriptor()], "v9")).is_err(),
        "an unreadable target record refuses the reset"
    );
    store.clear_read_faults();
    assert_eq!(
        pollster::block_on(store.source_snapshot("pong")).unwrap(),
        source_before,
        "the source is unchanged by a failed reset"
    );
    assert_eq!(
        pollster::block_on(store.source_snapshot("pong-classic")).unwrap(),
        target_before,
        "the Classic is unchanged by a failed reset"
    );
}
