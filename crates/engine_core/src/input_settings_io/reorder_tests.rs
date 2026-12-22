use input::{GameAction, InputSettings, PlayerId, PlayerSource};
use winit::keyboard::KeyCode;

use super::reconcile::reconcile_recovered_input_checked;
use super::{load_or_create, load_with_former_and_status, recover_and_save_input};

#[test]
fn cancelled_temporary_binding_preserves_independent_reorder_during_migration() {
    let dir = std::env::temp_dir().join(format!(
        "insiculous_reorder_cancel_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let former_path = dir.join("former_reorder_cancel.json");
    let primary_path = dir.join("primary_reorder_cancel.json");

    let mut base_p1 = input::default_player_template(0);
    base_p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ));
    let base_settings = InputSettings::from_players(vec![base_p1, input::default_player_template(1)]);
    super::save(&former_path, &base_settings).expect("save former settings");

    let (mut local, _) = load_with_former_and_status(&primary_path, &former_path);
    let baseline = local.clone();
    if let Some(p1) = local.player_mut(PlayerId::P1) {
        p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyE));
        p1.reorder_bindings(
            GameAction::MoveUp,
            &[
                PlayerSource::Keyboard(KeyCode::KeyQ),
                PlayerSource::Keyboard(KeyCode::KeyW),
                PlayerSource::Keyboard(KeyCode::KeyE),
            ],
        );
    }
    local.assign_pad_swap(PlayerId::P2, Some(2)).expect("assign P2 pad 2");
    if let Some(p1) = local.player_mut(PlayerId::P1) {
        p1.unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::KeyE));
    }

    let (recovered, _) = recover_and_save_input(
        &primary_path,
        Some(&former_path),
        &local,
        &baseline,
        true,
        false,
        None,
    )
    .expect("recover cancelled temp binding with reorder");
    let rec_up = recovered.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveUp);
    let q_pos = rec_up
        .iter()
        .position(|s| *s == PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("Q present");
    let w_pos = rec_up
        .iter()
        .position(|s| *s == PlayerSource::Keyboard(KeyCode::KeyW))
        .expect("W present");
    assert!(q_pos < w_pos, "recovered MoveUp must keep [Q, W] order");

    let mut reloaded = load_or_create(&primary_path);
    reloaded
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyS))
        .expect("MoveUp = S swaps leading Q onto MoveDown");
    let down = reloaded.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveDown);
    assert!(down.contains(&PlayerSource::Keyboard(KeyCode::KeyQ)), "Q swaps onto MoveDown");
    assert!(!down.contains(&PlayerSource::Keyboard(KeyCode::KeyW)), "W does not swap");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn deferred_rebind_retry_preserves_later_committed_reorder() {
    let baseline = InputSettings::default_two_player();
    let mut fresh = InputSettings::default_two_player();
    fresh
        .player_mut(PlayerId::P1)
        .expect("P1")
        .bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ));

    let mut local = InputSettings::default_two_player();
    local
        .rebind_with_swap(PlayerId::P1, GameAction::Action4, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("Action4 = Q locally");
    if let Some(p1) = local.player_mut(PlayerId::P1) {
        p1.bind(GameAction::Action4, PlayerSource::Keyboard(KeyCode::KeyK));
        p1.reorder_bindings(
            GameAction::Action4,
            &[
                PlayerSource::Keyboard(KeyCode::KeyK),
                PlayerSource::Keyboard(KeyCode::KeyQ),
            ],
        );
    }
    local
        .rebind_with_swap(PlayerId::P1, GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyR))
        .expect("Action3 = R releases Q");

    let out = reconcile_recovered_input_checked(fresh, &local, &baseline);
    assert!(out.rejected_pad_transfers.is_empty());
    let mut settings = out.settings;
    let action4_keys: Vec<PlayerSource> = settings
        .player(PlayerId::P1)
        .expect("P1")
        .bindings(GameAction::Action4)
        .iter()
        .copied()
        .filter(|source| matches!(source, PlayerSource::Keyboard(_)))
        .collect();
    assert_eq!(
        action4_keys,
        vec![
            PlayerSource::Keyboard(KeyCode::KeyK),
            PlayerSource::Keyboard(KeyCode::KeyQ),
        ],
        "deferred Action4 = Q retry must preserve later [K, Q] keyboard order"
    );

    settings
        .rebind_with_swap(PlayerId::P1, GameAction::Action4, PlayerSource::Keyboard(KeyCode::KeyR))
        .expect("Action4 = R swaps leading K onto Action3");
    let action3 = settings.player(PlayerId::P1).expect("P1").bindings(GameAction::Action3);
    assert!(action3.contains(&PlayerSource::Keyboard(KeyCode::KeyK)), "K swaps onto Action3");
    assert!(!action3.contains(&PlayerSource::Keyboard(KeyCode::KeyQ)), "Q stays off Action3");
}

