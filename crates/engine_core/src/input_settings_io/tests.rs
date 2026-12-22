use super::*;
use input::{AxisDirection, GamepadAxis, GamepadButton};
use winit::keyboard::KeyCode;

#[test]
fn round_trip_preserves_pads_and_bindings() -> Result<(), InputSettingsError> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("input.json");
    let mut settings = InputSettings::default_two_player();
    settings.assign_pad(PlayerId::P2, Some(3));
    if let Some(p1) = settings.player_mut(PlayerId::P1) {
        p1.bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ));
    }

    save(&path, &settings)?;
    let restored = load_or_create(&path);

    assert_eq!(restored.player_count(), 2);
    assert_eq!(restored.pad_of(PlayerId::P1), Some(0));
    assert_eq!(restored.pad_of(PlayerId::P2), Some(3));
    let p1 = restored.player(PlayerId::P1).expect("P1 exists");
    assert!(p1
        .bindings(GameAction::Action3)
        .contains(&PlayerSource::Keyboard(KeyCode::KeyQ)));
    assert!(p1
        .bindings(GameAction::MoveUp)
        .contains(&PlayerSource::PadAxis(GamepadAxis::LeftStickY, AxisDirection::Positive)));
    assert!(p1
        .bindings(GameAction::Action1)
        .contains(&PlayerSource::PadButton(GamepadButton::A)));
    Ok(())
}

#[test]
fn missing_file_returns_defaults_and_creates_hand_editable_file() -> Result<(), std::io::Error> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("saves/input.json");

    let settings = load_or_create(&path);

    assert_eq!(settings.player_count(), 2);
    assert!(path.exists(), "defaults should be written for hand-editing");
    // The created file itself parses back to the same defaults.
    let reloaded = load_or_create(&path);
    assert_eq!(reloaded.pad_of(PlayerId::P1), Some(0));
    assert_eq!(reloaded.pad_of(PlayerId::P2), Some(1));
    Ok(())
}

#[test]
fn corrupt_or_wrong_version_file_falls_back_to_defaults_without_panicking(
) -> Result<(), std::io::Error> {
    for (label, contents) in [
        ("corrupt", "{ not valid json !!!"),
        ("wrong version", r#"{"version": 99, "players": []}"#),
    ] {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("input.json");
        std::fs::write(&path, contents)?;

        let settings = load_or_create(&path);

        assert_eq!(settings.player_count(), 2, "{label}");
        assert_eq!(settings.pad_of(PlayerId::P1), Some(0), "{label}");
    }
    Ok(())
}

fn settings_with_player_two_on_pad(pad: u32) -> InputSettings {
    let mut settings = InputSettings::default_two_player();
    settings.assign_pad(PlayerId::P2, Some(pad));
    settings
}

#[test]
fn a_present_primary_wins_over_the_former() -> Result<(), InputSettingsError> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("new.json");
    let former_path = dir.path().join("old.json");
    save(&path, &settings_with_player_two_on_pad(4))?;
    save(&former_path, &settings_with_player_two_on_pad(3))?;

    let settings = load_or_create_with_former(&path, &former_path);

    assert_eq!(settings.pad_of(PlayerId::P2), Some(4));
    Ok(())
}

#[test]
fn an_absent_primary_takes_the_former_and_writes_it_to_the_primary() -> Result<(), InputSettingsError> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("new.json");
    let former_path = dir.path().join("old.json");
    save(&former_path, &settings_with_player_two_on_pad(3))?;
    let former_bytes = std::fs::read(&former_path)?;

    let settings = load_or_create_with_former(&path, &former_path);

    assert_eq!(settings.pad_of(PlayerId::P2), Some(3));
    assert_eq!(load_or_create(&path).pad_of(PlayerId::P2), Some(3), "the primary now holds the former's bindings");
    assert_eq!(std::fs::read(&former_path)?, former_bytes, "the former slot is never written");
    Ok(())
}

