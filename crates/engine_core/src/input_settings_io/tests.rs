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
