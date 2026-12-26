use super::*;
use std::{fs, path::Path};

fn open(path: &Path) -> Roster {
    Roster::open(Some(path.to_owned()))
}
fn grape() -> Outfit {
    Outfit::new("grape", Some("gingham"))
}
fn plain() -> Outfit {
    Outfit::new("strawberry", None)
}

fn add(roster: &mut Roster, name: &str) -> SaveStatus {
    let mut draft = roster.players().clone();
    let id = draft.create(name, grape()).expect("profile");
    draft.select(Seat::One, Some(id)).expect("seat");
    roster.apply(&draft).expect("apply")
}

#[test]
fn guest_and_cancel_leave_no_document() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("players");
    let mut roster = open(&path);
    let mut draft = roster.players().clone();
    draft.equip(Seat::Two, grape()).unwrap();
    assert_eq!(roster.apply(&draft), Ok(SaveStatus::Ready));
    let mut cancelled = roster.players().clone();
    cancelled.create("Unused", plain()).unwrap();
    assert!(roster.players().profiles().is_empty());
    assert_eq!(
        roster.players().resolved(Seat::Two, &plain(), |_| true),
        &grape()
    );
    assert_eq!(
        open(&path)
            .players()
            .resolved(Seat::Two, &plain(), |_| true),
        &plain()
    );
    assert!(!path.exists());
}

#[test]
fn two_names_swap_and_round_trip_without_sharing_or_reusing_ids() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("toast");
    let mut roster = open(&path);
    let mut draft = roster.players().clone();
    let first = draft.create(" Élo ", grape()).unwrap();
    let second = draft.create("Élo", plain()).unwrap();
    draft.select(Seat::One, Some(first)).unwrap();
    draft.select(Seat::Two, Some(second)).unwrap();
    assert_ne!(draft.profiles()[0].label(), draft.profiles()[1].label());
    draft.select(Seat::Two, Some(first)).unwrap();
    assert_eq!(draft.selected(Seat::One).unwrap().id(), second);
    assert_eq!(roster.apply(&draft), Ok(SaveStatus::Saved));
    let mut draft = roster.players().clone();
    draft.rename(first, "Ada").unwrap();
    assert_eq!(roster.apply(&draft), Ok(SaveStatus::Saved));
    let mut reopened = open(&path);
    let player = reopened.players().selected(Seat::Two).unwrap();
    assert_eq!(player.name(), "Ada");
    assert_eq!(player.outfit(), &grape());
    let mut draft = reopened.players().clone();
    draft.remove_confirmed(first).unwrap();
    assert_eq!(draft.remove_confirmed(first), Err(EditError::Missing));
    assert_eq!(
        draft.select(Seat::Two, Some(first)),
        Err(EditError::Missing)
    );
    assert_ne!(draft.create("Ada", plain()).unwrap(), first);
    draft.equip(Seat::One, grape()).unwrap();
    reopened.apply(&draft).unwrap();
    let final_roster = open(&path);
    assert!(final_roster.players().selected(Seat::Two).is_none());
    assert_eq!(
        final_roster.players().selected(Seat::One).unwrap().outfit(),
        &grape()
    );
    assert!(open(&directory.path().join("tong"))
        .players()
        .profiles()
        .is_empty());
}

#[test]
fn incompatible_pair_falls_back_and_rename_preserves_the_choice() {
    let mut roster = Roster::default();
    add(&mut roster, "Sam");
    let mut draft = roster.players().clone();
    let id = draft.profiles()[0].id();
    assert_eq!(
        draft.resolved(Seat::One, &plain(), |look| look.accessory.is_none()),
        &plain()
    );
    draft.rename(id, "Jess").unwrap();
    draft.equip(Seat::Two, plain()).unwrap();
    draft.select(Seat::Two, Some(id)).unwrap();
    assert_eq!(draft.selected(Seat::Two).unwrap().outfit(), &grape());
    assert_eq!(draft.resolved(Seat::One, &grape(), |_| true), &plain());
    draft.equip(Seat::Two, Outfit::new("grape", None)).unwrap();
    assert_eq!(draft.selected(Seat::Two).unwrap().outfit().accessory, None);
}