#[test]
fn an_absent_primary_with_an_absent_or_corrupt_former_writes_the_defaults() -> Result<(), std::io::Error> {
    for (label, former_contents) in [
        ("absent", None),
        ("corrupt", Some("{ not valid json !!!")),
        ("wrong version", Some(r#"{"version": 99, "players": []}"#)),
    ] {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("new.json");
        let former_path = dir.path().join("old.json");
        if let Some(contents) = former_contents {
            std::fs::write(&former_path, contents)?;
        }

        let settings = load_or_create_with_former(&path, &former_path);

        assert_eq!(settings.pad_of(PlayerId::P2), Some(1), "{label}");
        assert!(path.exists(), "{label}: the defaults are written to the primary");
        assert_eq!(load_or_create(&path).pad_of(PlayerId::P2), Some(1), "{label}");
    }
    Ok(())
}

#[test]
fn an_unreadable_former_gives_the_defaults_and_writes_them_like_a_missing_one() -> Result<(), std::io::Error> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("new.json");
    let former_path = dir.path().join("old.json");
    // A directory reads as an error that is not NotFound — a read fault, not an absent slot.
    std::fs::create_dir(&former_path)?;

    let settings = load_or_create_with_former(&path, &former_path);

    assert_eq!(settings.pad_of(PlayerId::P2), Some(1));
    assert_eq!(load_or_create(&path).pad_of(PlayerId::P2), Some(1), "the defaults are written to the primary");
    Ok(())
}

#[test]
fn a_wrong_version_primary_gives_the_defaults_over_a_valid_former_and_writes_nothing() -> Result<(), InputSettingsError> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("new.json");
    let former_path = dir.path().join("old.json");
    let wrong_version = r#"{"version": 99, "players": []}"#;
    std::fs::write(&path, wrong_version)?;
    save(&former_path, &settings_with_player_two_on_pad(3))?;

    let settings = load_or_create_with_former(&path, &former_path);

    assert_eq!(settings.pad_of(PlayerId::P2), Some(1), "present-but-invalid is not absent");
    assert_eq!(std::fs::read_to_string(&path)?, wrong_version);
    Ok(())
}

#[test]
fn flush_input_for_exit_reconciles_unreadable_slot_and_protects_invalid_utf8() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("input.json");
    let mut on_disk = InputSettings::default_two_player();
    if let Some(p1) = on_disk.player_mut(PlayerId::P1) {
        p1.bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ));
    }
    save(&path, &on_disk)?;

    let mut local = InputSettings::default_two_player();
    local.assign_pad(PlayerId::P2, Some(3));
    let baseline = InputSettings::default_two_player();
    flush_input_for_exit(&ExitInputFlush {
        path: &path,
        former_path: None,
        local: &local,
        baseline: &baseline,
        has_local_edits: true,
        was_unreadable: true,
        create_if_absent: false,
        force_replace: false,
    })?;

    let (reloaded, status) = load_with_status(&path);
    assert_eq!(status, LoadStatus::Clean);
    assert_eq!(reloaded.pad_of(PlayerId::P2), Some(3));
    assert!(reloaded
        .player(PlayerId::P1)
        .expect("P1")
        .bindings(GameAction::Action3)
        .contains(&PlayerSource::Keyboard(KeyCode::KeyQ)));

    // Non-UTF-8 bytes classify as Corrupt and are repaired by force_replace.
    std::fs::write(&path, [0xff_u8, 0xfe, 0x00])?;
    assert_eq!(load_with_status(&path).1, LoadStatus::Corrupt);
    assert!(matches!(
        save_checked(&path, &local, false, None),
        Err(InputSettingsError::ProtectedSlot(LoadStatus::Corrupt))
    ));
    save_checked(&path, &local, true, None)?;
    assert_eq!(load_with_status(&path).1, LoadStatus::Clean);
    Ok(())
}

#[test]
fn reconcile_recovered_input_swaps_pads_and_never_strands_gamepad_only_player() {
    // P1 is gamepad-only on pad 3; P2 has keyboard + pad 1.
    let mut p1 = PlayerBindings::new();
    p1.set_pad(Some(3));
    p1.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::A));
    let mut p2 = PlayerBindings::new();
    p2.set_pad(Some(1));
    p2.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::Enter));
    let fresh = InputSettings::from_players(vec![p1.clone(), p2]);

    let baseline = InputSettings::default_two_player();
    let mut local = InputSettings::default_two_player();
    local.assign_pad(PlayerId::P2, Some(3));

    // Reconciling P2 claiming pad 3 swaps pad 1 to P1 instead of clearing P1 to None.
    let swapped = reconcile_recovered_input(fresh, &local, &baseline);
    assert_eq!(swapped.pad_of(PlayerId::P2), Some(3));
    assert_eq!(swapped.pad_of(PlayerId::P1), Some(1));

    // When P2 has no pad to trade (None) and P1 has pad-only gameplay + keyboard Escape Menu, P1 keeps pad 3.
    let mut p1_with_escape_menu = p1;
    p1_with_escape_menu.bind(GameAction::Menu, PlayerSource::Keyboard(KeyCode::Escape));
    let mut p2_no_pad = PlayerBindings::new();
    p2_no_pad.set_pad(None);
    p2_no_pad.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::Enter));
    let fresh_unswappable = InputSettings::from_players(vec![p1_with_escape_menu, p2_no_pad]);
    let protected = reconcile_recovered_input(fresh_unswappable, &local, &baseline);
    assert_eq!(protected.pad_of(PlayerId::P1), Some(3), "pad-only gameplay P1 with keyboard Menu must never be stranded");
    assert_eq!(protected.pad_of(PlayerId::P2), None);
}

