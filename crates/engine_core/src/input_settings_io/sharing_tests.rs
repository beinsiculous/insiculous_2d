use input::{
    AxisDirection, GameAction, GamepadAxis, InputEvent, InputHandler, InputSettings, PlayerId,
    PlayerSource,
};
use winit::keyboard::KeyCode;

use super::{load_or_create, load_with_former_and_status, recover_and_save_input, save};

#[test]
fn noop_confirmation_preserves_leading_alternate_when_confirmed_key_is_absent_from_primary() {
    let dir = std::env::temp_dir().join(format!(
        "insiculous_confirm_priority_diff_primary_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let former_path = dir.join("former_qw.json");
    let primary_path = dir.join("primary_qk.json");

    let mut former_p1 = input::default_player_template(0);
    former_p1.unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::KeyW));
    former_p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ));
    former_p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyW));
    save(&former_path, &InputSettings::from_players(vec![former_p1, input::default_player_template(1)]))
        .expect("save former [Q, W]");

    let (mut local, _) = load_with_former_and_status(&primary_path, &former_path);
    let baseline = local.clone();
    local
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyW))
        .expect("confirm W while Q leads");
    local
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyS))
        .expect("MoveUp = S swaps leading Q onto MoveDown");

    // Primary file appears with MoveUp = [Q, K] (W is absent).
    let mut primary_p1 = input::default_player_template(0);
    primary_p1.unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::KeyW));
    primary_p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ));
    primary_p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyK));
    save(&primary_path, &InputSettings::from_players(vec![primary_p1, input::default_player_template(1)]))
        .expect("save primary [Q, K]");

    let (recovered, _) = recover_and_save_input(
        &primary_path, Some(&former_path), &local, &baseline, true, false, None,
    )
    .expect("recover against differing primary");
    let down = recovered.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveDown);
    assert!(down.contains(&PlayerSource::Keyboard(KeyCode::KeyQ)), "leading Q swaps onto MoveDown");
    assert!(!down.contains(&PlayerSource::Keyboard(KeyCode::KeyW)), "confirmed W stays off MoveDown");

    let reloaded = load_or_create(&primary_path);
    let reloaded_down = reloaded.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveDown);
    assert!(reloaded_down.contains(&PlayerSource::Keyboard(KeyCode::KeyQ)));
    assert!(!reloaded_down.contains(&PlayerSource::Keyboard(KeyCode::KeyW)));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn later_intentional_sharing_does_not_suppress_earlier_conflict_swap_during_recovery() {
    let dir = std::env::temp_dir().join(format!(
        "insiculous_point_in_time_sharing_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let former_path = dir.join("former_k.json");
    let primary_path = dir.join("primary_q.json");

    let mut former_p1 = input::default_player_template(0);
    former_p1.bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyK));
    save(&former_path, &InputSettings::from_players(vec![former_p1, input::default_player_template(1)]))
        .expect("save former Action3 = K");

    let (mut local, _) = load_with_former_and_status(&primary_path, &former_path);
    let baseline = local.clone();
    if let Some(p1) = local.player_mut(PlayerId::P1) {
        p1.unbind(GameAction::Action1, &PlayerSource::Keyboard(KeyCode::Space));
        p1.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ));
    }
    local
        .rebind_with_swap(PlayerId::P1, GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyW))
        .expect("Action3 = W swaps K onto MoveUp");
    local
        .player_mut(PlayerId::P1)
        .expect("P1")
        .bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ));

    // Primary differs only by having Action3 = Q.
    let mut primary_p1 = input::default_player_template(0);
    primary_p1.bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ));
    save(&primary_path, &InputSettings::from_players(vec![primary_p1, input::default_player_template(1)]))
        .expect("save primary Action3 = Q");

    let (recovered, _) = recover_and_save_input(
        &primary_path, Some(&former_path), &local, &baseline, true, false, None,
    )
    .expect("recover point-in-time sharing sequence");
    let p1 = recovered.player(PlayerId::P1).expect("P1");
    assert!(p1.bindings(GameAction::Action1).contains(&PlayerSource::Keyboard(KeyCode::KeyQ)));
    assert!(p1.bindings(GameAction::Action3).contains(&PlayerSource::Keyboard(KeyCode::KeyW)));
    assert!(p1.bindings(GameAction::Action3).contains(&PlayerSource::Keyboard(KeyCode::KeyQ)));
    assert!(p1.bindings(GameAction::MoveUp).contains(&PlayerSource::Keyboard(KeyCode::Space)));
    assert!(!p1.bindings(GameAction::MoveUp).contains(&PlayerSource::Keyboard(KeyCode::KeyW)));

    let reloaded = load_or_create(&primary_path);
    let p1_reloaded = reloaded.player(PlayerId::P1).expect("P1");
    assert!(p1_reloaded.bindings(GameAction::Action3).contains(&PlayerSource::Keyboard(KeyCode::KeyW)));
    assert!(p1_reloaded.bindings(GameAction::Action3).contains(&PlayerSource::Keyboard(KeyCode::KeyQ)));
    assert!(p1_reloaded.bindings(GameAction::MoveUp).contains(&PlayerSource::Keyboard(KeyCode::Space)));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn keyboard_only_migration_edit_preserves_explicit_axis_in_v2_primary() {

    let dir = std::env::temp_dir().join(format!(
        "insiculous_kb_migration_v2_primary_axis_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let former_path = dir.join("former_v1_kb_only.json");
    let primary_path = dir.join("primary_v2_explicit_axis.json");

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
    let primary_v2 = r#"{
        "version": 2,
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
    let baseline = local.clone();
    if let Some(p1) = local.player_mut(PlayerId::P1) {
        p1.unbind(GameAction::MoveRight, &PlayerSource::Keyboard(KeyCode::KeyD));
        p1.bind(GameAction::MoveRight, PlayerSource::Keyboard(KeyCode::KeyL));
    }

    // Primary v2 file arrives with explicit LeftStickX+ and legacy_implicit_axes == 0.
    std::fs::write(&primary_path, primary_v2).expect("write primary v2");
    let (recovered, _) = recover_and_save_input(
        &primary_path, Some(&former_path), &local, &baseline, true, false, None,
    )
    .expect("recover keyboard-only edit against v2 primary");

    let mut stick_right = InputHandler::new();
    stick_right.queue_event(InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickX, 0.8));
    stick_right.process_queued_events();
    let rec_right = recovered.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveRight);
    assert!(rec_right.contains(&PlayerSource::Keyboard(KeyCode::KeyL)));
    assert!(rec_right.contains(&PlayerSource::PadAxis(GamepadAxis::LeftStickX, AxisDirection::Positive)));
    assert!((recovered.move_x(PlayerId::P1, &stick_right) - 0.8).abs() < 0.01);

    let reloaded = load_or_create(&primary_path);
    let reload_right = reloaded.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveRight);
    assert!(reload_right.contains(&PlayerSource::Keyboard(KeyCode::KeyL)));
    assert!(reload_right.contains(&PlayerSource::PadAxis(GamepadAxis::LeftStickX, AxisDirection::Positive)));
    assert!((reloaded.move_x(PlayerId::P1, &stick_right) - 0.8).abs() < 0.01);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn direct_replay_resolves_legacy_implicit_axis_ownership_against_appearing_v1_primary() {

    let dir = std::env::temp_dir().join(format!(
        "insiculous_v2_former_v1_primary_legacy_conflict_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let former_path = dir.join("former_v2.json");
    let primary_path = dir.join("primary_v1.json");

    let former_v2 = r#"{
        "version": 2,
        "players": [
            {
                "pad": 0,
                "bindings": [
                    { "action": "Action1", "sources": [{ "PadAxis": ["RightStickX", "Positive"] }] }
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
                    { "action": "Action1", "sources": [{ "PadAxis": ["RightStickX", "Positive"] }] }
                ]
            }
        ]
    }"#;
    std::fs::write(&former_path, former_v2).expect("write former v2");

    let (mut local, _) = load_with_former_and_status(&primary_path, &former_path);
    let baseline = local.clone();
    if let Some(p1) = local.player_mut(PlayerId::P1) {
        p1.unbind(
            GameAction::Action1,
            &PlayerSource::PadAxis(GamepadAxis::RightStickX, AxisDirection::Positive),
        );
        p1.bind(
            GameAction::Action1,
            PlayerSource::PadAxis(GamepadAxis::LeftStickX, AxisDirection::Positive),
        );
    }

    // Older instance creates a primary v1 file (enabling implicit left-stick movement).
    std::fs::write(&primary_path, primary_v1).expect("write primary v1");
    let (recovered, _) = recover_and_save_input(
        &primary_path, Some(&former_path), &local, &baseline, true, false, None,
    )
    .expect("recover v2 former onto v1 primary");

    let mut left_stick = InputHandler::new();
    left_stick.queue_event(InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickX, 0.8));
    left_stick.process_queued_events();
    let mut right_stick = InputHandler::new();
    right_stick.queue_event(InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, 0.8));
    right_stick.process_queued_events();

    assert!(recovered.is_active(PlayerId::P1, GameAction::Action1, &left_stick));
    assert_eq!(
        recovered.move_x(PlayerId::P1, &left_stick),
        0.0,
        "LeftStickX+ must not trigger both Action1 and MoveRight"
    );
    assert!(
        (recovered.move_x(PlayerId::P1, &right_stick) - 0.8).abs() < 0.01,
        "displaced RightStickX+ swaps onto MoveRight so rightward movement stays usable"
    );

    let reloaded = load_or_create(&primary_path);
    assert!(reloaded.is_active(PlayerId::P1, GameAction::Action1, &left_stick));
    assert_eq!(reloaded.move_x(PlayerId::P1, &left_stick), 0.0);
    assert!((reloaded.move_x(PlayerId::P1, &right_stick) - 0.8).abs() < 0.01);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn unbinding_source_installed_by_rejected_rebind_preserves_keyboard_class_removal() {
    let baseline = InputSettings::default_two_player();
    let mut fresh = InputSettings::default_two_player();
    if let Some(p1) = fresh.player_mut(PlayerId::P1) {
        p1.unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::KeyW));
        p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyK));
        p1.bind(GameAction::Menu, PlayerSource::Keyboard(KeyCode::KeyQ));
    }

    let mut local = InputSettings::default_two_player();
    local
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("rebind MoveUp W -> Q locally");
    local
        .player_mut(PlayerId::P1)
        .expect("P1")
        .unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::KeyQ));

    let out = crate::input_settings_io::reconcile::reconcile_recovered_input_checked(
        fresh, &local, &baseline,
    );
    assert!(out.rejected_pad_transfers.is_empty());
    let p1 = out.settings.player(PlayerId::P1).expect("P1");
    assert!(
        !p1.bindings(GameAction::MoveUp)
            .iter()
            .any(|source| matches!(source, PlayerSource::Keyboard(_))),
        "explicitly removed keyboard binding must displace recovered K even when intermediate Q rebind conflicts with Menu"
    );
    assert!(p1.bindings(GameAction::Menu).contains(&PlayerSource::Keyboard(KeyCode::KeyQ)));
}

