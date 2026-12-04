//! Picker rows, recovery-row notices and archive destinations.

use super::*;
use crate::projects::MigrationStatus;

#[test]
fn the_picker_truth_table_hides_the_source_and_shows_the_fresh_project_always() {
    let bundled = bundled();
    let source = source_manifest();

    let no_saves = picker_state(false, false, false, false, false);
    let rows = list_projects_with_migrations(&bundled, &[], std::slice::from_ref(&no_saves));
    let slugs: Vec<&str> = rows.iter().map(|row| row.manifest.slug.as_str()).collect();
    assert_eq!(slugs, ["examples", "tong"], "the compatibility source row is hidden");
    let tong = &rows[1];
    assert_eq!(tong.migration.as_ref().unwrap().target, "pong-classic");
    assert!(!tong.migration.as_ref().unwrap().needs_migration);

    let saved_no_target = picker_state(true, false, false, false, false);
    let stored = vec![source.clone()];
    let rows = list_projects_with_migrations(&bundled, &stored, std::slice::from_ref(&saved_no_target));
    let slugs: Vec<&str> = rows.iter().map(|row| row.manifest.slug.as_str()).collect();
    assert_eq!(slugs, ["examples", "tong", "pong-classic"], "one migrate-on-open row");
    let classic = rows.last().unwrap();
    assert!(!classic.is_bundled);
    assert!(!classic.has_stored_files);
    assert!(classic.migration.as_ref().unwrap().needs_migration);
    assert_eq!(classic.manifest.title, "Pong Classic");

    let changed = picker_state(true, true, false, true, false);
    let mut target = ProjectManifest::new(
        "pong-classic",
        "Pong Classic",
        "v9",
        "",
        ProjectOrigin::Saved,
    );
    target.compatibility = Some(ProjectCompatibility {
        source_slug: "pong".to_string(),
        consumed: None,
        recovered: None,
        suppressed: false,
    });
    let rows = list_projects_with_migrations(&bundled, &[source.clone(), target.clone()], std::slice::from_ref(&changed));
    let classic = rows
        .iter()
        .find(|row| row.manifest.slug == "pong-classic")
        .expect("the editable Classic row");
    assert!(classic.has_stored_files);
    assert!(classic.migration.as_ref().unwrap().recovery_available);

    let suppressed = picker_state(true, true, true, true, false);
    let rows = list_projects_with_migrations(&bundled, &[source.clone(), target.clone()], std::slice::from_ref(&suppressed));
    let slugs: Vec<&str> = rows.iter().map(|row| row.manifest.slug.as_str()).collect();
    assert_eq!(slugs, ["examples", "tong"], "a suppressed target has no automatic row");
    assert!(rows[1].migration.as_ref().unwrap().suppressed);

    let unavailable = picker_state(true, false, false, false, true);
    let rows = list_projects_with_migrations(&bundled, &[source], std::slice::from_ref(&unavailable));
    assert_eq!(
        rows.iter().map(|row| row.manifest.slug.as_str()).collect::<Vec<_>>(),
        ["examples", "tong"],
        "fresh Tong is present under an unreadable source"
    );
    assert!(rows[1].migration.as_ref().unwrap().unavailable_reason.is_some());
}

fn picker_state(
    source_saved: bool,
    target_exists: bool,
    suppressed: bool,
    changed: bool,
    source_unavailable: bool,
) -> MigrationState {
    let stamp = source_stamp(&[stored(SCENE, "saved", 1, false)]);
    let target_manifest = target_exists.then(|| {
        let mut manifest = ProjectManifest::new(
            "pong-classic",
            "Pong Classic",
            "v9",
            "",
            ProjectOrigin::Saved,
        );
        manifest.compatibility = Some(if changed {
            ProjectCompatibility {
                source_slug: "pong".to_string(),
                consumed: None,
                recovered: None,
                suppressed,
            }
        } else {
            ProjectCompatibility {
                source_slug: "pong".to_string(),
                consumed: Some(stamp.clone()),
                recovered: None,
                suppressed,
            }
        });
        manifest
    });
    MigrationState {
        descriptor: descriptor(),
        source_saved,
        source_available: !source_unavailable,
        source_stamp: source_saved.then_some(stamp),
        target_manifest,
        target_exists,
        target_available: true,
        baseline_available: source_saved && !source_unavailable,
        suppressed,
    }
}

#[test]
fn a_recovery_copy_row_carries_its_own_notice_state() {
    let bundled = bundled();
    let state = picker_state(true, true, false, true, false);
    let mut copy = ProjectManifest::new(
        "pong-recovered",
        "Pong Classic (recovered)",
        "v9",
        "",
        ProjectOrigin::Saved,
    );
    copy.compatibility = Some(ProjectCompatibility {
        source_slug: "pong".to_string(),
        consumed: None,
        recovered: None,
        suppressed: false,
    });
    let rows = list_projects_with_migrations(&bundled, &[copy], std::slice::from_ref(&state));
    let row = rows
        .iter()
        .find(|entry| entry.manifest.slug == "pong-recovered")
        .expect("the recovery row");
    let migration = row.migration.as_ref().expect("its own status");
    assert!(migration.recovery_available);
    assert!(!migration.needs_migration);
}