#[test]
fn reconcile_recovered_input_assigns_required_pad_or_keeps_working_binding_for_pad_only_edit() {
    // Saved file has P1 keyboard-only (pad: None) and P2 on pad 1.
    let mut p1_saved = PlayerBindings::new();
    p1_saved.set_pad(None);
    p1_saved.bind(GameAction::MoveLeft, PlayerSource::Keyboard(KeyCode::KeyA));
    let mut p2_saved = PlayerBindings::new();
    p2_saved.set_pad(Some(1));
    p2_saved.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::A));
    let fresh = InputSettings::from_players(vec![p1_saved.clone(), p2_saved]);

    // While unreadable, P1 booted with defaults (pad 0) and rebound MoveLeft to a pad-only button.
    let baseline = InputSettings::default_two_player();
    let mut local = InputSettings::default_two_player();
    if let Some(p1) = local.player_mut(PlayerId::P1) {
        let existing: Vec<PlayerSource> = p1.bindings(GameAction::MoveLeft).to_vec();
        for source in existing {
            p1.unbind(GameAction::MoveLeft, &source);
        }
        p1.bind(GameAction::MoveLeft, PlayerSource::PadButton(GamepadButton::DPadLeft));
    }

    // Pad 0 is free, so reconciliation assigns pad 0 to P1 alongside the pad-only MoveLeft edit.
    let merged = reconcile_recovered_input(fresh, &local, &baseline);
    assert_eq!(merged.pad_of(PlayerId::P1), Some(0), "pad-only edit pulls its required pad");
    assert_eq!(
        merged.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveLeft),
        &[PlayerSource::PadButton(GamepadButton::DPadLeft)]
    );

    // If pad 0 is exclusively needed by a gamepad-only P2, P1 stays on its recovered MoveLeft instead of stranding either player.
    let mut p2_pad0_only = PlayerBindings::new();
    p2_pad0_only.set_pad(Some(0));
    p2_pad0_only.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::A));
    let fresh_locked = InputSettings::from_players(vec![p1_saved, p2_pad0_only]);
    let safe = reconcile_recovered_input(fresh_locked, &local, &baseline);
    assert_eq!(safe.pad_of(PlayerId::P2), Some(0));
    assert_eq!(safe.pad_of(PlayerId::P1), None);
    assert_eq!(
        safe.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveLeft),
        &[PlayerSource::Keyboard(KeyCode::KeyA)],
        "never persist an unusable pad-only action on a pad-less player"
    );
}

