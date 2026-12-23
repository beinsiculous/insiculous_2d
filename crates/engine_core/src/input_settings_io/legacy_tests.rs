use input::{
    AxisDirection, GameAction, GamepadAxis, InputEvent, InputHandler, InputSettings, PlayerId,
    PlayerSource,
};
use winit::keyboard::KeyCode;

use super::{load_or_create, load_with_former_and_status, recover_and_save_input, save};

#[test]
fn legacy_v1_analog_fallback_respects_digital_queries_per_direction_edits_and_clone_restores() {
    let dir = std::env::temp_dir().join(format!(
        "insiculous_legacy_axes_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let path = dir.join("input_settings.json");

    // Legacy v1 JSON: P1 has pad 0, keyboard WASD + DPadUp on MoveUp, no PadAxis entries.
    // Analog `move_x`/`move_y` preserve v1 implicit left-stick movement while digital
    // `is_active`/`just_activated` respect the player's unbound stick action.
    let legacy_json = r#"{
        "version": 1,
        "players": [
            {
                "pad": 0,
                "bindings": [
                    { "action": "MoveUp", "sources": [{ "Keyboard": "KeyW" }, { "PadButton": "DPadUp" }] },
                    { "action": "MoveDown", "sources": [{ "Keyboard": "KeyS" }] },
                    { "action": "MoveLeft", "sources": [{ "Keyboard": "KeyA" }] },
                    { "action": "MoveRight", "sources": [{ "Keyboard": "KeyD" }] },
                    { "action": "Action1", "sources": [{ "PadButton": "A" }] }
                ]
            }
        ]
    }"#;
    std::fs::write(&path, legacy_json).expect("write legacy json");

    let migrated = load_or_create(&path);
    let mut input = InputHandler::new();
    input.queue_event(InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickX, 0.6));
    input.queue_event(InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickY, 0.8));
    input.process_queued_events();
    assert!((migrated.move_x(PlayerId::P1, &input) - 0.6).abs() < 0.01);
    assert!((migrated.move_y(PlayerId::P1, &input) - 0.8).abs() < 0.01);
    assert!(!migrated.is_active(PlayerId::P1, GameAction::MoveUp, &input));
    assert!(!migrated.just_activated(PlayerId::P1, GameAction::MoveUp, &input));

    // Saving preserves both analog fallback and absence of digital stick bindings.
    save(&path, &migrated).expect("save migrated v1 as v2");
    let reloaded_migrated = load_or_create(&path);
    assert!((reloaded_migrated.move_y(PlayerId::P1, &input) - 0.8).abs() < 0.01);
    assert!(!reloaded_migrated.is_active(PlayerId::P1, GameAction::MoveUp, &input));

    // Rebinding ONLY MoveRight to RightStickX/Positive leaves Left, Down, and Up
    // legacy left-stick directions working cleanly.
    let mut single_dir = load_or_create(&path);
    single_dir
        .rebind_with_swap(
            PlayerId::P1,
            GameAction::MoveRight,
            PlayerSource::PadAxis(GamepadAxis::RightStickX, AxisDirection::Positive),
        )
        .expect("rebind MoveRight to RightStickX+");
    let mut left_up_input = InputHandler::new();
    left_up_input.queue_event(InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickX, -0.7));
    left_up_input.queue_event(InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickY, 0.8));
    left_up_input.process_queued_events();
    assert!((single_dir.move_x(PlayerId::P1, &left_up_input) + 0.7).abs() < 0.01, "MoveLeft preserved");
    assert!((single_dir.move_y(PlayerId::P1, &left_up_input) - 0.8).abs() < 0.01, "MoveUp preserved");
    let mut right_input = InputHandler::new();
    right_input.queue_event(InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, 0.5));
    right_input.process_queued_events();
    assert!((single_dir.move_x(PlayerId::P1, &right_input) - 0.5).abs() < 0.01, "MoveRight uses RightStickX+");

    // Valid v1 file binding MoveLeft to LeftStickX/Positive keeps v1's raw stick evaluation (+0.8,
    // NOT canceled to 0.0 by evaluating MoveLeft's bound axis against the legacy positive half).
    let inverted_v1_json = r#"{
        "version": 1,
        "players": [
            {
                "pad": 0,
                "bindings": [
                    { "action": "MoveLeft", "sources": [{ "PadAxis": ["LeftStickX", "Positive"] }] }
                ]
            }
        ]
    }"#;
    let inverted_path = dir.join("legacy_inverted.json");
    std::fs::write(&inverted_path, inverted_v1_json).expect("write inverted v1");
    let inverted = load_or_create(&inverted_path);
    let mut right_push = InputHandler::new();
    right_push.queue_event(InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickX, 0.8));
    right_push.process_queued_events();
    assert!(
        (inverted.move_x(PlayerId::P1, &right_push) - 0.8).abs() < 0.01,
        "v1 MoveLeft bound to LeftStickX/Positive does not cancel raw left stick +0.8"
    );

    // Clone restoration (`*player_mut(P1) = original`) during v1 former-file migration
    // preserves `legacy_implicit_axes` across ReplacePlayer replay and v2 save.
    let former_path = dir.join("former_v1.json");
    let primary_path = dir.join("primary_v2.json");
    std::fs::write(&former_path, legacy_json).expect("write former v1");
    let (mut migrated_local, _) = load_with_former_and_status(&primary_path, &former_path);
    let baseline = migrated_local.clone();
    let original_p1 = migrated_local.player(PlayerId::P1).expect("P1").clone();
    migrated_local
        .player_mut(PlayerId::P1)
        .expect("P1")
        .bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ));
    *migrated_local.player_mut(PlayerId::P1).expect("P1") = original_p1;
    let (saved_settings, _) = recover_and_save_input(
        &primary_path,
        Some(&former_path),
        &migrated_local,
        &baseline,
        true,
        true,
        None,
    )
    .expect("recover and save migrated clone restore");
    assert!(
        (saved_settings.move_x(PlayerId::P1, &input) - 0.6).abs() < 0.01,
        "clone restore keeps legacy analog movement"
    );
    let reloaded_primary = load_or_create(&primary_path);
    assert!(
        (reloaded_primary.move_x(PlayerId::P1, &input) - 0.6).abs() < 0.01,
        "reloaded v2 after clone restore keeps legacy analog movement"
    );

    // Deliberately unbinding LeftStickX from a default player persists as schema v2.
    let explicit_path = dir.join("explicit_removal.json");
    let mut explicit = InputSettings::default_two_player();
    explicit.player_mut(PlayerId::P1).expect("P1").unbind(
        GameAction::MoveRight,
        &PlayerSource::PadAxis(GamepadAxis::LeftStickX, AxisDirection::Positive),
    );
    save(&explicit_path, &explicit).expect("save v2 explicit settings");
    let raw_saved = std::fs::read_to_string(&explicit_path).expect("read saved json");
    assert!(raw_saved.contains("\"version\": 2"), "explicit axis settings persist as schema v2");
    assert_eq!(load_or_create(&explicit_path).move_x(PlayerId::P1, &input), 0.0);

    // Legacy v1 file with `pad: null` preserves fallback once a pad is assigned and saved.
    let legacy_nopad_json = r#"{
        "version": 1,
        "players": [
            {
                "pad": null,
                "bindings": [
                    { "action": "MoveRight", "sources": [{ "Keyboard": "KeyD" }] }
                ]
            }
        ]
    }"#;
    let nopad_path = dir.join("legacy_nopad.json");
    std::fs::write(&nopad_path, legacy_nopad_json).expect("write legacy nopad json");
    let mut migrated_nopad = load_or_create(&nopad_path);
    assert_eq!(migrated_nopad.move_x(PlayerId::P1, &input), 0.0);
    migrated_nopad.assign_pad(PlayerId::P1, Some(0));
    assert!((migrated_nopad.move_x(PlayerId::P1, &input) - 0.6).abs() < 0.01);
    save(&nopad_path, &migrated_nopad).expect("save migrated nopad");
    assert!((load_or_create(&nopad_path).move_x(PlayerId::P1, &input) - 0.6).abs() < 0.01);

    // Recapturing an already-bound legacy axis (`MoveRight = RightStickX/Positive`)
    // clears `LEGACY_AXIS_RIGHT`, marks dirty, and switches MoveRight to the right stick.
    let prebound_rs_json = r#"{
        "version": 1,
        "players": [
            {
                "pad": 0,
                "bindings": [
                    { "action": "MoveRight", "sources": [
                        { "Keyboard": "KeyD" },
                        { "PadAxis": ["RightStickX", "Positive"] }
                    ]}
                ]
            }
        ]
    }"#;
    let prebound_path = dir.join("legacy_prebound_rs.json");
    std::fs::write(&prebound_path, prebound_rs_json).expect("write legacy prebound rs");
    let mut prebound = load_or_create(&prebound_path);
    let mut rs_only = InputHandler::new();
    rs_only.queue_event(InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, 0.8));
    rs_only.process_queued_events();
    assert_eq!(prebound.move_x(PlayerId::P1, &rs_only), 0.0, "v1 legacy reads left stick before recapture");
    prebound
        .rebind_with_swap(
            PlayerId::P1,
            GameAction::MoveRight,
            PlayerSource::PadAxis(GamepadAxis::RightStickX, AxisDirection::Positive),
        )
        .expect("recapture existing RightStickX+");
    assert!(prebound.is_dirty(), "recapturing legacy axis marks dirty for persistence");
    assert!((prebound.move_x(PlayerId::P1, &rs_only) - 0.8).abs() < 0.01, "MoveRight now reads right stick");
    save(&prebound_path, &prebound).expect("save recaptured v2");
    assert!((load_or_create(&prebound_path).move_x(PlayerId::P1, &rs_only) - 0.8).abs() < 0.01);

    // Recovery against a v1 file without explicit movement axes replays an explicit local
    // MoveRight axis removal by clearing `LEGACY_AXIS_RIGHT` and persisting into v2.
    let v1_no_axes_path = dir.join("v1_recovery.json");
    std::fs::write(&v1_no_axes_path, legacy_json).expect("write v1 recovery");
    let baseline_defaults = InputSettings::default_two_player();
    let mut local_removed_right = InputSettings::default_two_player();
    local_removed_right.player_mut(PlayerId::P1).expect("P1").unbind(
        GameAction::MoveRight,
        &PlayerSource::PadAxis(GamepadAxis::LeftStickX, AxisDirection::Positive),
    );
    let (recovered_v2, _) = recover_and_save_input(
        &v1_no_axes_path,
        None,
        &local_removed_right,
        &baseline_defaults,
        true,
        false,
        None,
    )
    .expect("recover against v1");
    assert_eq!(recovered_v2.move_x(PlayerId::P1, &input), 0.0, "removed MoveRight stays 0.0 after v1 recovery");
    assert!((recovered_v2.move_y(PlayerId::P1, &input) - 0.8).abs() < 0.01, "untouched MoveUp stays 0.8");
    let reloaded_v2 = load_or_create(&v1_no_axes_path);
    assert_eq!(reloaded_v2.move_x(PlayerId::P1, &input), 0.0, "removed MoveRight persists across v2 reload");
    assert!((reloaded_v2.move_y(PlayerId::P1, &input) - 0.8).abs() < 0.01, "untouched MoveUp persists");

    // Rebinding MoveUp to LeftStickX/Positive on a legacy v1 file clears MoveRight's
    // conflicting implicit fallback so pushing stick right moves ONLY vertically (no diagonal).
    let diag_path = dir.join("legacy_diag.json");
    std::fs::write(&diag_path, legacy_json).expect("write legacy diag");
    let mut diag = load_or_create(&diag_path);
    diag.rebind_with_swap(
        PlayerId::P1,
        GameAction::MoveUp,
        PlayerSource::PadAxis(GamepadAxis::LeftStickX, AxisDirection::Positive),
    )
    .expect("rebind MoveUp to LeftStickX+");
    let mut stick_right = InputHandler::new();
    stick_right.queue_event(InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickX, 0.8));
    stick_right.process_queued_events();
    assert_eq!(diag.move_x(PlayerId::P1, &stick_right), 0.0, "MoveRight implicit fallback cleared");
    assert!((diag.move_y(PlayerId::P1, &stick_right) - 0.8).abs() < 0.01, "MoveUp reads LeftStickX+");
    save(&diag_path, &diag).expect("save diag v2");
    let reloaded_diag = load_or_create(&diag_path);
    assert_eq!(reloaded_diag.move_x(PlayerId::P1, &stick_right), 0.0);
    assert!((reloaded_diag.move_y(PlayerId::P1, &stick_right) - 0.8).abs() < 0.01);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn remove_restore_remove_and_prepended_baseline_replacement_preserve_local_intent() {
    use crate::input_settings_io::reconcile::reconcile_recovered_input_checked;

    let baseline = InputSettings::default_two_player();
    let mut p1_wq = input::default_player_template(0);
    p1_wq.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ));
    let base_wq = InputSettings::from_players(vec![p1_wq, input::default_player_template(1)]);

    // Remove -> restore -> remove (`unbind(W) -> bind(W) -> unbind(W)` on `[W, Q]`)
    // must keep `W` removed after recovery instead of resurrecting it.
    let mut local_rrr = base_wq.clone();
    if let Some(p1) = local_rrr.player_mut(PlayerId::P1) {
        p1.unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::KeyW));
        p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyW));
        p1.unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::KeyW));
    }
    let out_rrr = reconcile_recovered_input_checked(base_wq.clone(), &local_rrr, &base_wq);
    assert!(out_rrr.rejected_pad_transfers.is_empty());
    let p1_up_rrr = out_rrr.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveUp);
    assert!(p1_up_rrr.contains(&PlayerSource::Keyboard(KeyCode::KeyQ)), "Q retained");
    assert!(!p1_up_rrr.contains(&PlayerSource::Keyboard(KeyCode::KeyW)), "removed W not resurrected");

    // Whole-settings replacement prepending a new key (`[W] -> [Q, W]`) followed by
    // `rebind_with_swap(MoveUp, S)` must preserve Q's leading priority so Q swaps onto MoveDown.
    let mut p1_prepend_q = input::default_player_template(0);
    p1_prepend_q.unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::KeyW));
    p1_prepend_q.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ));
    p1_prepend_q.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyW));
    let mut local_prepend = InputSettings::from_players(vec![p1_prepend_q, input::default_player_template(1)]);
    local_prepend.mark_dirty();
    local_prepend
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyS))
        .expect("MoveUp = S swaps prepended Q onto MoveDown");
    let out_prepend =
        reconcile_recovered_input_checked(InputSettings::default_two_player(), &local_prepend, &baseline);
    assert!(out_prepend.rejected_pad_transfers.is_empty());
    let p1_down_prepend = out_prepend
        .settings
        .player(PlayerId::P1)
        .expect("P1")
        .bindings(GameAction::MoveDown);
    assert!(p1_down_prepend.contains(&PlayerSource::Keyboard(KeyCode::KeyQ)), "prepended Q swaps onto MoveDown");
    assert!(!p1_down_prepend.contains(&PlayerSource::Keyboard(KeyCode::KeyW)), "W not swapped onto MoveDown");

    // `bind(Action3, Q)` then `rebind_with_swap(Action1, Q)` against recovered disk where
    // `Action1 = Q` and `Action3 = X` must NOT treat Action1's final Q as intentional
    // sharing with Action3 and leave Q duplicated on both actions.
    let mut fresh_a1_q = InputSettings::default_two_player();
    fresh_a1_q
        .rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("disk P1 Action1 = Q");
    let mut local_dup_guard = InputSettings::default_two_player();
    local_dup_guard
        .player_mut(PlayerId::P1)
        .expect("P1")
        .bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ));
    local_dup_guard
        .rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("Action1 = Q swaps Space onto Action3 locally");
    let out_dup_guard = reconcile_recovered_input_checked(fresh_a1_q, &local_dup_guard, &baseline);
    let p1_dup = out_dup_guard.settings.player(PlayerId::P1).expect("P1");
    assert!(p1_dup.bindings(GameAction::Action1).contains(&PlayerSource::Keyboard(KeyCode::KeyQ)));
    assert!(
        !p1_dup.bindings(GameAction::Action3).contains(&PlayerSource::Keyboard(KeyCode::KeyQ)),
        "Q must NOT be duplicated on Action3 when local Action3 does not share Q"
    );

    // Pad-transfer validation rejects stealing pad 0 from a legacy v1 player whose only
    // movement controls come from preserved `legacy_implicit_axes`.
    let dir = std::env::temp_dir().join(format!(
        "insiculous_legacy_pad_strand_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let pad_strand_path = dir.join("legacy_pad_strand.json");
    let legacy_p2_move_json = r#"{
        "version": 1,
        "players": [
            {
                "pad": null,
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
    std::fs::write(&pad_strand_path, legacy_p2_move_json).expect("write legacy p2");
    let mut legacy_strand = load_or_create(&pad_strand_path);
    assert!(
        matches!(
            legacy_strand.assign_pad_swap(PlayerId::P1, Some(0)),
            Err(input::RebindError::WouldStrand { player: PlayerId::P2, .. })
        ),
        "default pad-swap check refuses to strand P2's legacy implicit movement"
    );
    assert!(
        matches!(
            legacy_strand.assign_pad_swap_for_actions(
                PlayerId::P1,
                Some(0),
                &[GameAction::MoveLeft, GameAction::MoveRight, GameAction::Action1]
            ),
            Err(input::RebindError::WouldStrand { player: PlayerId::P2, action: GameAction::MoveLeft })
        ),
        "policy-scoped pad-swap check refuses to strand required legacy movement"
    );
    assert_eq!(legacy_strand.pad_of(PlayerId::P2), Some(0));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn legacy_rebind_strand_validation_and_former_file_mask_disable_recovery() {
    let dir = std::env::temp_dir().join(format!(
        "insiculous_legacy_rebind_mask_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");

    // A legacy v1 player with pad 0 and no explicit movement bindings relies on the
    // preserved implicit left stick. Rebinding Action1 (no PadAxis) to LeftStickX+
    // must reject with WouldStrand { P1, MoveRight } instead of clearing MoveRight.
    let no_move_path = dir.join("legacy_no_move.json");
    let legacy_no_move_json = r#"{
        "version": 1,
        "players": [
            {
                "pad": 0,
                "bindings": [
                    { "action": "Action1", "sources": [{ "PadButton": "A" }] }
                ]
            }
        ]
    }"#;
    std::fs::write(&no_move_path, legacy_no_move_json).expect("write legacy no move");
    let mut legacy_only_stick = load_or_create(&no_move_path);
    assert!(
        matches!(
            legacy_only_stick.rebind_with_swap(
                PlayerId::P1,
                GameAction::Action1,
                PlayerSource::PadAxis(GamepadAxis::LeftStickX, AxisDirection::Positive),
            ),
            Err(input::RebindError::WouldStrand {
                player: PlayerId::P1,
                action: GameAction::MoveRight,
            })
        ),
        "rebinding Action1 onto MoveRight's only implicit stick control must reject with WouldStrand"
    );
    let mut stick_right = InputHandler::new();
    stick_right.queue_event(InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickX, 0.8));
    stick_right.process_queued_events();
    assert!(
        (legacy_only_stick.move_x(PlayerId::P1, &stick_right) - 0.8).abs() < 0.01,
        "rejected rebind leaves MoveRight's implicit stick control intact"
    );

    // When Action1 already holds a PadAxis (RightStickX+), rebinding Action1 to LeftStickX+
    // swaps RightStickX+ onto MoveRight so both actions remain usable.
    legacy_only_stick
        .player_mut(PlayerId::P1)
        .expect("P1")
        .bind(
            GameAction::Action1,
            PlayerSource::PadAxis(GamepadAxis::RightStickX, AxisDirection::Positive),
        );
    let swap_outcome = legacy_only_stick
        .rebind_with_swap(
            PlayerId::P1,
            GameAction::Action1,
            PlayerSource::PadAxis(GamepadAxis::LeftStickX, AxisDirection::Positive),
        )
        .expect("swap RightStickX+ onto MoveRight");
    assert_eq!(swap_outcome.swapped_with, Some((PlayerId::P1, GameAction::MoveRight)));
    let mut rs_right = InputHandler::new();
    rs_right.queue_event(InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, 0.7));
    rs_right.process_queued_events();
    assert!((legacy_only_stick.move_x(PlayerId::P1, &rs_right) - 0.7).abs() < 0.01);

    // Former-file migration where the only local change is disabling `legacy_implicit_axes`
    // (identical pads and binding arrays, mask changed from ALL to 0) must persist 0 into v2.
    let former_path = dir.join("former_v1.json");
    let primary_path = dir.join("primary_v2.json");
    std::fs::write(&former_path, legacy_no_move_json).expect("write former v1");
    let (loaded_former, status) = load_with_former_and_status(&primary_path, &former_path);
    assert!(status.is_writable());
    assert!(loaded_former.player(PlayerId::P1).expect("P1").has_legacy_axis(GameAction::MoveRight));

    let mut replacement_p1 = loaded_former.player(PlayerId::P1).expect("P1").clone();
    replacement_p1.set_legacy_implicit_axes(0);
    let mut local_disabled = InputSettings::from_players(vec![replacement_p1]);
    local_disabled.mark_dirty();

    let (recovered, _) = recover_and_save_input(
        &primary_path, Some(&former_path), &local_disabled, &loaded_former, true, false, None,
    )
    .expect("recover mask-only change from former v1");
    assert_eq!(recovered.player(PlayerId::P1).expect("P1").legacy_implicit_axes(), 0);
    assert_eq!(recovered.move_x(PlayerId::P1, &stick_right), 0.0);
    let reloaded_primary = load_or_create(&primary_path);
    assert_eq!(reloaded_primary.player(PlayerId::P1).expect("P1").legacy_implicit_axes(), 0);
    assert_eq!(reloaded_primary.move_x(PlayerId::P1, &stick_right), 0.0);

    // Reordering keyboard bindings on a v1 `[KeyD, RightStickX+]` MoveRight action
    // during former-file recovery must preserve `LEGACY_AXIS_RIGHT` (left stick stays active).
    let reorder_former = dir.join("former_reorder_v1.json");
    let reorder_primary = dir.join("primary_reorder_v2.json");
    let reorder_v1_json = r#"{
        "version": 1,
        "players": [
            {
                "pad": 0,
                "bindings": [
                    { "action": "MoveRight", "sources": [
                        { "Keyboard": "KeyD" },
                        { "PadAxis": ["RightStickX", "Positive"] }
                    ]}
                ]
            }
        ]
    }"#;
    std::fs::write(&reorder_former, reorder_v1_json).expect("write reorder former v1");
    let (mut local_reorder, _) = load_with_former_and_status(&reorder_primary, &reorder_former);
    let baseline_reorder = local_reorder.clone();
    if let Some(p1) = local_reorder.player_mut(PlayerId::P1) {
        p1.unbind(GameAction::MoveRight, &PlayerSource::Keyboard(KeyCode::KeyD));
        p1.bind(GameAction::MoveRight, PlayerSource::Keyboard(KeyCode::KeyD));
    }
    let (recovered_reorder, _) = recover_and_save_input(
        &reorder_primary, Some(&reorder_former), &local_reorder, &baseline_reorder, true, false, None,
    )
    .expect("recover keyboard reorder");
    assert!(
        recovered_reorder.player(PlayerId::P1).expect("P1").has_legacy_axis(GameAction::MoveRight),
        "reordering keyboard binding must not clear MoveRight legacy implicit stick"
    );
    assert!((recovered_reorder.move_x(PlayerId::P1, &stick_right) - 0.8).abs() < 0.01);
    assert_eq!(recovered_reorder.move_x(PlayerId::P1, &rs_right), 0.0);
    let reloaded_reorder = load_or_create(&reorder_primary);
    assert!(reloaded_reorder.player(PlayerId::P1).expect("P1").has_legacy_axis(GameAction::MoveRight));
    assert!((reloaded_reorder.move_x(PlayerId::P1, &stick_right) - 0.8).abs() < 0.01);

    // Public `clear_legacy_axis` on an attached slot marks dirty, records recovery intent,
    // and persists cleanly through former-file recovery and reload.
    let direct_former = dir.join("former_direct_clear_v1.json");
    let direct_primary = dir.join("primary_direct_clear_v2.json");
    std::fs::write(&direct_former, legacy_no_move_json).expect("write direct clear former");
    let (mut direct_local, _) = load_with_former_and_status(&direct_primary, &direct_former);
    let direct_baseline = direct_local.clone();
    direct_local
        .player_mut(PlayerId::P1)
        .expect("P1")
        .clear_legacy_axis(GameAction::MoveRight);
    assert!(direct_local.is_dirty(), "clear_legacy_axis must mark settings dirty");
    assert!(direct_local.has_pending_recovery_intent(), "clear_legacy_axis must record recovery intent");
    let (recovered_direct, _) = recover_and_save_input(
        &direct_primary, Some(&direct_former), &direct_local, &direct_baseline, true, false, None,
    )
    .expect("recover direct clear_legacy_axis");
    assert!(!recovered_direct.player(PlayerId::P1).expect("P1").has_legacy_axis(GameAction::MoveRight));
    assert!(recovered_direct.player(PlayerId::P1).expect("P1").has_legacy_axis(GameAction::MoveUp));
    let reloaded_direct = load_or_create(&direct_primary);
    assert!(!reloaded_direct.player(PlayerId::P1).expect("P1").has_legacy_axis(GameAction::MoveRight));
    assert!(reloaded_direct.player(PlayerId::P1).expect("P1").has_legacy_axis(GameAction::MoveUp));

    // Adding then removing a PadAxis (`RightStickX+`) on a v1 MoveRight clears `LEGACY_AXIS_RIGHT`
    // locally and must keep it disabled after former-file recovery and v2 reload.
    let ar_former = dir.join("former_add_remove_axis_v1.json");
    let ar_primary = dir.join("primary_add_remove_axis_v2.json");
    std::fs::write(&ar_former, r#"{"version":1,"players":[{"pad":0,"bindings":[{"action":"MoveRight","sources":[{"Keyboard":"KeyD"}]}]}]}"#).expect("write ar former");
    let (mut ar_local, _) = load_with_former_and_status(&ar_primary, &ar_former);
    let ar_base = ar_local.clone();
    let rs_x_pos = PlayerSource::PadAxis(GamepadAxis::RightStickX, AxisDirection::Positive);
    if let Some(p1) = ar_local.player_mut(PlayerId::P1) {
        p1.bind(GameAction::MoveRight, rs_x_pos);
        p1.unbind(GameAction::MoveRight, &rs_x_pos);
    }
    let (ar_rec, _) = recover_and_save_input(&ar_primary, Some(&ar_former), &ar_local, &ar_base, true, false, None).expect("recover add-remove axis");
    assert!(!ar_rec.player(PlayerId::P1).expect("P1").has_legacy_axis(GameAction::MoveRight));
    assert_eq!(ar_rec.move_x(PlayerId::P1, &stick_right), 0.0);
    let ar_reload = load_or_create(&ar_primary);
    assert!(!ar_reload.player(PlayerId::P1).expect("P1").has_legacy_axis(GameAction::MoveRight));
    assert_eq!(ar_reload.move_x(PlayerId::P1, &stick_right), 0.0);

    // Loading a settings file with thousands of sources on one action stays clean (no snapshots).
    let large_path = dir.join("large_bindings.json");
    let sources_json: Vec<String> = (0u16..2048).map(|i| format!(r#"{{"Mouse":{{"Other":{i}}}}}"#)).collect();
    std::fs::write(&large_path, format!(r#"{{"version":2,"players":[{{"pad":null,"bindings":[{{"action":"Action1","sources":[{}]}}]}}]}}"#, sources_json.join(","))).expect("write large");
    let loaded_large = load_or_create(&large_path);
    assert_eq!(loaded_large.player(PlayerId::P1).expect("P1").bindings(GameAction::Action1).len(), 2048);
    assert!(!loaded_large.is_dirty() && !loaded_large.has_pending_recovery_intent());

    // Keyboard-only replacement (`KeyD -> KeyL`) during v1 former-file migration preserves `LEGACY_AXIS_RIGHT`.
    let kb_former = dir.join("former_kb_replace_v1.json");
    let kb_primary = dir.join("primary_kb_replace_v2.json");
    std::fs::write(&kb_former, r#"{"version":1,"players":[{"pad":0,"bindings":[{"action":"MoveRight","sources":[{"Keyboard":"KeyD"}]}]}]}"#).expect("write kb former");
    let (mut kb_local, _) = load_with_former_and_status(&kb_primary, &kb_former);
    let kb_base = kb_local.clone();
    if let Some(p1) = kb_local.player_mut(PlayerId::P1) {
        p1.unbind(GameAction::MoveRight, &PlayerSource::Keyboard(KeyCode::KeyD));
        p1.bind(GameAction::MoveRight, PlayerSource::Keyboard(KeyCode::KeyL));
    }
    let (kb_rec, _) = recover_and_save_input(&kb_primary, Some(&kb_former), &kb_local, &kb_base, true, false, None).expect("recover kb");
    assert!(kb_rec.player(PlayerId::P1).expect("P1").has_legacy_axis(GameAction::MoveRight) && (kb_rec.move_x(PlayerId::P1, &stick_right) - 0.8).abs() < 0.01);
    let kb_reload = load_or_create(&kb_primary);
    assert!(kb_reload.player(PlayerId::P1).expect("P1").has_legacy_axis(GameAction::MoveRight) && kb_reload.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveRight).contains(&PlayerSource::Keyboard(KeyCode::KeyL)));

    // Public `reorder_bindings` marks dirty, records recovery intent, and replays before swap.
    let mut base_wq_p1 = input::default_player_template(0);
    base_wq_p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ));
    let base_wq = InputSettings::from_players(vec![base_wq_p1, input::default_player_template(1)]);
    let mut local_reord = base_wq.clone();
    local_reord.player_mut(PlayerId::P1).expect("P1").reorder_bindings(GameAction::MoveUp, &[PlayerSource::Keyboard(KeyCode::KeyQ), PlayerSource::Keyboard(KeyCode::KeyW)]);
    assert!(local_reord.is_dirty() && local_reord.has_pending_recovery_intent());
    local_reord.rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyS)).expect("swap Q");
    let reord_out = crate::input_settings_io::reconcile::reconcile_recovered_input_checked(base_wq.clone(), &local_reord, &base_wq);
    let down_after = reord_out.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveDown);
    assert!(down_after.contains(&PlayerSource::Keyboard(KeyCode::KeyQ)) && !down_after.contains(&PlayerSource::Keyboard(KeyCode::KeyW)));

    // Unbinding default LeftStickX+ then enabling `set_legacy_axis(MoveRight, true)` must
    // survive recovery and v2 reload (explicit override applied after binding removals).
    let restore_legacy_path = dir.join("restore_legacy_v2.json");
    let defaults = InputSettings::default_two_player();
    save(&restore_legacy_path, &defaults).expect("save defaults");
    let mut local_restore = defaults.clone();
    if let Some(p1) = local_restore.player_mut(PlayerId::P1) {
        p1.unbind(GameAction::MoveRight, &PlayerSource::PadAxis(GamepadAxis::LeftStickX, AxisDirection::Positive));
        p1.set_legacy_axis(GameAction::MoveRight, true);
    }
    let (rec_restore, _) = recover_and_save_input(&restore_legacy_path, None, &local_restore, &defaults, true, false, None).expect("recover restore legacy");
    assert!(rec_restore.player(PlayerId::P1).expect("P1").has_legacy_axis(GameAction::MoveRight));
    assert!((rec_restore.move_x(PlayerId::P1, &stick_right) - 0.8).abs() < 0.01);
    let reload_restore = load_or_create(&restore_legacy_path);
    assert!(reload_restore.player(PlayerId::P1).expect("P1").has_legacy_axis(GameAction::MoveRight));
    assert!((reload_restore.move_x(PlayerId::P1, &stick_right) - 0.8).abs() < 0.01);

    let _ = std::fs::remove_dir_all(&dir);
}
