use input::{GameAction, GamepadButton, InputSettings, PlayerId, PlayerSource};
use winit::keyboard::KeyCode;

use super::{load_or_create, load_with_former_and_status, recover_and_save_input, save};

#[test]
fn class_replacing_rebind_clears_stale_addition_provenance_for_subsequent_unbind() {
    let dir = std::env::temp_dir().join(format!(
        "insiculous_stale_session_added_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let primary_path = dir.join("primary_stale_added.json");

    let mut fresh = InputSettings::default_two_player();
    if let Some(p1) = fresh.player_mut(PlayerId::P1) {
        p1.unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::KeyW));
        p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyK));
        p1.bind(GameAction::Menu, PlayerSource::Keyboard(KeyCode::KeyQ));
    }
    save(&primary_path, &fresh).expect("save primary");

    let baseline = InputSettings::default_two_player();
    let mut local = InputSettings::default_two_player();
    local
        .player_mut(PlayerId::P1)
        .expect("P1")
        .bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ));
    local
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyE))
        .expect("MoveUp = E replaces W and Q");
    local
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("MoveUp = Q replaces E");
    local
        .player_mut(PlayerId::P1)
        .expect("P1")
        .unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::KeyQ));

    let (recovered, _) = recover_and_save_input(
        &primary_path, None, &local, &baseline, true, false, None,
    )
    .expect("recover bind(Q) -> rebind(E) -> rebind(Q) -> unbind(Q)");
    assert!(
        !recovered
            .player(PlayerId::P1)
            .expect("P1")
            .bindings(GameAction::MoveUp)
            .iter()
            .any(|source| matches!(source, PlayerSource::Keyboard(_))),
        "intermediate E must not survive final keyboard removal"
    );
    let reloaded = load_or_create(&primary_path);
    assert!(
        !reloaded
            .player(PlayerId::P1)
            .expect("P1")
            .bindings(GameAction::MoveUp)
            .iter()
            .any(|source| matches!(source, PlayerSource::Keyboard(_)))
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn clone_restore_uses_loaded_baseline_provenance_when_appearing_primary_omits_reserved_binding() {
    let dir = std::env::temp_dir().join(format!(
        "insiculous_baseline_reserved_provenance_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let former_path = dir.join("former_with_cancel_esc.json");
    let primary_path = dir.join("primary_without_cancel.json");

    let former_json = r#"{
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
    let primary_json = r#"{
        "version": 2,
        "players": [
            {
                "pad": null,
                "bindings": [
                    { "action": "MoveUp", "sources": [{ "Keyboard": "KeyW" }] }
                ]
            }
        ]
    }"#;
    std::fs::write(&former_path, former_json).expect("write former");

    let (mut local, _) = load_with_former_and_status(&primary_path, &former_path);
    let baseline = local.clone();
    let original_p1 = local.player(PlayerId::P1).expect("P1").clone();
    local
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyI))
        .expect("MoveUp = I");
    *local.player_mut(PlayerId::P1).expect("P1") = original_p1;

    // Another instance creates the primary file without Cancel = Escape before migration flushes.
    std::fs::write(&primary_path, primary_json).expect("write primary");

    let (recovered, _) = recover_and_save_input(
        &primary_path, Some(&former_path), &local, &baseline, true, false, None,
    )
    .expect("recover clone restore against primary omitting Cancel");
    assert_eq!(
        recovered.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveUp),
        &[PlayerSource::Keyboard(KeyCode::KeyW)],
        "canceled MoveUp = I must not persist"
    );
    assert_eq!(
        recovered.player(PlayerId::P1).expect("P1").bindings(GameAction::Cancel),
        &[PlayerSource::Keyboard(KeyCode::Escape)]
    );

    let reloaded = load_or_create(&primary_path);
    assert_eq!(
        reloaded.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveUp),
        &[PlayerSource::Keyboard(KeyCode::KeyW)]
    );
    assert_eq!(
        reloaded.player(PlayerId::P1).expect("P1").bindings(GameAction::Cancel),
        &[PlayerSource::Keyboard(KeyCode::Escape)]
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn deferred_rebind_retry_reapplies_later_removal_and_reorder_on_swap_recipient() {
    let dir = std::env::temp_dir().join(format!(
        "insiculous_swap_recipient_deferred_effects_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");

    // Variant 1: Later unbind of swapped-in Space on P2 Action3 must not be resurrected
    // when P1 Action1 = Q retries after P2 Action4 = R frees the second Q conflict.
    let former_rm = dir.join("former_rm.json");
    let primary_rm = dir.join("primary_rm.json");
    let mut base_p2 = input::default_player_template(1);
    base_p2.bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ));
    base_p2.bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyK));
    save(&former_rm, &InputSettings::from_players(vec![input::default_player_template(0), base_p2.clone()]))
        .expect("save former rm");

    let (mut local_rm, _) = load_with_former_and_status(&primary_rm, &former_rm);
    let baseline_rm = local_rm.clone();
    local_rm
        .rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("P1 Action1 = Q swaps Space onto P2 Action3");
    local_rm
        .player_mut(PlayerId::P2)
        .expect("P2")
        .unbind(GameAction::Action3, &PlayerSource::Keyboard(KeyCode::Space));
    local_rm
        .rebind_with_swap(PlayerId::P2, GameAction::Action4, PlayerSource::Keyboard(KeyCode::KeyR))
        .expect("P2 Action4 = R");

    let mut primary_p2 = base_p2.clone();
    primary_p2.bind(GameAction::Action4, PlayerSource::Keyboard(KeyCode::KeyQ));
    save(&primary_rm, &InputSettings::from_players(vec![input::default_player_template(0), primary_p2.clone()]))
        .expect("save primary rm");

    let (rec_rm, _) = recover_and_save_input(
        &primary_rm, Some(&former_rm), &local_rm, &baseline_rm, true, false, None,
    )
    .expect("recover deferred swap recipient removal");
    let rec_p2_a3: Vec<PlayerSource> = rec_rm
        .player(PlayerId::P2)
        .expect("P2")
        .bindings(GameAction::Action3)
        .iter()
        .copied()
        .filter(|s| matches!(s, PlayerSource::Keyboard(_)))
        .collect();
    assert_eq!(rec_p2_a3, vec![PlayerSource::Keyboard(KeyCode::KeyK)]);
    let rel_rm = load_or_create(&primary_rm);
    let rel_p2_a3: Vec<PlayerSource> = rel_rm
        .player(PlayerId::P2)
        .expect("P2")
        .bindings(GameAction::Action3)
        .iter()
        .copied()
        .filter(|s| matches!(s, PlayerSource::Keyboard(_)))
        .collect();
    assert_eq!(rel_p2_a3, vec![PlayerSource::Keyboard(KeyCode::KeyK)]);

    // Variant 2: Later reorder on swap recipient P2 Action3 ([Space, K]) must survive retry.
    let former_ord = dir.join("former_ord.json");
    let primary_ord = dir.join("primary_ord.json");
    save(&former_ord, &InputSettings::from_players(vec![input::default_player_template(0), base_p2]))
        .expect("save former ord");
    let (mut local_ord, _) = load_with_former_and_status(&primary_ord, &former_ord);
    let baseline_ord = local_ord.clone();
    local_ord
        .rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("P1 Action1 = Q swaps Space onto P2 Action3");
    local_ord.player_mut(PlayerId::P2).expect("P2").reorder_bindings(
        GameAction::Action3,
        &[PlayerSource::Keyboard(KeyCode::Space), PlayerSource::Keyboard(KeyCode::KeyK)],
    );
    local_ord
        .rebind_with_swap(PlayerId::P2, GameAction::Action4, PlayerSource::Keyboard(KeyCode::KeyR))
        .expect("P2 Action4 = R");
    save(&primary_ord, &InputSettings::from_players(vec![input::default_player_template(0), primary_p2]))
        .expect("save primary ord");

    let (rec_ord, _) = recover_and_save_input(
        &primary_ord, Some(&former_ord), &local_ord, &baseline_ord, true, false, None,
    )
    .expect("recover deferred swap recipient reorder");
    let rec_ord_keys: Vec<PlayerSource> = rec_ord
        .player(PlayerId::P2)
        .expect("P2")
        .bindings(GameAction::Action3)
        .iter()
        .copied()
        .filter(|s| matches!(s, PlayerSource::Keyboard(_)))
        .collect();
    assert_eq!(
        rec_ord_keys,
        vec![PlayerSource::Keyboard(KeyCode::Space), PlayerSource::Keyboard(KeyCode::KeyK)]
    );
    let rel_ord = load_or_create(&primary_ord);
    let rel_ord_keys: Vec<PlayerSource> = rel_ord
        .player(PlayerId::P2)
        .expect("P2")
        .bindings(GameAction::Action3)
        .iter()
        .copied()
        .filter(|s| matches!(s, PlayerSource::Keyboard(_)))
        .collect();
    assert_eq!(
        rel_ord_keys,
        vec![PlayerSource::Keyboard(KeyCode::Space), PlayerSource::Keyboard(KeyCode::KeyK)]
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn confirming_existing_binding_with_removable_peer_conflict_preserves_target_alternates_and_order() {
    let mut p1 = input::default_player_template(0);
    p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ));
    let mut p2 = input::default_player_template(1);
    p2.unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::ArrowUp));
    p2.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyW));
    p2.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyI));
    let base = InputSettings::from_players(vec![p1, p2]);

    // Live confirmation removes W from P2 (which keeps I) and preserves P1's [W, Q] order.
    let mut live = base.clone();
    live.rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyW))
        .expect("confirm W while stripping removable peer W");
    assert!(live.is_dirty());
    let live_p1_keys: Vec<PlayerSource> = live
        .player(PlayerId::P1)
        .expect("P1")
        .bindings(GameAction::MoveUp)
        .iter()
        .copied()
        .filter(|source| matches!(source, PlayerSource::Keyboard(_)))
        .collect();
    assert_eq!(
        live_p1_keys,
        vec![PlayerSource::Keyboard(KeyCode::KeyW), PlayerSource::Keyboard(KeyCode::KeyQ)]
    );
    let live_p2_keys: Vec<PlayerSource> = live
        .player(PlayerId::P2)
        .expect("P2")
        .bindings(GameAction::MoveUp)
        .iter()
        .copied()
        .filter(|source| matches!(source, PlayerSource::Keyboard(_)))
        .collect();
    assert_eq!(live_p2_keys, vec![PlayerSource::Keyboard(KeyCode::KeyI)]);

    // Recovery replays the same confirmation while preserving P1's [W, Q] alternates.
    let out = crate::input_settings_io::reconcile::reconcile_recovered_input_checked(
        base.clone(), &live, &base,
    );
    assert!(out.rejected_pad_transfers.is_empty());
    let rec_p1_keys: Vec<PlayerSource> = out
        .settings
        .player(PlayerId::P1)
        .expect("P1")
        .bindings(GameAction::MoveUp)
        .iter()
        .copied()
        .filter(|source| matches!(source, PlayerSource::Keyboard(_)))
        .collect();
    assert_eq!(
        rec_p1_keys,
        vec![PlayerSource::Keyboard(KeyCode::KeyW), PlayerSource::Keyboard(KeyCode::KeyQ)]
    );
    let rec_p2_keys: Vec<PlayerSource> = out
        .settings
        .player(PlayerId::P2)
        .expect("P2")
        .bindings(GameAction::MoveUp)
        .iter()
        .copied()
        .filter(|source| matches!(source, PlayerSource::Keyboard(_)))
        .collect();
    assert_eq!(rec_p2_keys, vec![PlayerSource::Keyboard(KeyCode::KeyI)]);
}

