//! A song's save through the queue: every durable prefix opens.
//!
//! A save writes each final to a temporary file beside it and moves it over the final, which
//! on the web is the final's put, then the temporary file's removal; a Save As does the
//! `.mid` and then the sidecar (`docs/SONG_FORMAT.md` § How the Conductor panel saves).
//! These tests reload the durable files and open them through the Conductor panel's song document.

use std::sync::Arc;
use std::task::{Context, Waker};

use editor::song::{default_song_file, midi_fingerprint, SongDocument};
use music_midi::{write_song_file, Provenance};

use super::{
    pong_chains, remove_project_file, settle, stored_bytes, stored_file, write_project_file,
    GatedStore,
};
use crate::persist::{Chains, SaveState};
use crate::store::memory::MemoryStore;
use crate::store::{ProjectStore, StoredFile};

const MIDI: &str = "music/theme.mid";
const SIDECAR: &str = "music/theme.mid.ron";
const TEMPORARY_MIDI: &str = "music/.theme.mid.saving";
const TEMPORARY_SIDECAR: &str = "music/.theme.mid.ron.saving";

fn midi_bytes(version: &str) -> Vec<u8> {
    let bytes: &[u8] = match version {
        "v0" => include_bytes!("../../../../music_midi/fixtures/bach-invention-02.mid"),
        "v1" => include_bytes!("../../../../music_midi/fixtures/dansenapolitaine.mid"),
        "v2" => include_bytes!("../../../../music_midi/fixtures/bayadere-ombres.mid"),
        _ => panic!("unknown score fixture {version}"),
    };
    bytes.to_vec()
}

/// A sidecar carries the fingerprint of the MIDI bytes it was written beside.
fn sidecar_bytes(version: &str) -> Vec<u8> {
    let mut map = default_song_file();
    map.provenance = Some(Provenance { author: version.to_string(), license: "MIT".to_string() });
    map.midi_fingerprint = Some(midi_fingerprint(&midi_bytes(version)));
    write_song_file(SIDECAR, &map).unwrap().into_bytes()
}

fn assert_opened_song(memory: &MemoryStore, score_version: &str, map_version: &str) {
    let assets = tempfile::tempdir().unwrap();
    for file in pollster::block_on(memory.load_project("pong")).unwrap() {
        if !file.deleted {
            common::vfs::write(&assets.path().join(file.path), &file.bytes).unwrap();
        }
    }
    let opened = SongDocument::open(&assets.path().join(MIDI), assets.path()).unwrap();
    assert!(opened.document.source_bytes() == midi_bytes(score_version), "expected score {score_version}");
    assert_eq!(opened.document.file().provenance.as_ref().unwrap().author, map_version);
    assert_eq!(
        opened.notes.iter().any(|note| note.contains("changed outside the editor")),
        score_version != map_version,
        "{:?}",
        opened.notes,
    );
}

/// A Save As's writes on the web: each final through its temporary file, the `.mid` first.
fn save_song_as(chains: &mut Chains, version: &str) {
    for (temporary, final_path, bytes) in [
        (TEMPORARY_MIDI, MIDI, midi_bytes(version)),
        (TEMPORARY_SIDECAR, SIDECAR, sidecar_bytes(version)),
    ] {
        write_project_file(chains, temporary, &bytes);
        write_project_file(chains, final_path, &bytes);
        remove_project_file(chains, temporary);
    }
}

fn poll_once(chains: &mut Chains) -> bool {
    let waker = Waker::noop();
    let mut context = Context::from_waker(waker);
    chains.poll_head(&mut context)
}

#[test]
fn test_save_reseed_save_lands_because_the_temporary_files_tombstones_carry_their_revisions() {
    let memory = MemoryStore::new();
    let mut chains = pong_chains(Arc::new(memory.clone()));
    save_song_as(&mut chains, "v1");
    settle(&mut chains);
    assert!(stored_file(&memory, TEMPORARY_MIDI).unwrap().deleted);

    let mut reloaded = pong_chains(Arc::new(memory.clone()));
    reloaded.seed(&pollster::block_on(memory.load_project("pong")).unwrap());
    save_song_as(&mut reloaded, "v2");
    settle(&mut reloaded);

    assert!(!reloaded.is_pending(), "nothing conflicted or stranded");
    assert_opened_song(&memory, "v2", "v2");
    let temporary = stored_file(&memory, TEMPORARY_SIDECAR).unwrap();
    assert_eq!((temporary.deleted, temporary.revision), (true, 4), "put, tombstone, put, tombstone");
}