#[test]
fn unrelated_projects_keep_their_order_and_their_rows() {
    let bundled = bundled();
    let stored = vec![
        ProjectManifest::new("zeta", "Zeta", "v9", "", ProjectOrigin::Imported),
        ProjectManifest::new("alpha", "Alpha", "v9", "", ProjectOrigin::Imported),
    ];
    let rows = list_projects_with_migrations(&bundled, &stored, &[]);
    assert_eq!(
        rows.iter().map(|row| row.manifest.slug.as_str()).collect::<Vec<_>>(),
        ["examples", "pong", "tong", "alpha", "zeta"],
        "bundled order first, then stored-only sorted by slug"
    );
    assert!(rows.iter().all(|row| row.migration.is_none()));
}

#[test]
fn an_old_archive_imports_to_the_first_free_classic_or_recovery_slug() {
    let store = MemoryStore::new();
    let bundled = bundled();
    let descriptors = vec![descriptor()];
    let destination = |store: &MemoryStore, archive: &str| {
        pollster::block_on(archive_destination(store, archive, &bundled, &descriptors))
    };

    assert_eq!(destination(&store, "pong"), Ok("pong-classic".to_string()));
    occupy(&store, "pong-classic");
    assert_eq!(destination(&store, "pong"), Ok("pong-recovered".to_string()));
    occupy(&store, "pong-recovered");
    assert_eq!(destination(&store, "pong"), Ok("pong-recovered-2".to_string()));

    // A manifest-less occupant is taken too, not selected again after every reload.
    let file_only = MemoryStore::new();
    occupy(&file_only, "pong-classic");
    file_only.lose_manifest("pong-classic");
    assert_eq!(destination(&file_only, "pong"), Ok("pong-recovered".to_string()));

    assert_eq!(destination(&store, "other"), Ok("other".to_string()));
    let no_descriptor = pollster::block_on(archive_destination(&store, "pong", &bundled, &[]));
    assert_eq!(no_descriptor, Ok("pong".to_string()));
}

#[test]
fn a_target_whose_metadata_a_v8_writer_dropped_still_offers_recovery() {
    let manifest: ProjectManifest = serde_json::from_str(
        r#"{"slug":"pong-classic","title":"Pong Classic","bundle_version":"v8","content_hash":"","origin":"saved"}"#,
    )
    .expect("a v8 manifest decodes");
    assert!(!manifest.self_contained);
    assert_eq!(manifest.entry_scene, None);
    assert_eq!(manifest.compatibility, None);

    let state = MigrationState {
        descriptor: descriptor(),
        source_saved: true,
        source_available: true,
        source_stamp: Some(source_stamp(&[stored(SCENE, "saved", 2, false)])),
        target_manifest: Some(manifest),
        target_exists: true,
        target_available: true,
        baseline_available: true,
        suppressed: false,
    };
    let status: MigrationStatus = state.status();
    assert!(status.recovery_available, "no local metadata leaves only the explicit copy");
    assert!(!status.needs_migration);
}

#[test]
fn a_suppressed_source_still_carries_explicit_recovery_metadata() {
    let state = picker_state(true, true, true, true, false);
    let status = state.status();
    assert!(status.suppressed);
    assert!(status.recovery_available);
    assert!(!status.needs_migration);
    assert!(status.unavailable_reason.is_none());
}

#[test]

fn an_archive_destination_read_error_is_returned_not_skipped() {
    let store = MemoryStore::new();
    occupy(&store, "pong-classic");
    store.mark_file_undecodable("pong-classic", SCENE);
    assert!(
        pollster::block_on(archive_destination(
            &store,
            "pong",
            &bundled(),
            &[descriptor()]
        ))
        .is_err(),
        "a read error cannot prove the destination free"
    );
}

#[test]
fn an_archive_creation_race_never_overwrites_the_occupant() {
    let store = MemoryStore::new();
    let bundled = bundled();
    let descriptors = vec![descriptor()];
    let free = pollster::block_on(archive_destination(&store, "pong", &bundled, &descriptors))
        .expect("a free destination");
    assert_eq!(free, "pong-classic");
    occupy(&store, &free);

    let manifest = ProjectManifest::new(&free, "Pong Classic", "v9", "", ProjectOrigin::Saved);
    let files = vec![StoredFile {
        project: free.clone(),
        path: SCENE.to_string(),
        bytes: b"the archive".to_vec(),
        revision: 1,
        bundle_version: "v9".to_string(),
        deleted: false,
    }];
    assert_eq!(
        pollster::block_on(store.create_project_if_absent(files, manifest)),
        Ok(crate::store::CreateOutcome::AlreadyExists)
    );
    let occupant = pollster::block_on(store.source_snapshot(&free)).unwrap();
    assert_eq!(
        occupant.files.iter().find(|file| file.path == SCENE).unwrap().bytes,
        b"an occupant",
        "the winner's bytes are kept"
    );
}