#[test]
fn deferred_retry_preserves_later_shared_binding_and_protected_alternate_keeps_preexisting_share() {
    // Directly bind Action3 = Q, then replace Action1 Space -> Q (intentionally sharing Q
    // between Action3 and Action1). Recovering a file where Action4 owns Q initially defers
    // Action3 = Q; Action1 = Q swaps Space onto Action4, and retry must preserve Q on BOTH.
    let baseline = InputSettings::default_two_player();
    let mut fresh = InputSettings::default_two_player();
    fresh
        .player_mut(PlayerId::P1)
        .expect("P1")
        .bind(GameAction::Action4, PlayerSource::Keyboard(KeyCode::KeyQ));

    let mut local = InputSettings::default_two_player();
    if let Some(p1) = local.player_mut(PlayerId::P1) {
        p1.bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ));
        p1.unbind(GameAction::Action1, &PlayerSource::Keyboard(KeyCode::Space));
        p1.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ));
    }

    let out = crate::input_settings_io::reconcile::reconcile_recovered_input_checked(
        fresh, &local, &baseline,
    );
    assert!(out.rejected_pad_transfers.is_empty());
    let p1 = out.settings.player(PlayerId::P1).expect("P1");
    assert!(p1.bindings(GameAction::Action1).contains(&PlayerSource::Keyboard(KeyCode::KeyQ)));
    assert!(
        p1.bindings(GameAction::Action3).contains(&PlayerSource::Keyboard(KeyCode::KeyQ)),
        "deferred Action3 = Q must survive retry when later Action1 = Q intentionally shared Q"
    );
    assert!(p1.bindings(GameAction::Action4).contains(&PlayerSource::Keyboard(KeyCode::Space)));

    // Former file has MoveUp = [W, Q] and shared Action3 = Q. User confirms W via
    // rebind_with_swap; primary appears with MoveUp = [K, Q] and Action3 = Q. Restoring
    // protected alternate Q must preserve pre-existing sharing with Action3 and land MoveUp = [W, Q].
    let dir = std::env::temp_dir().join(format!(
        "insiculous_protected_preexisting_share_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let former_path = dir.join("former_shared_alt.json");
    let primary_path = dir.join("primary_shared_alt.json");

    let mut former_p1 = input::default_player_template(0);
    former_p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ));
    former_p1.bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ));
    save(&former_path, &InputSettings::from_players(vec![former_p1, input::default_player_template(1)]))
        .expect("save former");

    let (mut local_confirm, _) = load_with_former_and_status(&primary_path, &former_path);
    let base_confirm = local_confirm.clone();
    local_confirm
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyW))
        .expect("confirm W while Q is shared with Action3");

    let mut primary_p1 = input::default_player_template(0);
    primary_p1.unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::KeyW));
    primary_p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyK));
    primary_p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ));
    primary_p1.bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ));
    save(&primary_path, &InputSettings::from_players(vec![primary_p1, input::default_player_template(1)]))
        .expect("save primary");

    let (recovered, _) = recover_and_save_input(
        &primary_path, Some(&former_path), &local_confirm, &base_confirm, true, false, None,
    )
    .expect("recover confirmation with pre-existing shared alternate");
    let rec_p1 = recovered.player(PlayerId::P1).expect("P1");
    assert!(rec_p1.bindings(GameAction::MoveUp).contains(&PlayerSource::Keyboard(KeyCode::KeyW)));
    assert!(rec_p1.bindings(GameAction::MoveUp).contains(&PlayerSource::Keyboard(KeyCode::KeyQ)));
    assert!(!rec_p1.bindings(GameAction::MoveUp).contains(&PlayerSource::Keyboard(KeyCode::KeyK)));
    assert!(rec_p1.bindings(GameAction::Action3).contains(&PlayerSource::Keyboard(KeyCode::KeyQ)));

    let reloaded = load_or_create(&primary_path);
    let rel_p1 = reloaded.player(PlayerId::P1).expect("P1");
    assert!(rel_p1.bindings(GameAction::MoveUp).contains(&PlayerSource::Keyboard(KeyCode::KeyW)));
    assert!(rel_p1.bindings(GameAction::MoveUp).contains(&PlayerSource::Keyboard(KeyCode::KeyQ)));
    assert!(rel_p1.bindings(GameAction::Action3).contains(&PlayerSource::Keyboard(KeyCode::KeyQ)));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn direct_bind_sharing_with_legacy_implicit_stick_persists_across_v1_migration() {

    let dir = std::env::temp_dir().join(format!(
        "insiculous_share_legacy_implicit_stick_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let former_path = dir.join("former_v1_share_stick.json");
    let primary_path = dir.join("primary_v2_share_stick.json");

    let former_v1 = r#"{
        "version": 1,
        "players": [
            {
                "pad": 0,
                "bindings": [
                    { "action": "Action1", "sources": [{ "Keyboard": "Space" }] }
                ]
            },
            {
                "pad": 0,
                "bindings": [
                    { "action": "Action1", "sources": [{ "Keyboard": "Enter" }] }
                ]
            }
        ]
    }"#;
    std::fs::write(&former_path, former_v1).expect("write former v1");

    let (mut local, _) = load_with_former_and_status(&primary_path, &former_path);
    let baseline = local.clone();
    local
        .player_mut(PlayerId::P1)
        .expect("P1")
        .bind(
            GameAction::Action1,
            PlayerSource::PadAxis(GamepadAxis::LeftStickX, AxisDirection::Positive),
        );

    let (recovered, _) = recover_and_save_input(
        &primary_path, Some(&former_path), &local, &baseline, true, false, None,
    )
    .expect("recover direct bind shared with legacy implicit stick");

    let mut stick_right = InputHandler::new();
    stick_right.queue_event(InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickX, 0.8));
    stick_right.process_queued_events();

    assert!(recovered.is_active(PlayerId::P1, GameAction::Action1, &stick_right));
    assert!((recovered.move_x(PlayerId::P1, &stick_right) - 0.8).abs() < 0.01);
    assert!((recovered.move_x(PlayerId::P2, &stick_right) - 0.8).abs() < 0.01);

    let reloaded = load_or_create(&primary_path);
    assert!(reloaded.is_active(PlayerId::P1, GameAction::Action1, &stick_right));
    assert!((reloaded.move_x(PlayerId::P1, &stick_right) - 0.8).abs() < 0.01);
    assert!((reloaded.move_x(PlayerId::P2, &stick_right) - 0.8).abs() < 0.01);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn reset_all_preserves_loaded_reserved_binding_provenance_and_legacy_enable_checks_conflicts() {

    // Former file has MoveUp = I and Cancel = Escape. Clone P1, call reset_all_to_defaults(),
    // then restore P1 via *player_mut(P1) = original. Migration must restore MoveUp = I & Cancel = Escape.
    let dir = std::env::temp_dir().join(format!(
        "insiculous_reset_all_reserved_restore_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let former_path = dir.join("former_reset_all_esc.json");
    let primary_path = dir.join("primary_reset_all_esc.json");
    let former_json = r#"{
        "version": 2,
        "players": [
            {
                "pad": 0,
                "bindings": [
                    { "action": "MoveUp", "sources": [{ "Keyboard": "KeyI" }] },
                    { "action": "Cancel", "sources": [{ "Keyboard": "Escape" }] }
                ]
            }
        ]
    }"#;
    std::fs::write(&former_path, former_json).expect("write former reset_all");
    let (mut local, _) = load_with_former_and_status(&primary_path, &former_path);
    let baseline = local.clone();
    let original_p1 = local.player(PlayerId::P1).expect("P1").clone();
    local.reset_all_to_defaults();
    *local.player_mut(PlayerId::P1).expect("P1") = original_p1;

    let (recovered, _) = recover_and_save_input(
        &primary_path, Some(&former_path), &local, &baseline, true, false, None,
    )
    .expect("recover reset_all then clone restore");
    assert_eq!(
        recovered.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveUp),
        &[PlayerSource::Keyboard(KeyCode::KeyI)]
    );
    assert_eq!(
        recovered.player(PlayerId::P1).expect("P1").bindings(GameAction::Cancel),
        &[PlayerSource::Keyboard(KeyCode::Escape)]
    );
    let reloaded = load_or_create(&primary_path);
    assert_eq!(
        reloaded.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveUp),
        &[PlayerSource::Keyboard(KeyCode::KeyI)]
    );
    assert_eq!(
        reloaded.player(PlayerId::P1).expect("P1").bindings(GameAction::Cancel),
        &[PlayerSource::Keyboard(KeyCode::Escape)]
    );
    let _ = std::fs::remove_dir_all(&dir);

    // Enabling set_legacy_axis(MoveRight, true) locally against recovered settings where
    // MoveRight = RightStickX+ and Action1 = LeftStickX+ must reject the collision cleanly
    // rather than letting LeftStickX+ trigger both MoveRight and Action1.
    let base_defaults = InputSettings::default_two_player();
    let mut fresh_conflict = InputSettings::default_two_player();
    if let Some(p1) = fresh_conflict.player_mut(PlayerId::P1) {
        p1.unbind(
            GameAction::MoveRight,
            &PlayerSource::PadAxis(GamepadAxis::LeftStickX, AxisDirection::Positive),
        );
        p1.bind(
            GameAction::MoveRight,
            PlayerSource::PadAxis(GamepadAxis::RightStickX, AxisDirection::Positive),
        );
        p1.bind(
            GameAction::Action1,
            PlayerSource::PadAxis(GamepadAxis::LeftStickX, AxisDirection::Positive),
        );
    }
    let mut local_legacy_on = InputSettings::default_two_player();
    local_legacy_on
        .player_mut(PlayerId::P1)
        .expect("P1")
        .set_legacy_axis(GameAction::MoveRight, true);

    let out = crate::input_settings_io::reconcile::reconcile_recovered_input_checked(
        fresh_conflict, &local_legacy_on, &base_defaults,
    );
    assert!(
        !out.rejected_pad_transfers.is_empty(),
        "conflicting legacy-axis enable must be rejected against Action1 = LeftStickX+"
    );
    let mut left_stick = InputHandler::new();
    left_stick.queue_event(InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickX, 0.8));
    left_stick.process_queued_events();
    assert!(out.settings.is_active(PlayerId::P1, GameAction::Action1, &left_stick));
    assert_eq!(
        out.settings.move_x(PlayerId::P1, &left_stick),
        0.0,
        "LeftStickX+ must not also trigger MoveRight when Action1 owns it"
    );
}