#[test]
fn test_a_failed_final_strands_the_head_its_removals_never_issue_and_the_retry_lands_the_rest() {
    let memory = MemoryStore::new();
    let gated = GatedStore::new(memory.clone());
    let mut chains = pong_chains(Arc::new(gated.clone()));
    save_song_as(&mut chains, "v0");
    settle(&mut chains);
    save_song_as(&mut chains, "v1");

    gated.set_fail_next_operation(true);
    assert!(poll_once(&mut chains), "the temporary MIDI lands, and the final MIDI issues to fail");
    settle(&mut chains);

    assert_eq!(chains.stranded_paths(), vec![MIDI.to_string()]);
    assert_eq!(chains.save_status(false).state, SaveState::Failed);
    assert_eq!(stored_bytes(&memory, TEMPORARY_MIDI), Some(midi_bytes("v1")), "its removal never issued");
    assert_opened_song(&memory, "v0", "v0");

    chains.reissue_stranded();
    let mut landed_in_order = Vec::new();
    while chains.has_active() {
        let head = chains.take_started_operation().map(|(path, future)| {
            let result = pollster::block_on(future);
            chains.handle_completion(&path, result);
            path
        });
        landed_in_order.extend(head);
    }
    assert_eq!(landed_in_order, vec![MIDI, TEMPORARY_MIDI, TEMPORARY_SIDECAR, SIDECAR, TEMPORARY_SIDECAR]);
    assert_opened_song(&memory, "v1", "v1");
    assert_eq!(stored_bytes(&memory, TEMPORARY_MIDI), None);
}

#[test]
fn test_overlapping_saves_open_after_every_operation_on_the_finals_that_landed() {
    let memory = MemoryStore::new();
    let gated = GatedStore::new(memory.clone());
    let mut chains = pong_chains(Arc::new(gated.clone()));
    save_song_as(&mut chains, "v0");
    settle(&mut chains);

    save_song_as(&mut chains, "v1");
    assert!(poll_once(&mut chains), "v1's temporary MIDI lands");
    // v2's save arrives while v1's final MIDI is in flight; v1's later writes stay queued in order.
    gated.pause();
    save_song_as(&mut chains, "v2");
    gated.release();

    let mut operations = 0;
    loop {
        let (score_version, map_version) = match operations {
            0 => ("v0", "v0"),
            1..=3 => ("v1", "v0"),
            4..=6 => ("v1", "v1"),
            7..=9 => ("v2", "v1"),
            _ => ("v2", "v2"),
        };
        assert_opened_song(&memory, score_version, map_version);
        if !poll_once(&mut chains) {
            break;
        }
        operations += 1;
    }
    assert!(!chains.is_pending());
    assert_eq!(operations, 11, "v1's five writes left, then v2's six, in write order");
}

#[test]
fn test_a_replaced_upload_keeps_the_sidecar_and_every_boundary_opens() {
    let memory = MemoryStore::new();
    let saved = [(MIDI, midi_bytes("v1")), (SIDECAR, sidecar_bytes("v1"))];
    let files = saved
        .iter()
        .map(|(path, bytes)| StoredFile {
            project: "pong".to_string(),
            path: path.to_string(),
            bytes: bytes.clone(),
            revision: 1,
            bundle_version: "v1".to_string(),
            deleted: false,
        })
        .collect::<Vec<_>>();
    pollster::block_on(memory.replace_project("pong", files.clone(), super::test_manifest("pong"))).unwrap();
    let mut chains = pong_chains(Arc::new(memory.clone()));
    chains.seed(&files);

    write_project_file(&mut chains, MIDI, &midi_bytes("v2"));
    assert_opened_song(&memory, "v1", "v1");
    assert!(poll_once(&mut chains));
    assert_opened_song(&memory, "v2", "v1");
    assert!(!poll_once(&mut chains));
}