#[test]
fn cloned_draft_assign_pad_copied_back_persists_across_recovery() {
    let dir = std::env::temp_dir().join(format!(
        "insiculous_draft_pad_copy_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let former_path = dir.join("former_draft_pad.json");
    let primary_path = dir.join("primary_draft_pad.json");

    let defaults = InputSettings::default_two_player();
    super::save(&former_path, &defaults).expect("save former defaults");

    let (mut local, _) = load_with_former_and_status(&primary_path, &former_path);
    let baseline = local.clone();

    let mut draft = local.clone();
    draft.assign_pad(PlayerId::P1, Some(2));
    *local.player_mut(PlayerId::P1).expect("P1") = draft.player(PlayerId::P1).expect("P1").clone();
    assert!(local.is_dirty() && local.has_pending_recovery_intent());

    let (recovered, _) = recover_and_save_input(
        &primary_path,
        Some(&former_path),
        &local,
        &baseline,
        true,
        false,
        None,
    )
    .expect("recover copied draft pad edit");
    assert_eq!(recovered.pad_of(PlayerId::P1), Some(2));

    let reloaded = load_or_create(&primary_path);
    assert_eq!(reloaded.pad_of(PlayerId::P1), Some(2));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn temporary_binding_supporting_intervening_rebind_is_not_cancelled_during_recovery() {
    let baseline = InputSettings::default_two_player();
    let fresh = InputSettings::default_two_player();
    let mut local = InputSettings::default_two_player();

    local
        .player_mut(PlayerId::P1)
        .expect("P1")
        .bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ));
    local
        .rebind_with_swap(PlayerId::P1, GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyW))
        .expect("Action3 = W succeeds because MoveUp temporarily holds Q");
    local
        .player_mut(PlayerId::P1)
        .expect("P1")
        .unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::KeyQ));

    let out = reconcile_recovered_input_checked(fresh, &local, &baseline);
    assert!(out.rejected_pad_transfers.is_empty());
    let p1 = out.settings.player(PlayerId::P1).expect("P1");
    assert!(
        p1.bindings(GameAction::Action3).contains(&PlayerSource::Keyboard(KeyCode::KeyW)),
        "Action3 must keep W after recovery"
    );
    assert!(
        !p1.bindings(GameAction::MoveUp)
            .iter()
            .any(|source| matches!(source, PlayerSource::Keyboard(_))),
        "MoveUp must have no keyboard binding after temporary Q is removed"
    );
}

#[test]
fn noop_confirmation_of_non_leading_binding_preserves_swap_priority_during_migration() {
    let dir = std::env::temp_dir().join(format!(
        "insiculous_noop_confirm_priority_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let former_path = dir.join("former_noop_priority.json");
    let primary_path = dir.join("primary_noop_priority.json");

    let mut base_p1 = input::default_player_template(0);
    base_p1.unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::KeyW));
    base_p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ));
    base_p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyW));
    let base_settings = InputSettings::from_players(vec![base_p1, input::default_player_template(1)]);
    super::save(&former_path, &base_settings).expect("save former [Q, W]");

    let (mut local, _) = load_with_former_and_status(&primary_path, &former_path);
    let baseline = local.clone();
    local
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyW))
        .expect("confirm non-leading W");
    local
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyS))
        .expect("MoveUp = S swaps leading Q onto MoveDown");

    let (recovered, _) = recover_and_save_input(
        &primary_path,
        Some(&former_path),
        &local,
        &baseline,
        true,
        false,
        None,
    )
    .expect("recover noop confirmation + swap");
    let down = recovered.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveDown);
    assert!(down.contains(&PlayerSource::Keyboard(KeyCode::KeyQ)), "Q swaps onto MoveDown");
    assert!(!down.contains(&PlayerSource::Keyboard(KeyCode::KeyW)), "W does not swap");

    let reloaded = load_or_create(&primary_path);
    let reloaded_down = reloaded.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveDown);
    assert!(reloaded_down.contains(&PlayerSource::Keyboard(KeyCode::KeyQ)));
    assert!(!reloaded_down.contains(&PlayerSource::Keyboard(KeyCode::KeyW)));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn deferred_reset_succeeds_after_cross_player_pad_swap_and_binding_release() {
    let baseline = InputSettings::default_two_player();
    let mut fresh = InputSettings::default_two_player();
    fresh
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::ArrowUp))
        .expect("fresh swaps W onto P2 MoveUp and ArrowUp onto P1 MoveUp");

    let mut local = InputSettings::default_two_player();
    local.reset_player_to_defaults(PlayerId::P1).expect("reset P1");
    local.assign_pad_swap(PlayerId::P2, Some(0)).expect("P2 claims pad 0, swapping P1 to pad 1");
    local
        .rebind_with_swap(PlayerId::P2, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyI))
        .expect("P2 MoveUp = I releases W");

    let out = reconcile_recovered_input_checked(fresh, &local, &baseline);
    assert!(out.rejected_pad_transfers.is_empty());
    let p1 = out.settings.player(PlayerId::P1).expect("P1");
    let p2 = out.settings.player(PlayerId::P2).expect("P2");
    assert!(
        p1.bindings(GameAction::MoveUp).contains(&PlayerSource::Keyboard(KeyCode::KeyW)),
        "deferred P1 reset restores W once P2 releases it"
    );
    assert_eq!(p1.pad(), Some(1), "P1 retains pad 1 from P2's later pad swap");
    assert_eq!(p2.pad(), Some(0), "P2 retains pad 0");
    assert!(p2.bindings(GameAction::MoveUp).contains(&PlayerSource::Keyboard(KeyCode::KeyI)));
}