#[test]
fn whole_settings_keyboard_replacement_keeps_v2_axis_and_deferred_rebind_honors_later_share() {

    // Former v1 MoveRight = [KeyD] + legacy stick; whole-settings replacement changes
    // D -> L while preserving legacy mask; primary v2 arrives with [KeyD, LeftStickX+].
    let dir = std::env::temp_dir().join(format!(
        "insiculous_whole_replace_v2_axis_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let former_path = dir.join("former_v1.json");
    let primary_path = dir.join("primary_v2.json");
    std::fs::write(&former_path, r#"{"version":1,"players":[{"pad":0,"bindings":[{"action":"MoveRight","sources":[{"Keyboard":"KeyD"}]}]}]}"#).expect("write former");
    let (loaded, _) = load_with_former_and_status(&primary_path, &former_path);
    let mut rep_p1 = loaded.player(PlayerId::P1).expect("P1").clone();
    rep_p1.unbind(GameAction::MoveRight, &PlayerSource::Keyboard(KeyCode::KeyD));
    rep_p1.bind(GameAction::MoveRight, PlayerSource::Keyboard(KeyCode::KeyL));
    let mut local_rep = InputSettings::from_players(vec![rep_p1]);
    local_rep.mark_dirty();

    std::fs::write(&primary_path, r#"{"version":2,"players":[{"pad":0,"bindings":[{"action":"MoveRight","sources":[{"Keyboard":"KeyD"},{"PadAxis":["LeftStickX","Positive"]}]}]}]}"#).expect("write primary v2");
    let (rec, _) = recover_and_save_input(&primary_path, Some(&former_path), &local_rep, &loaded, true, false, None).expect("recover whole replace");
    let mut stick = InputHandler::new();
    stick.queue_event(InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickX, 0.8));
    stick.process_queued_events();
    assert!((rec.move_x(PlayerId::P1, &stick) - 0.8).abs() < 0.01);
    let reloaded = load_or_create(&primary_path);
    assert!((reloaded.move_x(PlayerId::P1, &stick) - 0.8).abs() < 0.01);
    assert!(reloaded.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveRight).contains(&PlayerSource::Keyboard(KeyCode::KeyL)));
    let _ = std::fs::remove_dir_all(&dir);

    // Deferred Rebind(Action4, Q) followed by direct Action1 Space -> Q (sharing Q with Action4)
    // against recovered disk where Action3 = Q must preserve Q on both Action1 and Action4.
    let baseline = InputSettings::default_two_player();
    let mut fresh = InputSettings::default_two_player();
    fresh.player_mut(PlayerId::P1).expect("P1").bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ));
    let mut local_rebind = InputSettings::default_two_player();
    local_rebind.rebind_with_swap(PlayerId::P1, GameAction::Action4, PlayerSource::Keyboard(KeyCode::KeyQ)).expect("Action4 = Q");
    if let Some(p1) = local_rebind.player_mut(PlayerId::P1) {
        p1.unbind(GameAction::Action1, &PlayerSource::Keyboard(KeyCode::Space));
        p1.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ));
    }
    let out = crate::input_settings_io::reconcile::reconcile_recovered_input_checked(fresh, &local_rebind, &baseline);
    assert!(out.rejected_pad_transfers.is_empty());
    let p1 = out.settings.player(PlayerId::P1).expect("P1");
    assert!(p1.bindings(GameAction::Action1).contains(&PlayerSource::Keyboard(KeyCode::KeyQ)));
    assert!(p1.bindings(GameAction::Action4).contains(&PlayerSource::Keyboard(KeyCode::KeyQ)));
    assert!(p1.bindings(GameAction::Action3).contains(&PlayerSource::Keyboard(KeyCode::Space)));
}