#[test]
fn recovery_preserves_usable_control_retries_ordered_pad_edits_and_honors_noop_capture()
-> Result<(), InputSettingsError> {
    let baseline = InputSettings::default_two_player();

    // Removing Space from fallback Action1 (retaining LMB + Pad A) against a pad-less
    // recovered P1 (Action1 = KeyQ + Pad A) restores LMB so Action1 stays usable.
    let mut fresh_padless_p1 = PlayerBindings::new();
    fresh_padless_p1.set_pad(None);
    fresh_padless_p1.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ));
    fresh_padless_p1.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::A));
    let fresh_padless = InputSettings::from_players(vec![
        fresh_padless_p1,
        input::default_player_template(1),
    ]);
    let mut local_remove_space = InputSettings::default_two_player();
    if let Some(p1) = local_remove_space.player_mut(PlayerId::P1) {
        p1.unbind(GameAction::Action1, &PlayerSource::Keyboard(KeyCode::Space));
    }
    let usable_outcome = super::reconcile::reconcile_recovered_input_checked(
        fresh_padless,
        &local_remove_space,
        &baseline,
    );
    assert!(usable_outcome.rejected_pad_transfers.is_empty());
    let p1_action1 = usable_outcome
        .settings
        .player(PlayerId::P1)
        .expect("P1")
        .bindings(GameAction::Action1);
    assert!(
        p1_action1.contains(&PlayerSource::Mouse(input::prelude::MouseButton::Left)),
        "surviving LMB must be restored when removing KeyQ leaves only an inert pad button"
    );
    assert!(!p1_action1.contains(&PlayerSource::Keyboard(KeyCode::KeyQ)));

    // Ordered pad-only edits: Action3 adds analog LT while Action4 replaces recovered
    // digital LT with RT — fixed-point retry commits both edits regardless of action order.
    let mut fresh_lt_on_a4 = InputSettings::default_two_player();
    fresh_lt_on_a4
        .rebind_with_swap(
            PlayerId::P1,
            GameAction::Action4,
            PlayerSource::PadButton(GamepadButton::LeftTrigger),
        )
        .expect("saved Action4 = digital LT");
    let mut local_two_pad_edits = InputSettings::default_two_player();
    local_two_pad_edits
        .rebind_with_swap(
            PlayerId::P1,
            GameAction::Action3,
            PlayerSource::PadAxis(
                input::GamepadAxis::LeftTrigger,
                input::AxisDirection::Positive,
            ),
        )
        .expect("local Action3 += analog LT");
    local_two_pad_edits
        .rebind_with_swap(
            PlayerId::P1,
            GameAction::Action4,
            PlayerSource::PadButton(GamepadButton::RightTrigger),
        )
        .expect("local Action4 = RT");
    let pad_retry_outcome = super::reconcile::reconcile_recovered_input_checked(
        fresh_lt_on_a4,
        &local_two_pad_edits,
        &baseline,
    );
    assert!(
        pad_retry_outcome.rejected_pad_transfers.is_empty(),
        "Action3 analog LT must succeed once Action4 releases digital LT"
    );
    let p1_pad_retry = pad_retry_outcome.settings.player(PlayerId::P1).expect("P1");
    assert!(p1_pad_retry.bindings(GameAction::Action3).contains(&PlayerSource::PadAxis(
        input::GamepadAxis::LeftTrigger,
        input::AxisDirection::Positive,
    )));
    assert!(
        p1_pad_retry
            .bindings(GameAction::Action4)
            .contains(&PlayerSource::PadButton(GamepadButton::RightTrigger))
    );

    // Capturing already-default Pad A on pad 0 while unreadable leaves settings clean
    // against fallback, yet recover_and_save_input must still honor the explicit pad claim.
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("input_capture_noop.json");
    let mut saved_kb_only = PlayerBindings::new();
    saved_kb_only.set_pad(None);
    saved_kb_only.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::Space));
    let saved_file = InputSettings::from_players(vec![
        saved_kb_only,
        input::default_player_template(1),
    ]);
    save(&path, &saved_file)?;

    let mut local_noop_capture = InputSettings::default_two_player();
    local_noop_capture
        .assign_pad_and_rebind(
            PlayerId::P1,
            0,
            GameAction::Action1,
            PlayerSource::PadButton(GamepadButton::A),
        )
        .expect("capture default A on pad 0");
    assert!(!local_noop_capture.is_dirty(), "matches fallback defaults cleanly");
    assert!(local_noop_capture.has_pending_recovery_intent());

    let (recovered, status) = super::recover_and_save_input(
        &path,
        None,
        &local_noop_capture,
        &baseline,
        false,
        false,
        None,
    )?;
    assert_eq!(status, LoadStatus::Clean);
    assert_eq!(
        recovered.pad_of(PlayerId::P1),
        Some(0),
        "explicit capture of default pad 0 must claim pad 0 over recovered pad: None"
    );
    assert!(
        recovered
            .player(PlayerId::P1)
            .expect("P1")
            .bindings(GameAction::Action1)
            .contains(&PlayerSource::PadButton(GamepadButton::A)),
        "explicit capture of default PadButton::A must also install the captured binding"
    );
    let mut pad_input = input::InputHandler::new();
    crate::test_support::frame(
        &mut pad_input,
        &[input::InputEvent::GamepadButtonPressed(0, GamepadButton::A)],
    );
    assert!(
        recovered.is_active(PlayerId::P1, GameAction::Action1, &pad_input),
        "captured pad 0 A button activates Action1 immediately after recovery"
    );
    let reloaded = load_or_create(&path);
    assert_eq!(reloaded.pad_of(PlayerId::P1), Some(0));
    assert!(
        reloaded
            .player(PlayerId::P1)
            .expect("P1")
            .bindings(GameAction::Action1)
            .contains(&PlayerSource::PadButton(GamepadButton::A))
    );

    // Clearing pending recovery intent after a clean save leaves no stale write queued.
    let mut clean_saved = InputSettings::default_two_player();
    clean_saved
        .assign_pad_swap(PlayerId::P1, Some(2))
        .expect("change P1 pad");
    assert!(clean_saved.has_pending_recovery_intent());
    let _ = clean_saved.take_dirty();
    clean_saved.clear_pending_recovery_intent();
    assert!(!clean_saved.has_pending_recovery_intent());
    assert!(!clean_saved.is_dirty());

    // Deferred binding edit freed by a peer's pad-only edit unblocks a previously
    // rejected pad removal in the next fixed-point pass.
    let mut fresh_p1_pad_only = PlayerBindings::new();
    fresh_p1_pad_only.set_pad(Some(0));
    fresh_p1_pad_only.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::A));
    let mut fresh_p2_holds_q = input::default_player_template(1);
    fresh_p2_holds_q.unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::ArrowUp));
    fresh_p2_holds_q.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ));
    let fresh_deferred_pad = InputSettings::from_players(vec![fresh_p1_pad_only, fresh_p2_holds_q]);

    let mut local_unblock_pad = InputSettings::default_two_player();
    local_unblock_pad
        .rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("local P1 Action1 = Q");
    local_unblock_pad
        .assign_pad_swap_for_actions(PlayerId::P1, None, &[GameAction::Action1])
        .expect("local P1 Keyboard Only under policy [Action1]");
    if let Some(p2) = local_unblock_pad.player_mut(PlayerId::P2) {
        p2.unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::ArrowUp));
    }
    let unblocked = super::reconcile::reconcile_recovered_input_checked(
        fresh_deferred_pad,
        &local_unblock_pad,
        &baseline,
    );
    assert!(
        unblocked.rejected_pad_transfers.is_empty(),
        "once P2 releases Q, P1 gets Q and Keyboard Only pad removal succeeds"
    );
    assert_eq!(unblocked.settings.pad_of(PlayerId::P1), None);
    assert!(
        unblocked
            .settings
            .player(PlayerId::P1)
            .expect("P1")
            .bindings(GameAction::Action1)
            .contains(&PlayerSource::Keyboard(KeyCode::KeyQ))
    );
    assert!(
        !unblocked
            .settings
            .player(PlayerId::P2)
            .expect("P2")
            .bindings(GameAction::MoveUp)
            .contains(&PlayerSource::Keyboard(KeyCode::KeyQ))
    );

    // Removing Space and rebinding Pad A -> RT on pad-less recovered P1 (KeyQ + Pad A)
    // still restores surviving LMB so Action1 does not become inert.
    let mut fresh_inert_check = PlayerBindings::new();
    fresh_inert_check.set_pad(None);
    fresh_inert_check.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ));
    fresh_inert_check.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::A));
    let mut local_remove_and_rt = InputSettings::default_two_player();
    if let Some(p1) = local_remove_and_rt.player_mut(PlayerId::P1) {
        p1.unbind(GameAction::Action1, &PlayerSource::Keyboard(KeyCode::Space));
    }
    local_remove_and_rt
        .rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::PadButton(GamepadButton::RightTrigger))
        .expect("rebind Action1 pad to RT");
    let non_inert = super::reconcile::reconcile_recovered_input_checked(
        InputSettings::from_players(vec![fresh_inert_check, input::default_player_template(1)]),
        &local_remove_and_rt,
        &baseline,
    );
    let non_inert_a1 = non_inert.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::Action1);
    assert!(non_inert_a1.contains(&PlayerSource::Mouse(input::prelude::MouseButton::Left)));
    assert!(non_inert_a1.contains(&PlayerSource::PadButton(GamepadButton::RightTrigger)));

    // Capturing default pad 0/A and then rebinding keyboard Space -> KeyQ preserves BOTH A and KeyQ.
    let mut fresh_space_only = PlayerBindings::new();
    fresh_space_only.set_pad(None);
    fresh_space_only.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::Space));
    let mut local_capture_plus_kb = InputSettings::default_two_player();
    local_capture_plus_kb
        .assign_pad_and_rebind(PlayerId::P1, 0, GameAction::Action1, PlayerSource::PadButton(GamepadButton::A))
        .expect("capture default A on pad 0");
    local_capture_plus_kb
        .rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("rebind keyboard to Q");
    let mixed_capture = super::reconcile::reconcile_recovered_input_checked(
        InputSettings::from_players(vec![fresh_space_only, input::default_player_template(1)]),
        &local_capture_plus_kb,
        &baseline,
    );
    assert_eq!(mixed_capture.settings.pad_of(PlayerId::P1), Some(0));
    let mixed_a1 = mixed_capture.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::Action1);
    assert!(mixed_a1.contains(&PlayerSource::Keyboard(KeyCode::KeyQ)));
    assert!(mixed_a1.contains(&PlayerSource::PadButton(GamepadButton::A)));

    // Resetting P1 frees recovered Action3 = KeyQ so P2's Action3 = KeyQ succeeds inside the retry loop.
    let mut fresh_p1_q = InputSettings::default_two_player();
    fresh_p1_q
        .rebind_with_swap(PlayerId::P1, GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("saved P1 Action3 = Q");
    let mut local_reset_then_p2_q = InputSettings::default_two_player();
    local_reset_then_p2_q.reset_player_to_defaults(PlayerId::P1).expect("reset P1");
    local_reset_then_p2_q
        .rebind_with_swap(PlayerId::P2, GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("local P2 Action3 = Q");
    let reset_unblocked = super::reconcile::reconcile_recovered_input_checked(
        fresh_p1_q,
        &local_reset_then_p2_q,
        &baseline,
    );
    assert!(reset_unblocked.rejected_pad_transfers.is_empty());
    assert!(reset_unblocked.settings.player(PlayerId::P2).expect("P2").bindings(GameAction::Action3).contains(&PlayerSource::Keyboard(KeyCode::KeyQ)));
    assert!(!reset_unblocked.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::Action3).contains(&PlayerSource::Keyboard(KeyCode::KeyQ)));

    // Materialized P3 default capture (pad 2 / A) reconciles over recovered P3 (pad 5 / B).
    let mut fresh_p3_custom = PlayerBindings::new();
    fresh_p3_custom.set_pad(Some(5));
    fresh_p3_custom.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::B));
    let fresh_with_p3 = InputSettings::from_players(vec![
        input::default_player_template(0),
        input::default_player_template(1),
        fresh_p3_custom,
    ]);
    let mut local_p3_capture = InputSettings::default_two_player();
    local_p3_capture.ensure_local_players(3);
    local_p3_capture
        .assign_pad_and_rebind(PlayerId(2), 2, GameAction::Action1, PlayerSource::PadButton(GamepadButton::A))
        .expect("capture default P3 pad 2 / A");
    let p3_captured = super::reconcile::reconcile_recovered_input_checked(
        fresh_with_p3,
        &local_p3_capture,
        &baseline,
    );
    assert_eq!(p3_captured.settings.pad_of(PlayerId(2)), Some(2));
    assert!(p3_captured.settings.player(PlayerId(2)).expect("P3").bindings(GameAction::Action1).contains(&PlayerSource::PadButton(GamepadButton::A)));

    // Rejected inferred pad-only edit must roll back its pad transfer from P2 too.
    let mut fresh_p1_lt = PlayerBindings::new();
    fresh_p1_lt.bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ));
    fresh_p1_lt.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::Space));
    fresh_p1_lt.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::LeftTrigger));
    let mut fresh_p2_pad0 = PlayerBindings::new();
    fresh_p2_pad0.set_pad(Some(0));
    fresh_p2_pad0.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::Enter));
    fresh_p2_pad0.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::A));
    let mut local_a3_lt = InputSettings::default_two_player();
    local_a3_lt
        .rebind_with_swap(
            PlayerId::P1,
            GameAction::Action3,
            PlayerSource::PadAxis(input::GamepadAxis::LeftTrigger, input::AxisDirection::Positive),
        )
        .expect("fallback accepts Action3 = analog LT");
    let inferred_rejected = super::reconcile::reconcile_recovered_input_checked(
        InputSettings::from_players(vec![fresh_p1_lt, fresh_p2_pad0]),
        &local_a3_lt,
        &baseline,
    );
    assert!(!inferred_rejected.rejected_pad_transfers.is_empty());
    assert_eq!(inferred_rejected.settings.pad_of(PlayerId::P1), None);
    assert_eq!(inferred_rejected.settings.pad_of(PlayerId::P2), Some(0));
    Ok(())
}