#[test]
fn clone_restoration_followed_by_rebind_ending_shared_control_keeps_restored_movement() {
    let dir = std::env::temp_dir().join(format!(
        "insiculous_clone_restore_end_share_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let former_path = dir.join("former_end_share.json");
    let primary_path = dir.join("primary_end_share.json");
    let former_json = r#"{
        "version": 2,
        "players": [
            {
                "pad": null,
                "bindings": [
                    { "action": "MoveUp", "sources": [{ "Keyboard": "KeyW" }] },
                    { "action": "Action1", "sources": [{ "Keyboard": "KeyQ" }] }
                ]
            },
            {
                "pad": null,
                "bindings": [
                    { "action": "Action1", "sources": [{ "Keyboard": "KeyQ" }] }
                ]
            }
        ]
    }"#;
    std::fs::write(&former_path, former_json).expect("write former shared json");

    let (mut local, _) = load_with_former_and_status(&primary_path, &former_path);
    let baseline = local.clone();
    let original_p1 = local.player(PlayerId::P1).expect("P1").clone();
    local
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyI))
        .expect("MoveUp = I");
    *local.player_mut(PlayerId::P1).expect("P1") = original_p1;
    local
        .rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyR))
        .expect("Action1 = R ends sharing of Q");

    let (recovered, _) = recover_and_save_input(
        &primary_path,
        Some(&former_path),
        &local,
        &baseline,
        true,
        false,
        None,
    )
    .expect("recover clone restore + rebind ending share");
    assert_eq!(
        recovered.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveUp),
        &[PlayerSource::Keyboard(KeyCode::KeyW)],
        "canceled MoveUp = I must not resurrect"
    );
    assert_eq!(
        recovered.player(PlayerId::P1).expect("P1").bindings(GameAction::Action1),
        &[PlayerSource::Keyboard(KeyCode::KeyR)]
    );
    assert_eq!(
        recovered.player(PlayerId::P2).expect("P2").bindings(GameAction::Action1),
        &[PlayerSource::Keyboard(KeyCode::KeyQ)]
    );

    let reloaded = load_or_create(&primary_path);
    assert_eq!(
        reloaded.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveUp),
        &[PlayerSource::Keyboard(KeyCode::KeyW)]
    );
    assert_eq!(
        reloaded.player(PlayerId::P1).expect("P1").bindings(GameAction::Action1),
        &[PlayerSource::Keyboard(KeyCode::KeyR)]
    );
    assert_eq!(
        reloaded.player(PlayerId::P2).expect("P2").bindings(GameAction::Action1),
        &[PlayerSource::Keyboard(KeyCode::KeyQ)]
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn keyboard_only_replacement_against_primary_v1_with_axis_preserves_legacy_stick_and_summary() {
    use input::{AxisDirection, GamepadAxis, InputEvent, InputHandler};

    let dir = std::env::temp_dir().join(format!(
        "insiculous_kb_primary_v1_axis_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let former_path = dir.join("former_kb_only_v1.json");
    let primary_path = dir.join("primary_with_axis_v1.json");

    let former_v1 = r#"{
        "version": 1,
        "players": [
            {
                "pad": 0,
                "bindings": [
                    { "action": "MoveRight", "sources": [{ "Keyboard": "KeyD" }] }
                ]
            }
        ]
    }"#;
    let primary_v1 = r#"{
        "version": 1,
        "players": [
            {
                "pad": 0,
                "bindings": [
                    { "action": "MoveRight", "sources": [
                        { "Keyboard": "KeyD" },
                        { "PadAxis": ["LeftStickX", "Positive"] }
                    ]}
                ]
            }
        ]
    }"#;
    std::fs::write(&former_path, former_v1).expect("write former v1");

    let (mut local, _) = load_with_former_and_status(&primary_path, &former_path);
    assert_eq!(
        local.action_summary(PlayerId::P1, GameAction::MoveRight),
        "D / L-Stick Right (analog)"
    );
    assert_eq!(
        local.action_summary(PlayerId::P1, GameAction::MoveLeft),
        "L-Stick Left (analog)"
    );
    let baseline = local.clone();
    if let Some(p1) = local.player_mut(PlayerId::P1) {
        p1.unbind(GameAction::MoveRight, &PlayerSource::Keyboard(KeyCode::KeyD));
        p1.bind(GameAction::MoveRight, PlayerSource::Keyboard(KeyCode::KeyL));
    }

    // Before migration flushes, a primary v1 file appears with an explicit LeftStickX+ binding.
    std::fs::write(&primary_path, primary_v1).expect("write primary v1 with axis");
    let (recovered, _) = recover_and_save_input(
        &primary_path,
        Some(&former_path),
        &local,
        &baseline,
        true,
        false,
        None,
    )
    .expect("recover keyboard replacement against primary v1 with axis");

    let mut stick_right = InputHandler::new();
    stick_right.queue_event(InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickX, 0.8));
    stick_right.process_queued_events();
    assert!(
        recovered.player(PlayerId::P1).expect("P1").has_legacy_axis(GameAction::MoveRight),
        "keyboard-only edit must preserve MoveRight legacy implicit stick"
    );
    assert!(
        recovered
            .player(PlayerId::P1)
            .expect("P1")
            .bindings(GameAction::MoveRight)
            .contains(&PlayerSource::PadAxis(GamepadAxis::LeftStickX, AxisDirection::Positive)),
        "recovered explicit LeftStickX+ binding must survive keyboard-only edit"
    );
    assert!((recovered.move_x(PlayerId::P1, &stick_right) - 0.8).abs() < 0.01);

    let reloaded = load_or_create(&primary_path);
    assert!(reloaded.player(PlayerId::P1).expect("P1").has_legacy_axis(GameAction::MoveRight));
    assert!((reloaded.move_x(PlayerId::P1, &stick_right) - 0.8).abs() < 0.01);
    assert!(reloaded
        .player(PlayerId::P1)
        .expect("P1")
        .bindings(GameAction::MoveRight)
        .contains(&PlayerSource::Keyboard(KeyCode::KeyL)));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn clone_restore_with_existing_reserved_source_and_aborted_axis_replacement_preserve_controls() {
    use input::{AxisDirection, GamepadAxis, InputEvent, InputHandler};

    let dir = std::env::temp_dir().join(format!(
        "insiculous_reserved_and_aborted_axis_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");

    // Existing Cancel = Escape on a loaded file must not cause clone restoration to fail.
    let former_res = dir.join("former_cancel_esc.json");
    let primary_res = dir.join("primary_cancel_esc.json");
    let cancel_esc_json = r#"{
        "version": 2,
        "players": [
            {
                "pad": null,
                "bindings": [
                    { "action": "MoveUp", "sources": [{ "Keyboard": "KeyW" }] },
                    { "action": "Cancel", "sources": [{ "Keyboard": "Escape" }] }
                ]
            }
        ]
    }"#;
    std::fs::write(&former_res, cancel_esc_json).expect("write former cancel esc");
    let (mut local_res, _) = load_with_former_and_status(&primary_res, &former_res);
    let base_res = local_res.clone();
    let orig_p1 = local_res.player(PlayerId::P1).expect("P1").clone();
    local_res
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyI))
        .expect("MoveUp = I");
    *local_res.player_mut(PlayerId::P1).expect("P1") = orig_p1;
    let (rec_res, _) = recover_and_save_input(
        &primary_res, Some(&former_res), &local_res, &base_res, true, false, None,
    )
    .expect("recover clone restore with existing Cancel = Escape");
    assert_eq!(
        rec_res.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveUp),
        &[PlayerSource::Keyboard(KeyCode::KeyW)]
    );
    let reload_res = load_or_create(&primary_res);
    assert_eq!(
        reload_res.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveUp),
        &[PlayerSource::Keyboard(KeyCode::KeyW)]
    );

    // Temporarily removing Cancel = Escape via player_mut, binding Q, then restoring the
    // original clone must still restore Cancel = Escape during recovery and after reload.
    let former_esc = dir.join("former_remove_esc.json");
    let primary_esc = dir.join("primary_remove_esc.json");
    std::fs::write(&former_esc, cancel_esc_json).expect("write former remove esc");
    let (mut local_esc, _) = load_with_former_and_status(&primary_esc, &former_esc);
    let base_esc = local_esc.clone();
    let orig_esc_p1 = local_esc.player(PlayerId::P1).expect("P1").clone();
    if let Some(p1) = local_esc.player_mut(PlayerId::P1) {
        p1.unbind(GameAction::Cancel, &PlayerSource::Keyboard(KeyCode::Escape));
        p1.bind(GameAction::Cancel, PlayerSource::Keyboard(KeyCode::KeyQ));
    }
    *local_esc.player_mut(PlayerId::P1).expect("P1") = orig_esc_p1;
    let (rec_esc, _) = recover_and_save_input(
        &primary_esc, Some(&former_esc), &local_esc, &base_esc, true, false, None,
    )
    .expect("recover remove-Escape then clone restore");
    assert_eq!(
        rec_esc.player(PlayerId::P1).expect("P1").bindings(GameAction::Cancel),
        &[PlayerSource::Keyboard(KeyCode::Escape)]
    );
    let reload_esc = load_or_create(&primary_esc);
    assert_eq!(
        reload_esc.player(PlayerId::P1).expect("P1").bindings(GameAction::Cancel),
        &[PlayerSource::Keyboard(KeyCode::Escape)]
    );

    // Aborting an axis replacement (`MoveRight: LeftStickX+ -> RightStickX+`) when a later
    // `MoveUp = RightStickX+` claims RightStickX+ must also cancel `legacy_axis_override` so
    // MoveRight keeps its working legacy implicit left-stick movement.
    let abort_path = dir.join("aborted_axis_v1.json");
    let v1_action3_rs = r#"{
        "version": 1,
        "players": [
            {
                "pad": 0,
                "bindings": [
                    { "action": "Action3", "sources": [{ "PadAxis": ["RightStickX", "Positive"] }] }
                ]
            }
        ]
    }"#;
    std::fs::write(&abort_path, v1_action3_rs).expect("write v1 action3 rs");
    let baseline = InputSettings::default_two_player();
    let mut local_abort = InputSettings::default_two_player();
    if let Some(p1) = local_abort.player_mut(PlayerId::P1) {
        p1.unbind(
            GameAction::MoveRight,
            &PlayerSource::PadAxis(GamepadAxis::LeftStickX, AxisDirection::Positive),
        );
        p1.bind(
            GameAction::MoveRight,
            PlayerSource::PadAxis(GamepadAxis::RightStickX, AxisDirection::Positive),
        );
    }
    local_abort
        .rebind_with_swap(
            PlayerId::P1,
            GameAction::MoveUp,
            PlayerSource::PadAxis(GamepadAxis::RightStickX, AxisDirection::Positive),
        )
        .expect("MoveUp = RightStickX+ swaps LeftStickY+ onto MoveRight locally");
    let (rec_abort, _) = recover_and_save_input(
        &abort_path, None, &local_abort, &baseline, true, false, None,
    )
    .expect("recover aborted axis replacement");
    let mut stick_right = InputHandler::new();
    stick_right.queue_event(InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickX, 0.8));
    stick_right.process_queued_events();
    assert!(
        rec_abort.player(PlayerId::P1).expect("P1").has_legacy_axis(GameAction::MoveRight),
        "aborted axis replacement must keep MoveRight legacy stick movement"
    );
    assert!((rec_abort.move_x(PlayerId::P1, &stick_right) - 0.8).abs() < 0.01);
    let reload_abort = load_or_create(&abort_path);
    assert!(reload_abort.player(PlayerId::P1).expect("P1").has_legacy_axis(GameAction::MoveRight));
    assert!((reload_abort.move_x(PlayerId::P1, &stick_right) - 0.8).abs() < 0.01);

    let _ = std::fs::remove_dir_all(&dir);
}