#[test]
fn invalid_edits_and_foreign_or_stale_drafts_are_atomic() {
    let mut roster = Roster::default();
    let mut draft = roster.players().clone();
    assert_eq!(
        roster.apply(Roster::default().players()),
        Err(EditError::Stale)
    );
    for name in ["   ", "a\nb", "x\u{200d}", "a\u{202e}", "abcdefghijklmnopq"] {
        assert_eq!(draft.create(name, plain()), Err(EditError::Name));
    }
    assert_eq!(
        draft.create("Alex", Outfit::new("", None)),
        Err(EditError::Outfit)
    );
    for _ in 0..PROFILE_LIMIT {
        draft.create("Sam", plain()).unwrap();
    }
    assert_eq!(draft.create("Full", plain()), Err(EditError::Full));
    roster.apply(&draft).unwrap();
    assert_eq!(roster.apply(&draft), Err(EditError::Stale));
    assert_eq!(roster.players().profiles().len(), PROFILE_LIMIT);
}

#[test]
fn unreadable_oversized_and_future_slots_stay_untouched() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("players");
    for (bytes, status) in [
        (vec![255], SaveStatus::Unavailable),
        (vec![b'x'; 65536], SaveStatus::Unavailable),
        (br#"{"version":2}"#.to_vec(), SaveStatus::Unsupported),
    ] {
        fs::write(&path, &bytes).unwrap();
        let mut roster = open(&path);
        assert_eq!(add(&mut roster, "Sam"), status);
        assert_eq!(roster.recover_confirmed(), status);
        assert_eq!(roster.retry(), status);
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert_eq!(roster.players().profiles().len(), 1);
    }
}

#[test]
fn recovery_requires_confirmation_and_a_verified_backup() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("players");
    let backup = directory.path().join("players.damaged");
    fs::write(&path, "{broken").unwrap();
    let mut roster = open(&path);
    assert_eq!(add(&mut roster, "Sam"), SaveStatus::Damaged);
    assert_eq!(fs::read_to_string(&path).unwrap(), "{broken");
    assert_eq!(roster.recover_confirmed(), SaveStatus::Saved);
    assert_eq!(fs::read_to_string(&backup).unwrap(), "{broken");
    assert_eq!(open(&path).players().profiles()[0].name(), "Sam");
    fs::write(&path, "").unwrap();
    assert_eq!(open(&path).recover_confirmed(), SaveStatus::Saved);
    assert_eq!(
        fs::read_to_string(directory.path().join("players.damaged.2")).unwrap(),
        ""
    );
    assert_eq!(open(&path).poll(), SaveStatus::Ready);
    assert_eq!(fs::read_to_string(&backup).unwrap(), "{broken");
}

#[test]
fn invalid_identity_references_protect_the_document() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("players");
    add(&mut open(&path), "Kim");
    let original: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    for (field, value) in [
        ("seats", serde_json::json!([1, 1])),
        ("seats", serde_json::json!([null, 3])),
        ("next_id", serde_json::json!(1)),
        (
            "profiles",
            serde_json::json!([original["profiles"][0], original["profiles"][0]]),
        ),
    ] {
        let mut invalid = original.clone();
        invalid[field] = value;
        fs::write(&path, invalid.to_string()).unwrap();
        assert_eq!(open(&path).poll(), SaveStatus::Damaged);
    }
}

#[test]
fn locked_retry_advances_the_baseline_and_peer_changes_require_reload() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("players");
    let mut first = open(&path);
    let mut second = open(&path);
    crate::save_store::with_slot_lock(&path, || -> std::io::Result<()> {
        assert_eq!(add(&mut first, "Jo"), SaveStatus::Retry);
        Ok(())
    })
    .unwrap();
    assert_eq!(first.retry(), SaveStatus::Saved);
    assert_eq!(add(&mut first, "Ada"), SaveStatus::Saved);
    assert_eq!(add(&mut second, "Kay"), SaveStatus::Conflict);
    assert_eq!(second.retry(), SaveStatus::Conflict);
    assert_eq!(second.players().profiles()[0].name(), "Kay");
    assert_eq!(second.reload_confirmed(), SaveStatus::Ready);
    assert_eq!(second.players().profiles().len(), 2);
    assert_eq!(second.players().profiles()[0].name(), "Jo");
}

