//! Direct recovery copies: a normal editable project, no archive limit, no source write,
//! and the notice-bearing manifest selected by the page's `target`.

use std::path::PathBuf;

use common::vfs::MemFs;

use super::{recover_source_copy, recovery_plan, RecoveryPlan};
use crate::bridge::project_ops::reset_project;
use crate::migration::{
    classic_manifest, copy_files, migration_states, boot_migration, source_stamp, Baseline,
    MigrationBoot, MigrationDescriptor,
};
use crate::projects::{ProjectManifest, ProjectOrigin};
use crate::store::memory::MemoryStore;
use crate::store::{ProjectStore, SourceSnapshot, StoredFile};

const ROOT: &str = "/bundle";
const SCENE: &str = "assets/scenes/pong.scene.ron";

fn descriptor() -> MigrationDescriptor {
    MigrationDescriptor {
        target: "pong-classic".to_string(),
        source: "pong".to_string(),
        title: "Pong Classic".to_string(),
        fresh: "tong".to_string(),
        entry_scene: SCENE.to_string(),
        files: vec![SCENE.to_string(), "assets/sprites/ball_8px.png".to_string()],
    }
}

fn source_manifest() -> ProjectManifest {
    ProjectManifest::new("pong", "Pong", "v9", "hash", ProjectOrigin::Bundled)
}