#[test]
fn cancelled_temporary_addition_and_deferred_rebind_later_legacy_override_preserve_intent() {
    use input::{AxisDirection, GamepadAxis, InputEvent, InputHandler};

    // bind(MoveUp, Q) -> unbind(MoveUp, W) -> unbind(MoveUp, Q) against recovered
    // MoveUp = Q must NOT preserve Q via stale protected_sources.
    let baseline = InputSettings::default_two_player();
    let mut fresh_q = InputSettings::default_two_player();
    if let Some(p1) = fresh_q.player_mut(PlayerId::P1) {
        p1.unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::KeyW));
        p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ));
    }
    let mut local_cancel = InputSettings::default_two_player();
    if let Some(p1) = local_cancel.player_mut(PlayerId::P1) {
        p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ));
        p1.unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::KeyW));
        p1.unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::KeyQ));
    }
    let out_cancel = crate::input_settings_io::reconcile::reconcile_recovered_input_checked(
        fresh_q, &local_cancel, &baseline,
    );
    assert!(out_cancel.rejected_pad_transfers.is_empty());
    assert!(
        !out_cancel
            .settings
            .player(PlayerId::P1)
            .expect("P1")
            .bindings(GameAction::MoveUp)
            .iter()
            .any(|source| matches!(source, PlayerSource::Keyboard(_))),
        "canceled Q must not survive via stale protected_sources"
    );

    // Deferred Rebind(MoveRight, RightStickX+) -> set_legacy_axis(MoveRight, true) ->
    // Rebind(Action3, RightStickY+) against recovered MoveRight (no axis, no legacy) and
    // Action3 = RightStickX+ must preserve MoveRight's legacy left-stick override after reload.
    let dir = std::env::temp_dir().join(format!(
        "insiculous_deferred_rebind_legacy_override_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let primary_path = dir.join("primary_deferred_legacy.json");

    let mut fresh_leg = InputSettings::default_two_player();
    if let Some(p1) = fresh_leg.player_mut(PlayerId::P1) {
        p1.unbind(
            GameAction::MoveRight,
            &PlayerSource::PadAxis(GamepadAxis::LeftStickX, AxisDirection::Positive),
        );
        p1.bind(
            GameAction::Action3,
            PlayerSource::PadAxis(GamepadAxis::RightStickX, AxisDirection::Positive),
        );
    }
    save(&primary_path, &fresh_leg).expect("save primary");

    let mut local_leg = InputSettings::default_two_player();
    local_leg
        .rebind_with_swap(
            PlayerId::P1,
            GameAction::MoveRight,
            PlayerSource::PadAxis(GamepadAxis::RightStickX, AxisDirection::Positive),
        )
        .expect("MoveRight = RightStickX+");
    local_leg
        .player_mut(PlayerId::P1)
        .expect("P1")
        .set_legacy_axis(GameAction::MoveRight, true);
    local_leg
        .rebind_with_swap(
            PlayerId::P1,
            GameAction::Action3,
            PlayerSource::PadAxis(GamepadAxis::RightStickY, AxisDirection::Positive),
        )
        .expect("Action3 = RightStickY+");

    let (recovered, _) = recover_and_save_input(
        &primary_path, None, &local_leg, &baseline, true, false, None,
    )
    .expect("recover deferred rebind + later legacy override");
    let mut left_stick = InputHandler::new();
    left_stick.queue_event(InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickX, 0.8));
    left_stick.process_queued_events();
    assert!(recovered.player(PlayerId::P1).expect("P1").has_legacy_axis(GameAction::MoveRight));
    assert!((recovered.move_x(PlayerId::P1, &left_stick) - 0.8).abs() < 0.01);

    let reloaded = load_or_create(&primary_path);
    assert!(reloaded.player(PlayerId::P1).expect("P1").has_legacy_axis(GameAction::MoveRight));
    assert!((reloaded.move_x(PlayerId::P1, &left_stick) - 0.8).abs() < 0.01);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn class_replacing_rebind_invalidates_stale_removal_provenance() {
    let dir = std::env::temp_dir().join(format!(
        "insiculous_rebind_clears_removed_provenance_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let primary_path = dir.join("primary.json");

    let mut baseline = InputSettings::default_two_player();
    if let Some(p1) = baseline.player_mut(PlayerId::P1) {
        p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ));
    }
    let mut local = baseline.clone();
    local.clear_pending_recovery_intent();

    // 1. Unbind Q, 2. Rebind MoveUp to E (replaces keyboard class), 3. Bind Q,
    // 4. Bind R to Action3, 5. Unbind E -> final local keyboard binding is [Q].
    local.player_mut(PlayerId::P1).expect("P1")
        .unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::KeyQ));
    local
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyE))
        .expect("rebind MoveUp to E");
    local.player_mut(PlayerId::P1).expect("P1")
        .bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ));
    local.player_mut(PlayerId::P1).expect("P1")
        .bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyR));
    local.player_mut(PlayerId::P1).expect("P1")
        .unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::KeyE));

    let mut primary = InputSettings::default_two_player();
    primary
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyK))
        .expect("primary MoveUp = K");
    primary
        .player_mut(PlayerId::P1)
        .expect("P1")
        .bind(GameAction::Menu, PlayerSource::Keyboard(KeyCode::KeyE));
    save(&primary_path, &primary).expect("save primary");

    let (recovered, _) = recover_and_save_input(
        &primary_path, None, &local, &baseline, true, false, None,
    )
    .expect("recover interleaved rebind + re-add");
    let keys: Vec<PlayerSource> = recovered
        .player(PlayerId::P1)
        .expect("P1")
        .bindings(GameAction::MoveUp)
        .iter()
        .copied()
        .filter(|source| matches!(source, PlayerSource::Keyboard(_)))
        .collect();
    assert_eq!(keys, vec![PlayerSource::Keyboard(KeyCode::KeyQ)]);

    let reloaded = load_or_create(&primary_path);
    let saved_keys: Vec<PlayerSource> = reloaded
        .player(PlayerId::P1)
        .expect("P1")
        .bindings(GameAction::MoveUp)
        .iter()
        .copied()
        .filter(|source| matches!(source, PlayerSource::Keyboard(_)))
        .collect();
    assert_eq!(saved_keys, vec![PlayerSource::Keyboard(KeyCode::KeyQ)]);

    // Also verify the combined assign_pad_and_rebind path clears removed provenance.
    let mut pad_baseline = InputSettings::default_two_player();
    if let Some(p1) = pad_baseline.player_mut(PlayerId::P1) {
        p1.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::LeftBumper));
    }
    let mut pad_local = pad_baseline.clone();
    pad_local.clear_pending_recovery_intent();
    pad_local.player_mut(PlayerId::P1).expect("P1")
        .unbind(GameAction::Action1, &PlayerSource::PadButton(GamepadButton::LeftBumper));
    pad_local
        .assign_pad_and_rebind_for_actions(
            PlayerId::P1,
            0,
            GameAction::Action1,
            PlayerSource::PadButton(GamepadButton::RightBumper),
            &[GameAction::Action1],
        )
        .expect("assign pad + rebind Action1 to RightBumper");
    pad_local.player_mut(PlayerId::P1).expect("P1")
        .bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::LeftBumper));
    pad_local.player_mut(PlayerId::P1).expect("P1")
        .bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyR));
    pad_local.player_mut(PlayerId::P1).expect("P1")
        .unbind(GameAction::Action1, &PlayerSource::PadButton(GamepadButton::RightBumper));

    let mut pad_primary = InputSettings::default_two_player();
    pad_primary
        .rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::PadButton(GamepadButton::LeftStick))
        .expect("primary Action1 = LeftStick");
    pad_primary
        .player_mut(PlayerId::P1)
        .expect("P1")
        .bind(GameAction::Menu, PlayerSource::PadButton(GamepadButton::RightBumper));
    let pad_out = crate::input_settings_io::reconcile::reconcile_recovered_input_checked(
        pad_primary, &pad_local, &pad_baseline,
    );
    let pad_buttons: Vec<PlayerSource> = pad_out
        .settings
        .player(PlayerId::P1)
        .expect("P1")
        .bindings(GameAction::Action1)
        .iter()
        .copied()
        .filter(|source| matches!(source, PlayerSource::PadButton(_)))
        .collect();
    assert_eq!(pad_buttons, vec![PlayerSource::PadButton(GamepadButton::LeftBumper)]);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn coalescing_preserves_outgoing_swap_dependency_on_identical_storage() {
    let dir = std::env::temp_dir().join(format!(
        "insiculous_coalesce_outgoing_swap_dep_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let primary_path = dir.join("primary.json");

    let mut baseline = InputSettings::default_two_player();
    if let Some(p1) = baseline.player_mut(PlayerId::P1) {
        p1.unbind(GameAction::Action1, &PlayerSource::Keyboard(KeyCode::Space));
        p1.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyW));
        p1.unbind(GameAction::Action3, &PlayerSource::Keyboard(KeyCode::KeyQ));
        p1.bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ));
    }
    save(&primary_path, &baseline).expect("save identical primary");

    let mut local = baseline.clone();
    local.clear_pending_recovery_intent();
    // 1. unbind(MoveUp, W) frees W so step 2 can swap W onto Action3.
    local
        .player_mut(PlayerId::P1)
        .expect("P1")
        .unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::KeyW));
    // 2. rebind_with_swap(Action1, Q) swaps Action1's W onto Action3.
    local
        .rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("swap Action1 W with Action3 Q");
    // 3. bind(MoveUp, Q) intentionally shares Q with Action1.
    local
        .player_mut(PlayerId::P1)
        .expect("P1")
        .bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ));

    let (recovered, _) = recover_and_save_input(
        &primary_path, None, &local, &baseline, true, false, None,
    )
    .expect("recover outgoing swap sequence");
    let keyboard_only = |settings: &InputSettings, action: GameAction| -> Vec<PlayerSource> {
        settings
            .player(PlayerId::P1)
            .expect("P1")
            .bindings(action)
            .iter()
            .copied()
            .filter(|source| matches!(source, PlayerSource::Keyboard(_)))
            .collect()
    };
    assert_eq!(keyboard_only(&recovered, GameAction::MoveUp), vec![PlayerSource::Keyboard(KeyCode::KeyQ)]);
    assert_eq!(keyboard_only(&recovered, GameAction::Action1), vec![PlayerSource::Keyboard(KeyCode::KeyQ)]);
    assert_eq!(keyboard_only(&recovered, GameAction::Action3), vec![PlayerSource::Keyboard(KeyCode::KeyW)]);

    let reloaded = load_or_create(&primary_path);
    assert_eq!(keyboard_only(&reloaded, GameAction::MoveUp), vec![PlayerSource::Keyboard(KeyCode::KeyQ)]);
    assert_eq!(keyboard_only(&reloaded, GameAction::Action1), vec![PlayerSource::Keyboard(KeyCode::KeyQ)]);
    assert_eq!(keyboard_only(&reloaded, GameAction::Action3), vec![PlayerSource::Keyboard(KeyCode::KeyW)]);

    let _ = std::fs::remove_dir_all(&dir);
}