#[test]
fn invalid_slugs_never_select_a_filesystem_path() {
    for slug in ["", "../outside", "scores.json", "/root"] {
        assert!(storage::slot(slug).is_none());
    }
    assert_ne!(storage::slot("tong"), storage::slot("food-pyramid"));
}

#[test]
fn failed_reload_preserves_players_but_refreshes_status_and_recovery_bytes() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("players");
    let mut roster = open(&path);
    assert_eq!(add(&mut roster, "Jo"), SaveStatus::Saved);
    fs::write(&path, "{bad").unwrap();
    assert_eq!(add(&mut roster, "Alex"), SaveStatus::Conflict);
    let draft = roster.players().clone();
    assert_eq!(roster.reload_confirmed(), SaveStatus::Damaged);
    assert_eq!(roster.poll(), SaveStatus::Damaged);
    assert_eq!(roster.apply(&draft), Err(EditError::Stale));
    assert_eq!(roster.recover_confirmed(), SaveStatus::Saved);
    assert_eq!(open(&path).players().profiles().len(), 2);
    assert_eq!(
        fs::read_to_string(directory.path().join("players.damaged")).unwrap(),
        "{bad"
    );
    for (text, status) in [
        (br#"{"version":9}"#.as_slice(), SaveStatus::Unsupported),
        (&[255], SaveStatus::Unavailable),
    ] {
        fs::write(&path, text).unwrap();
        assert_eq!(roster.reload_confirmed(), status);
        assert_eq!(roster.poll(), status);
        assert_eq!(roster.players().profiles().len(), 2);
        assert_eq!(roster.recover_confirmed(), status);
        assert_eq!(fs::read(&path).unwrap(), text);
    }
}

#[test]
fn full_recovery_history_preserves_distinct_data_and_reuses_matches() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("players");
    for generation in 1..=8 {
        fs::write(&path, format!("broken {generation}")).unwrap();
        assert_eq!(open(&path).recover_confirmed(), SaveStatus::Saved);
    }
    fs::write(&path, "last").unwrap();
    assert_eq!(open(&path).recover_confirmed(), SaveStatus::BackupsFull);
    assert_eq!(fs::read_to_string(&path).unwrap(), "last");
    fs::write(&path, "broken 5").unwrap();
    assert_eq!(open(&path).recover_confirmed(), SaveStatus::Saved);
    assert!(fs::read_to_string(&path)
        .unwrap()
        .contains("\n  \"version\": 1"));
}

#[test]
fn busy_apply_leaves_the_draft_available_for_retry() {
    let mut roster = Roster::default();
    let completion = storage::Completion::default();
    roster.pending = Some((completion.clone(), String::new()));
    roster.status = SaveStatus::Saving;
    let mut draft = roster.players().clone();
    draft.create("Jo", plain()).unwrap();
    assert_eq!(roster.apply(&draft), Err(EditError::Busy));
    assert!(roster.players().profiles().is_empty());
    completion.set(Some(SaveStatus::Unavailable));
    assert_eq!(roster.apply(&draft), Ok(SaveStatus::Unavailable));
    assert_eq!(roster.players().profiles()[0].name(), "Jo");
}

#[test]
fn guest_only_change_cannot_repeat_a_previous_saved_notice() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("guest");
    let mut roster = open(&path);
    assert_eq!(add(&mut roster, "Ada"), SaveStatus::Saved);
    let before = std::fs::read(&path).unwrap();
    let mut draft = roster.players().clone();
    draft.equip(Seat::Two, grape()).unwrap();
    assert_eq!(roster.apply(&draft), Ok(SaveStatus::Ready));
    assert_eq!(std::fs::read(&path).unwrap(), before);
}