fn baseline() -> MemFs {
    let mut files = MemFs::default();
    files.insert(
        format!("{ROOT}/projects/pong/{SCENE}"),
        b"SceneData(name: \"pong\", entities: [])".to_vec(),
    );
    files.insert(
        format!("{ROOT}/projects/pong/assets/sprites/ball_8px.png"),
        b"ball".to_vec(),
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

fn saved_scene(bytes: &[u8], revision: u64) -> StoredFile {
    StoredFile {
        project: "pong".to_string(),
        path: SCENE.to_string(),
        bytes: bytes.to_vec(),
        revision,
        bundle_version: "v9".to_string(),
        deleted: false,
    }
}

fn plan(active_slug: &str) -> RecoveryPlan {
    recovery_plan(active_slug, "pong-classic", &[descriptor()]).expect("the recovery plan")
}

/// A store with a saved source and its Classic, made through the ordinary migration.
fn migrants(edit: &[u8]) -> MemoryStore {
    let store = MemoryStore::new();
    pollster::block_on(async {
        store.put(saved_scene(edit, 0), 0, &source_manifest()).await.expect("source saved");
        let files = baseline();
        let read = reader(&files);
        let baseline = Baseline::new(&read);
        let states = migration_states(&store, &[descriptor()], &baseline).await;
        assert_eq!(
            boot_migration(&store, &states, "pong", &baseline, "v9").await,
            Ok(MigrationBoot::Redirect("pong-classic".to_string()))
        );
    });
    store
}

#[test]
fn a_recovery_copy_is_a_normal_complete_project_and_clears_the_notice() {
    let store = migrants(b"first edit");
    let source_before = pollster::block_on(store.source_snapshot("pong")).unwrap();
    let classic_before = pollster::block_on(store.source_snapshot("pong-classic")).unwrap();
    let files = baseline();
    let read = reader(&files);
    let baseline = Baseline::new(&read);

    let destination = pollster::block_on(recover_source_copy(
        &store,
        &plan("pong-classic"),
        "v9",
        &baseline,
    ))
    .expect("recovery copy");
    assert_eq!(destination, "pong-recovered");

    let recovered = pollster::block_on(store.source_snapshot(&destination)).unwrap();
    let recovered_manifest = recovered.manifest.expect("the copy's manifest");
    assert!(recovered_manifest.self_contained);
    assert_eq!(recovered_manifest.entry_scene.as_deref(), Some(SCENE));
    let compatibility = recovered_manifest.compatibility.expect("the relationship");
    assert_eq!(compatibility.source_slug, "pong");
    assert_eq!(compatibility.consumed, Some(source_stamp(&source_before.files)));
    assert_eq!(compatibility.recovered, compatibility.consumed);
    assert!(!compatibility.suppressed);
    assert_eq!(
        recovered.files.iter().map(|file| file.path.as_str()).collect::<Vec<_>>(),
        [SCENE, "assets/sprites/ball_8px.png"]
    );

    let classic_after = pollster::block_on(store.source_snapshot("pong-classic")).unwrap();
    assert_eq!(classic_after.files, classic_before.files, "the Classic's files never move");
    assert_eq!(
        classic_after
            .manifest
            .as_ref()
            .unwrap()
            .compatibility
            .as_ref()
            .unwrap()
            .recovered,
        Some(source_stamp(&source_before.files)),
        "the notice clears"
    );
    assert_eq!(
        pollster::block_on(store.source_snapshot("pong")).unwrap(),
        source_before,
        "the source keeps its bytes and revisions"
    );
}

#[test]
fn a_later_source_change_makes_another_copy_and_advances_the_stamp() {
    let store = migrants(b"first edit");
    let files = baseline();
    let read = reader(&files);
    let baseline = Baseline::new(&read);
    assert_eq!(
        pollster::block_on(recover_source_copy(&store, &plan("pong-classic"), "v9", &baseline))
            .unwrap(),
        "pong-recovered"
    );

    pollster::block_on(store.put(saved_scene(b"second edit", 0), 1, &source_manifest()))
        .expect("a newer source write");
    assert_eq!(
        pollster::block_on(recover_source_copy(&store, &plan("pong-classic"), "v9", &baseline))
            .unwrap(),
        "pong-recovered-2",
        "a second state copies again, never over the first copy"
    );
    let second = pollster::block_on(store.source_snapshot("pong-recovered-2")).unwrap();
    assert_eq!(
        second.files.iter().find(|file| file.path == SCENE).unwrap().bytes,
        b"second edit"
    );
    let states = pollster::block_on(migration_states(&store, &[descriptor()], &baseline));
    assert!(!states[0].status().recovery_available, "the latest state is copied");
}

#[test]
fn a_reset_classic_is_recoverable_from_fresh_tong() {
    let store = migrants(b"first edit");
    pollster::block_on(reset_project(&store, "pong-classic", &[descriptor()], "v9"))
        .expect("the reset");
    let marker = pollster::block_on(store.source_snapshot("pong-classic"))
        .unwrap()
        .manifest
        .expect("the suppression marker");
    assert!(marker.compatibility.as_ref().unwrap().suppressed);
    let source_before = pollster::block_on(store.source_snapshot("pong")).unwrap();
    let files = baseline();
    let read = reader(&files);
    let baseline = Baseline::new(&read);

    let fresh_plan = recovery_plan("tong", "pong-classic", &[descriptor()])
        .expect("fresh Tong exposes the explicit action");
    let destination = pollster::block_on(recover_source_copy(&store, &fresh_plan, "v9", &baseline))
        .expect("the explicit copy works from fresh Tong");
    assert_eq!(destination, "pong-recovered");

    let marker_after = pollster::block_on(store.source_snapshot("pong-classic"))
        .unwrap()
        .manifest
        .expect("the marker survives");
    let compatibility = marker_after.compatibility.expect("the relationship");
    assert!(compatibility.suppressed, "the reset suppression is preserved");
    assert_eq!(
        compatibility.recovered,
        Some(source_stamp(&source_before.files)),
        "the fresh row's notice clears"
    );
    assert_eq!(
        pollster::block_on(store.source_snapshot("pong")).unwrap(),
        source_before,
        "the source is untouched"
    );
}

#[test]
fn a_recovery_copy_clears_its_own_later_notice() {
    let store = migrants(b"first edit");
    let files = baseline();
    let read = reader(&files);
    let baseline = Baseline::new(&read);
    assert_eq!(
        pollster::block_on(recover_source_copy(&store, &plan("pong-classic"), "v9", &baseline))
            .unwrap(),
        "pong-recovered"
    );

    pollster::block_on(store.put(saved_scene(b"second edit", 0), 1, &source_manifest()))
        .expect("a newer source write");
    let copy_plan = recovery_plan("pong-recovered", "pong-classic", &[descriptor()])
        .expect("the recovery copy exposes its own action");
    assert_eq!(
        pollster::block_on(recover_source_copy(&store, &copy_plan, "v9", &baseline)).unwrap(),
        "pong-recovered-2"
    );

    let copy = pollster::block_on(store.source_snapshot("pong-recovered")).unwrap();
    let copy_manifest = copy.manifest.expect("the first copy");
    let compatibility = copy_manifest.compatibility.clone().expect("the relationship");
    assert_eq!(
        compatibility.recovered,
        Some(source_stamp(&pollster::block_on(store.source_snapshot("pong")).unwrap().files)),
        "the active copy's own notice clears"
    );
    let states = pollster::block_on(migration_states(&store, &[descriptor()], &baseline));
    assert!(
        !states[0].recovery_status(&copy_manifest).recovery_available,
        "and its picker row no longer offers a copy"
    );
}

#[test]
fn an_imported_classic_without_metadata_clears_its_notice_after_one_copy() {
    let store = MemoryStore::new();
    let files = baseline();
    let read = reader(&files);
    let baseline = Baseline::new(&read);
    let source = SourceSnapshot {
        manifest: Some(source_manifest()),
        files: vec![saved_scene(b"the state", 1)],
    };
    pollster::block_on(async {
        store.put(saved_scene(b"the state", 0), 0, &source_manifest()).await.unwrap();
        let classic_files = copy_files(&descriptor(), &source, &baseline, "pong-classic", "v9").unwrap();
        let mut manifest = classic_manifest(&descriptor(), source_stamp(&source.files), "v9", &classic_files);
        manifest.origin = ProjectOrigin::Imported;
        manifest.compatibility = None;
        store.replace_project("pong-classic", classic_files, manifest).await.unwrap();
    });

    let states = pollster::block_on(migration_states(&store, &[descriptor()], &baseline));
    assert!(states[0].status().recovery_available, "an imported Classic offers one copy");
    assert_eq!(
        pollster::block_on(recover_source_copy(&store, &plan("pong-classic"), "v9", &baseline))
            .unwrap(),
        "pong-recovered"
    );

    let marker = pollster::block_on(store.source_snapshot("pong-classic"))
        .unwrap()
        .manifest
        .expect("the imported Classic");
    let compatibility = marker.compatibility.expect("recovery creates the metadata");
    assert_eq!(compatibility.source_slug, "pong");
    assert_eq!(compatibility.consumed, None, "imported metadata was absent");
    assert_eq!(
        compatibility.recovered,
        Some(source_stamp(&pollster::block_on(store.source_snapshot("pong")).unwrap().files))
    );
    assert!(!compatibility.suppressed);
    let states = pollster::block_on(migration_states(&store, &[descriptor()], &baseline));
    assert!(
        !states[0].status().recovery_available,
        "the notice does not survive the first copy"
    );
}

#[test]
fn recovery_copies_a_project_over_the_archive_limit() {
    let store = MemoryStore::new();
    let big = vec![7u8; 64 * 1024 * 1024 + 1];
    pollster::block_on(async {
        store
            .put(
                StoredFile {
                    project: "pong".to_string(),
                    path: SCENE.to_string(),
                    bytes: big.clone(),
                    revision: 0,
                    bundle_version: "v9".to_string(),
                    deleted: false,
                },
                0,
                &source_manifest(),
            )
            .await
            .expect("the source saved");
        let files = baseline();
        let read = reader(&files);
        let baseline = Baseline::new(&read);
        let states = migration_states(&store, &[descriptor()], &baseline).await;
        boot_migration(&store, &states, "pong", &baseline, "v9").await.unwrap();
        let destination = recover_source_copy(&store, &plan("pong-classic"), "v9", &baseline)
            .await
            .expect("a project larger than an archive still copies directly");
        let recovered = store.source_snapshot(&destination).await.unwrap();
        assert_eq!(
            recovered.files.iter().find(|file| file.path == SCENE).unwrap().bytes.len(),
            big.len()
        );
    });
}

#[test]
fn recovery_fails_without_a_saved_source_and_changes_nothing() {
    let store = MemoryStore::new();
    let files = baseline();
    let read = reader(&files);
    let baseline = Baseline::new(&read);
    let before = pollster::block_on(store.manifests()).unwrap();
    assert!(pollster::block_on(recover_source_copy(
        &store,
        &plan("pong-classic"),
        "v9",
        &baseline
    ))
    .is_err());
    assert_eq!(pollster::block_on(store.manifests()).unwrap(), before);
}

#[test]
fn recovery_plan_refuses_an_unrelated_active_project_or_unknown_target() {
    assert!(recovery_plan("examples", "pong-classic", &[descriptor()]).is_err());
    assert!(recovery_plan("pong", "pong-classic", &[descriptor()]).is_err());
    assert!(recovery_plan("pong-classic", "nowhere", &[descriptor()]).is_err());
}

#[test]
fn a_classic_made_by_the_ordinary_migration_can_be_recovered_from() {
    // The copy is built from the same baseline and snapshot the migration used.
    let files = baseline();
    let read = reader(&files);
    let baseline = Baseline::new(&read);
    let source = SourceSnapshot {
        manifest: Some(source_manifest()),
        files: vec![saved_scene(b"the state", 1)],
    };
    let copied = copy_files(&descriptor(), &source, &baseline, "pong-classic", "v9").unwrap();
    let manifest = classic_manifest(&descriptor(), source_stamp(&source.files), "v9", &copied);
    assert!(copied.iter().all(|file| file.project == "pong-classic"));
    assert_eq!(manifest.slug, "pong-classic");
}
