use input::{GameAction, GamepadButton, InputSettings, PlayerBindings, PlayerId, PlayerSource};
use winit::keyboard::KeyCode;

use crate::input_settings_io::reconcile::reconcile_recovered_input_checked;

#[test]
fn deferred_reset_honors_later_pad_supersession_and_replace_validates_clone_and_peer_conflicts() {
    let baseline = InputSettings::default_two_player();

    // Retried ResetPlayer(P1) honors later AssignPad(P2, Some(0)) rather than stealing pad 0.
    let mut fresh_p1 = input::default_player_template(0);
    fresh_p1.set_pad(None);
    let mut fresh_p2 = PlayerBindings::new();
    fresh_p2.set_pad(Some(0));
    fresh_p2.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::A));
    let fresh_pad_sup = InputSettings::from_players(vec![fresh_p1, fresh_p2]);
    let mut local_pad_sup = InputSettings::default_two_player();
    local_pad_sup.reset_player_to_defaults(PlayerId::P1).expect("reset P1");
    local_pad_sup.assign_pad_swap(PlayerId::P2, Some(0)).expect("P2 claims pad 0");
    local_pad_sup
        .player_mut(PlayerId::P2)
        .expect("P2")
        .bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ));
    let out_pad = reconcile_recovered_input_checked(fresh_pad_sup, &local_pad_sup, &baseline);
    assert!(out_pad.rejected_pad_transfers.is_empty());
    assert_eq!(out_pad.settings.pad_of(PlayerId::P1), None, "P1 does not steal superseded pad 0");
    assert_eq!(out_pad.settings.pad_of(PlayerId::P2), Some(0), "P2 keeps pad 0");

    // Restoring a cloned P1 after an earlier rebind discards the obsolete Q rebind on recovery.
    let mut local_clone_restore = InputSettings::default_two_player();
    let original_p1 = local_clone_restore.player(PlayerId::P1).expect("P1").clone();
    local_clone_restore
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("rebind P1 MoveUp = Q");
    *local_clone_restore.player_mut(PlayerId::P1).expect("P1") = original_p1;
    local_clone_restore.assign_pad_swap(PlayerId::P2, Some(3)).expect("P2 pad 3");
    let out_clone = reconcile_recovered_input_checked(
        InputSettings::default_two_player(),
        &local_clone_restore,
        &baseline,
    );
    assert!(out_clone.rejected_pad_transfers.is_empty());
    assert_eq!(out_clone.settings.pad_of(PlayerId::P2), Some(3));
    let p1_move_up = out_clone.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveUp);
    assert!(p1_move_up.contains(&PlayerSource::Keyboard(KeyCode::KeyW)), "original W restored");
    assert!(!p1_move_up.contains(&PlayerSource::Keyboard(KeyCode::KeyQ)), "obsolete Q dropped");

    // Whole-slot replacement rejects conflicting recovered peer control instead of duplicating Q.
    let mut fresh_p2_q = InputSettings::default_two_player();
    fresh_p2_q
        .rebind_with_swap(PlayerId::P2, GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("saved P2 Action1 = Q");
    let mut custom_p1 = PlayerBindings::new();
    custom_p1.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ));
    custom_p1.bind(GameAction::Menu, PlayerSource::Keyboard(KeyCode::Escape));
    let mut local_conflict = InputSettings::default_two_player();
    *local_conflict.player_mut(PlayerId::P1).expect("P1") = custom_p1;
    let out_conflict = reconcile_recovered_input_checked(fresh_p2_q, &local_conflict, &baseline);
    assert!(!out_conflict.rejected_pad_transfers.is_empty(), "peer conflict rejected");
    assert!(
        !out_conflict
            .settings
            .player(PlayerId::P1)
            .expect("P1")
            .bindings(GameAction::Action1)
            .contains(&PlayerSource::Keyboard(KeyCode::KeyQ)),
        "Q is not duplicated onto both players"
    );

    // Deferred ReplacePlayer(P1, Action1 = Q) unblocked after P1 rebinds Action1 = E and
    // P2 frees Q via Action1 = R preserves E instead of overwriting with obsolete Q.
    let mut fresh_p2_only_q = InputSettings::default_two_player();
    fresh_p2_only_q
        .rebind_with_swap(PlayerId::P2, GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("saved P2 Action1 = Q");
    let mut custom_q = PlayerBindings::new();
    custom_q.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ));
    custom_q.bind(GameAction::Menu, PlayerSource::Keyboard(KeyCode::Escape));
    let mut local_deferred_rep = InputSettings::default_two_player();
    *local_deferred_rep.player_mut(PlayerId::P1).expect("P1") = custom_q;
    local_deferred_rep
        .rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyE))
        .expect("P1 rebind E");
    local_deferred_rep
        .rebind_with_swap(PlayerId::P2, GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyR))
        .expect("P2 frees Q");
    let out_def_rep = reconcile_recovered_input_checked(fresh_p2_only_q, &local_deferred_rep, &baseline);
    assert!(out_def_rep.rejected_pad_transfers.is_empty());
    assert_eq!(
        out_def_rep.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::Action1),
        &[PlayerSource::Keyboard(KeyCode::KeyE)]
    );

    // Draining a clean slot replacement via another `player_mut` preserves dirty & persisted status.
    let mut source_clean = InputSettings::default_two_player();
    source_clean
        .rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyZ))
        .expect("custom Z");
    source_clean.take_dirty();
    let copied_clean = source_clean.player(PlayerId::P1).expect("P1").clone();
    let mut target_clean = InputSettings::default_two_player();
    *target_clean.player_mut(PlayerId::P1).expect("P1") = copied_clean;
    let _ = target_clean.player_mut(PlayerId::P2);
    assert!(target_clean.is_dirty(), "clean replacement stays dirty after subsequent player_mut");

    // ResetAll followed by ensure_players(3) + P3 Action1 = Q does not invent default pad 2 for P3.
    let mut local_reset_then_p3 = InputSettings::default_two_player();
    local_reset_then_p3.reset_all_to_defaults();
    local_reset_then_p3.ensure_players(3);
    local_reset_then_p3
        .player_mut(PlayerId(2))
        .expect("P3")
        .bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ));
    let out_p3 = reconcile_recovered_input_checked(InputSettings::default_two_player(), &local_reset_then_p3, &baseline);
    assert_eq!(out_p3.settings.pad_of(PlayerId(2)), None, "P3 created after reset stays pad-less");
    assert!(out_p3.settings.player(PlayerId(2)).expect("P3").bindings(GameAction::MoveUp).is_empty());
    assert_eq!(
        out_p3.settings.player(PlayerId(2)).expect("P3").bindings(GameAction::Action1),
        &[PlayerSource::Keyboard(KeyCode::KeyQ)]
    );

    // Interleaved direct edits across MoveDown and MoveUp preserve chronological order without swapping S onto MoveUp.
    let mut local_interleaved = InputSettings::default_two_player();
    if let Some(p1) = local_interleaved.player_mut(PlayerId::P1) {
        p1.unbind(GameAction::MoveDown, &PlayerSource::Keyboard(KeyCode::KeyS));
        p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyR));
        p1.bind(GameAction::MoveDown, PlayerSource::Keyboard(KeyCode::KeyW));
        p1.unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::KeyW));
    }
    let out_interleaved = reconcile_recovered_input_checked(InputSettings::default_two_player(), &local_interleaved, &baseline);
    let p1_int = out_interleaved.settings.player(PlayerId::P1).expect("P1");
    assert!(!p1_int.bindings(GameAction::MoveUp).contains(&PlayerSource::Keyboard(KeyCode::KeyS)), "S stays unbound");
    assert!(p1_int.bindings(GameAction::MoveUp).contains(&PlayerSource::Keyboard(KeyCode::KeyR)));
    assert!(p1_int.bindings(GameAction::MoveDown).contains(&PlayerSource::Keyboard(KeyCode::KeyW)));
}

#[test]
fn superseded_pad_replacement_rejects_unusable_slot_and_reset_replays_committed_supersession() {
    let baseline = InputSettings::default_two_player();

    // Pad-only replacement whose pad claim is superseded while P1 remains pad-less rejects
    // atomically instead of wiping P1's working keyboard Q binding.
    let mut fresh_p1 = PlayerBindings::new();
    fresh_p1.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ));
    let mut fresh_p2 = PlayerBindings::new();
    fresh_p2.set_pad(Some(0));
    fresh_p2.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::A));
    let fresh_pad_only = InputSettings::from_players(vec![fresh_p1, fresh_p2]);

    let mut pad_only_p1 = PlayerBindings::new();
    pad_only_p1.set_pad(Some(0));
    pad_only_p1.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::A));
    let mut local_superseded_rep = InputSettings::default_two_player();
    *local_superseded_rep.player_mut(PlayerId::P1).expect("P1") = pad_only_p1;
    local_superseded_rep.assign_pad_swap(PlayerId::P2, Some(0)).expect("P2 swaps onto pad 0");
    let out_unusable = reconcile_recovered_input_checked(fresh_pad_only, &local_superseded_rep, &baseline);
    assert!(!out_unusable.rejected_pad_transfers.is_empty(), "pad-only replacement rejected when pad unavailable");
    assert_eq!(
        out_unusable.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::Action1),
        &[PlayerSource::Keyboard(KeyCode::KeyQ)],
        "P1 retains working recovered Q binding"
    );

    // Retried ResetPlayer(P2) reconstructs committed captures in commit order with their
    // recorded supersession flags instead of re-failing on obsolete pad-0 capture.
    let mut fresh_reset_p1 = PlayerBindings::new();
    fresh_reset_p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::ArrowUp));
    fresh_reset_p1.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::Space));
    let mut fresh_reset_p2 = PlayerBindings::new();
    fresh_reset_p2.set_pad(Some(0));
    fresh_reset_p2.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::A));
    let fresh_reset = InputSettings::from_players(vec![fresh_reset_p1, fresh_reset_p2]);

    let mut local_reset_cap = InputSettings::default_two_player();
    local_reset_cap
        .assign_pad_and_rebind(PlayerId::P1, 0, GameAction::Action1, PlayerSource::PadButton(GamepadButton::A))
        .expect("capture pad 0 / A for P1");
    local_reset_cap.assign_pad_swap(PlayerId::P1, Some(2)).expect("P1 picks pad 2");
    local_reset_cap.reset_player_to_defaults(PlayerId::P2).expect("reset P2");
    local_reset_cap
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyI))
        .expect("P1 frees ArrowUp");
    let out_reset = reconcile_recovered_input_checked(fresh_reset, &local_reset_cap, &baseline);
    assert!(out_reset.rejected_pad_transfers.is_empty(), "now-feasible P2 reset succeeds: {:?}", out_reset.rejected_pad_transfers);
    assert_eq!(out_reset.settings.pad_of(PlayerId::P1), Some(2));
    assert_eq!(out_reset.settings.pad_of(PlayerId::P2), Some(1));
    assert!(
        out_reset
            .settings
            .player(PlayerId::P2)
            .expect("P2")
            .bindings(GameAction::MoveUp)
            .contains(&PlayerSource::Keyboard(KeyCode::ArrowUp)),
        "P2 reset restored default ArrowUp"
    );

    // Adding replacement Q before removing old W still clears recovered K (both orders match).
    let mut fresh_move_k = InputSettings::default_two_player();
    fresh_move_k
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyK))
        .expect("saved MoveUp = K");
    let mut local_add_before_remove = InputSettings::default_two_player();
    if let Some(p1) = local_add_before_remove.player_mut(PlayerId::P1) {
        p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ));
        p1.unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::KeyW));
    }
    let out_add_first = reconcile_recovered_input_checked(fresh_move_k.clone(), &local_add_before_remove, &baseline);
    let p1_add_first = out_add_first.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveUp);
    assert!(p1_add_first.contains(&PlayerSource::Keyboard(KeyCode::KeyQ)), "Q installed");
    assert!(!p1_add_first.contains(&PlayerSource::Keyboard(KeyCode::KeyK)), "obsolete K displaced");

    // Deferred direct batch retains its keyboard-clear intent while protecting later-added Q.
    let mut fresh_k_rt = fresh_move_k;
    fresh_k_rt
        .rebind_with_swap(PlayerId::P1, GameAction::Action4, PlayerSource::PadButton(GamepadButton::RightTrigger))
        .expect("saved Action4 = RT");
    let mut local_deferred_clear = InputSettings::default_two_player();
    if let Some(p1) = local_deferred_clear.player_mut(PlayerId::P1) {
        p1.unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::KeyW));
        p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyE));
        p1.bind(GameAction::MoveUp, PlayerSource::PadButton(GamepadButton::RightTrigger));
    }
    local_deferred_clear.assign_pad_swap(PlayerId::P2, Some(3)).expect("separate batches");
    local_deferred_clear
        .player_mut(PlayerId::P1)
        .expect("P1")
        .bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ));
    local_deferred_clear
        .rebind_with_swap(PlayerId::P1, GameAction::Action4, PlayerSource::PadButton(GamepadButton::LeftTrigger))
        .expect("free RT");
    let out_def_clear = reconcile_recovered_input_checked(fresh_k_rt, &local_deferred_clear, &baseline);
    assert!(out_def_clear.rejected_pad_transfers.is_empty());
    let p1_def = out_def_clear.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveUp);
    assert!(!p1_def.contains(&PlayerSource::Keyboard(KeyCode::KeyK)), "obsolete K cleared on retry");
    assert!(p1_def.contains(&PlayerSource::Keyboard(KeyCode::KeyE)), "E installed");
    assert!(p1_def.contains(&PlayerSource::Keyboard(KeyCode::KeyQ)), "later Q preserved");
    assert!(p1_def.contains(&PlayerSource::PadButton(GamepadButton::RightTrigger)), "RT installed");

    // Deferred ResetPlayer(P3) whose pad-2 claim is superseded while P3 stays pad-less
    // rejects atomically instead of overwriting P3's working keyboard Q with inert pad defaults.
    let mut fresh_p2_pad2 = PlayerBindings::new();
    fresh_p2_pad2.set_pad(Some(2));
    fresh_p2_pad2.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::A));
    let mut fresh_p3_kb = PlayerBindings::new();
    fresh_p3_kb.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ));
    let fresh_p3_reset = InputSettings::from_players(vec![
        input::default_player_template(0),
        fresh_p2_pad2,
        fresh_p3_kb,
    ]);
    let mut local_p3_reset = InputSettings::default_two_player();
    local_p3_reset.ensure_local_players(3);
    local_p3_reset.reset_player_to_defaults(PlayerId(2)).expect("reset P3");
    local_p3_reset.assign_pad_swap(PlayerId::P2, Some(2)).expect("P2 claims pad 2");
    let out_p3_reset = reconcile_recovered_input_checked(fresh_p3_reset, &local_p3_reset, &baseline);
    assert!(!out_p3_reset.rejected_pad_transfers.is_empty(), "pad-only P3 reset rejected without pad");
    assert_eq!(
        out_p3_reset.settings.player(PlayerId(2)).expect("P3").bindings(GameAction::Action1),
        &[PlayerSource::Keyboard(KeyCode::KeyQ)],
        "P3 keeps working recovered keyboard Q"
    );

    // Retried rebind(P1, Action4, Q) after later direct bind(Action4, K) preserves both Q and K.
    let mut fresh_a3_q = InputSettings::default_two_player();
    fresh_a3_q
        .rebind_with_swap(PlayerId::P1, GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("saved Action3 = Q");
    let mut local_rebind_then_alt = InputSettings::default_two_player();
    local_rebind_then_alt
        .rebind_with_swap(PlayerId::P1, GameAction::Action4, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("Action4 = Q");
    local_rebind_then_alt
        .player_mut(PlayerId::P1)
        .expect("P1")
        .bind(GameAction::Action4, PlayerSource::Keyboard(KeyCode::KeyK));
    local_rebind_then_alt
        .rebind_with_swap(PlayerId::P1, GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyR))
        .expect("free Q on Action3");
    let out_rebind_alt = reconcile_recovered_input_checked(fresh_a3_q, &local_rebind_then_alt, &baseline);
    assert!(out_rebind_alt.rejected_pad_transfers.is_empty());
    let p1_a4 = out_rebind_alt.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::Action4);
    assert!(p1_a4.contains(&PlayerSource::Keyboard(KeyCode::KeyQ)), "deferred rebind Q installed");
    assert!(p1_a4.contains(&PlayerSource::Keyboard(KeyCode::KeyK)), "later alternate K preserved");

    // Retrying a deferred P2 reset after deferred P1 rebind + alternate K preserves both Q and K.
    let mut fresh_reset_and_alt = InputSettings::default_two_player();
    fresh_reset_and_alt
        .rebind_with_swap(PlayerId::P1, GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("saved P1 Action3 = Q");
    fresh_reset_and_alt
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::ArrowUp))
        .expect("saved P1 MoveUp = ArrowUp, P2 MoveUp = W");
    let mut local_reset_and_alt = InputSettings::default_two_player();
    local_reset_and_alt
        .rebind_with_swap(PlayerId::P1, GameAction::Action4, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("Action4 = Q");
    local_reset_and_alt
        .player_mut(PlayerId::P1)
        .expect("P1")
        .bind(GameAction::Action4, PlayerSource::Keyboard(KeyCode::KeyK));
    local_reset_and_alt.reset_player_to_defaults(PlayerId::P2).expect("reset P2");
    local_reset_and_alt
        .rebind_with_swap(PlayerId::P1, GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyR))
        .expect("free Q");
    local_reset_and_alt
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyI))
        .expect("free ArrowUp");
    let out_reset_alt = reconcile_recovered_input_checked(fresh_reset_and_alt, &local_reset_and_alt, &baseline);
    assert!(out_reset_alt.rejected_pad_transfers.is_empty());
    let p1_a4_reset = out_reset_alt.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::Action4);
    assert!(p1_a4_reset.contains(&PlayerSource::Keyboard(KeyCode::KeyQ)), "Q preserved across P2 reset rebuild");
    assert!(p1_a4_reset.contains(&PlayerSource::Keyboard(KeyCode::KeyK)), "K preserved across P2 reset rebuild");

    // Add-before-remove separated by an unrelated edit on Action3 still clears recovered K while keeping Q.
    let mut fresh_k_sep = InputSettings::default_two_player();
    fresh_k_sep
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyK))
        .expect("saved MoveUp = K");
    let mut local_sep_add_remove = InputSettings::default_two_player();
    if let Some(p1) = local_sep_add_remove.player_mut(PlayerId::P1) {
        p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ));
        p1.bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyE));
        p1.unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::KeyW));
    }
    let out_sep = reconcile_recovered_input_checked(fresh_k_sep, &local_sep_add_remove, &baseline);
    let p1_sep = out_sep.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveUp);
    assert!(p1_sep.contains(&PlayerSource::Keyboard(KeyCode::KeyQ)), "Q preserved");
    assert!(!p1_sep.contains(&PlayerSource::Keyboard(KeyCode::KeyK)), "obsolete K displaced despite intervening Action3 edit");

    // Pad-superseded ResetPlayer(P1) rejects atomically if it would disable P1's usable Action3 = Q.
    let mut fresh_p1_a3 = input::default_player_template(0);
    fresh_p1_a3.set_pad(None);
    fresh_p1_a3.bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ));
    let mut fresh_p2_pad0 = PlayerBindings::new();
    fresh_p2_pad0.set_pad(Some(0));
    fresh_p2_pad0.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::A));
    let fresh_p1_a3_settings = InputSettings::from_players(vec![fresh_p1_a3, fresh_p2_pad0]);
    let mut local_p1_reset_sup = InputSettings::default_two_player();
    local_p1_reset_sup.reset_player_to_defaults(PlayerId::P1).expect("reset P1");
    local_p1_reset_sup.assign_pad_swap(PlayerId::P2, Some(0)).expect("P2 claims pad 0");
    let out_p1_a3 = reconcile_recovered_input_checked(fresh_p1_a3_settings, &local_p1_reset_sup, &baseline);
    assert!(!out_p1_a3.rejected_pad_transfers.is_empty(), "pad-superseded reset rejects disabling Action3");
    assert!(
        out_p1_a3.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::Action3).contains(&PlayerSource::Keyboard(KeyCode::KeyQ)),
        "P1 retains usable Action3 = Q"
    );

    // Deferred rebind(P2, MoveUp, W) is superseded by a later committed ResetPlayer(P1) claiming W.
    let mut fresh_menu_w = InputSettings::default_two_player();
    fresh_menu_w.rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ)).expect("P1 MoveUp = Q");
    fresh_menu_w.rebind_with_swap(PlayerId::P2, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyE)).expect("P2 MoveUp = E");
    fresh_menu_w.player_mut(PlayerId::P1).expect("P1").bind(GameAction::Menu, PlayerSource::Keyboard(KeyCode::KeyW));
    let mut local_reset_sup_rebind = InputSettings::default_two_player();
    local_reset_sup_rebind.rebind_with_swap(PlayerId::P2, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyW)).expect("P2 MoveUp = W");
    local_reset_sup_rebind.player_mut(PlayerId::P2).expect("P2").bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyI));
    local_reset_sup_rebind.reset_player_to_defaults(PlayerId::P1).expect("reset P1 reclaims W");
    let out_reset_sup = reconcile_recovered_input_checked(fresh_menu_w, &local_reset_sup_rebind, &baseline);
    assert!(out_reset_sup.rejected_pad_transfers.is_empty());
    let p1_final_up = out_reset_sup.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveUp);
    let p2_final_up = out_reset_sup.settings.player(PlayerId::P2).expect("P2").bindings(GameAction::MoveUp);
    assert!(p1_final_up.contains(&PlayerSource::Keyboard(KeyCode::KeyW)), "P1 reset keeps W");
    assert!(!p2_final_up.contains(&PlayerSource::Keyboard(KeyCode::KeyW)), "superseded P2 W rebind does not steal W back");
    assert!(p2_final_up.contains(&PlayerSource::Keyboard(KeyCode::KeyI)), "P2 keeps alternate I");

    // Clearing P1 Action1, changing P2 pad, then binding P1 Action1 = E swaps Q onto P2
    // atomically (and if blocked by reserved Menu = E, retains Q rather than emptying Action1).
    let mut fresh_q_e = InputSettings::default_two_player();
    fresh_q_e.rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ)).expect("P1 A1 = Q");
    fresh_q_e.rebind_with_swap(PlayerId::P2, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyE)).expect("P2 MoveUp = E");
    let mut local_clear_pad_bind = InputSettings::default_two_player();
    if let Some(p1) = local_clear_pad_bind.player_mut(PlayerId::P1) {
        for source in p1.bindings(GameAction::Action1).to_vec() {
            p1.unbind(GameAction::Action1, &source);
        }
    }
    local_clear_pad_bind.assign_pad_swap(PlayerId::P2, Some(3)).expect("P2 pad 3");
    local_clear_pad_bind.player_mut(PlayerId::P1).expect("P1").bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyE));
    let out_atomic_swap = reconcile_recovered_input_checked(fresh_q_e.clone(), &local_clear_pad_bind, &baseline);
    assert!(out_atomic_swap.rejected_pad_transfers.is_empty());
    assert_eq!(out_atomic_swap.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::Action1), &[PlayerSource::Keyboard(KeyCode::KeyE)]);
    assert!(out_atomic_swap.settings.player(PlayerId::P2).expect("P2").bindings(GameAction::MoveUp).contains(&PlayerSource::Keyboard(KeyCode::KeyQ)));
    let mut fresh_blocked_e = fresh_q_e;
    fresh_blocked_e.player_mut(PlayerId::P2).expect("P2").bind(GameAction::Menu, PlayerSource::Keyboard(KeyCode::KeyE));
    let out_atomic_rollback = reconcile_recovered_input_checked(fresh_blocked_e, &local_clear_pad_bind, &baseline);
    assert!(!out_atomic_rollback.rejected_pad_transfers.is_empty());
    assert!(
        out_atomic_rollback.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::Action1).contains(&PlayerSource::Keyboard(KeyCode::KeyQ)),
        "rejected replacement retains recovered Q instead of emptying Action1"
    );

    // Whole-settings replacement (`InputSettings::from_players(...)` + `mark_dirty()`) preserves
    // P1 MoveUp = Q through `recover_and_save_input` recovery lifecycle.
    let mut custom_p1_q = input::default_player_template(0);
    custom_p1_q.unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::KeyW));
    custom_p1_q.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ));
    let mut whole_replaced = InputSettings::from_players(vec![custom_p1_q, input::default_player_template(1)]);
    whole_replaced.mark_dirty();
    let temp_dir = std::env::temp_dir().join(format!("insiculous_whole_replace_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp_dir);
    let slot_path = temp_dir.join("input.json");
    crate::input_settings_io::save(&slot_path, &InputSettings::default_two_player()).expect("write recovered disk file");
    let (recovered, status) = crate::input_settings_io::recover_and_save_input(
        &slot_path,
        None,
        &whole_replaced,
        &baseline,
        whole_replaced.is_dirty(),
        false,
        None,
    )
    .expect("recover whole-settings replacement");
    assert_eq!(status, crate::user_settings::LoadStatus::Clean);
    let p1_whole = recovered.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveUp);
    assert!(p1_whole.contains(&PlayerSource::Keyboard(KeyCode::KeyQ)), "Q preserved from from_players replacement");
    assert!(!p1_whole.contains(&PlayerSource::Keyboard(KeyCode::KeyW)), "old W displaced");
    let _ = std::fs::remove_dir_all(&temp_dir);

    // Adding alternate Q before confirming existing W preserves both W and Q against recovered K.
    let mut fresh_k_confirm = InputSettings::default_two_player();
    fresh_k_confirm
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyK))
        .expect("saved MoveUp = K");
    let mut local_q_then_confirm_w = InputSettings::default_two_player();
    local_q_then_confirm_w
        .player_mut(PlayerId::P1)
        .expect("P1")
        .bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ));
    local_q_then_confirm_w
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyW))
        .expect("confirm W no-op");
    let out_confirm = reconcile_recovered_input_checked(fresh_k_confirm, &local_q_then_confirm_w, &baseline);
    let p1_confirm = out_confirm.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveUp);
    assert!(p1_confirm.contains(&PlayerSource::Keyboard(KeyCode::KeyW)), "confirmed W installed");
    assert!(p1_confirm.contains(&PlayerSource::Keyboard(KeyCode::KeyQ)), "earlier alternate Q preserved");
    assert!(!p1_confirm.contains(&PlayerSource::Keyboard(KeyCode::KeyK)), "obsolete K displaced");

    // Swapping P1 onto materialized P3's pad 2 does not inject P3 template bindings into recovered P3.
    let mut fresh_p3_rt = PlayerBindings::new();
    fresh_p3_rt.set_pad(Some(2));
    fresh_p3_rt.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::RightTrigger));
    let fresh_three = InputSettings::from_players(vec![
        input::default_player_template(0),
        input::default_player_template(1),
        fresh_p3_rt,
    ]);
    let mut local_swap_p3 = InputSettings::default_two_player();
    local_swap_p3.ensure_local_players(3);
    local_swap_p3.assign_pad_swap(PlayerId::P1, Some(2)).expect("swap P1 onto pad 2");
    let out_swap_p3 = reconcile_recovered_input_checked(fresh_three, &local_swap_p3, &baseline);
    assert!(out_swap_p3.rejected_pad_transfers.is_empty());
    assert_eq!(out_swap_p3.settings.pad_of(PlayerId::P1), Some(2));
    assert_eq!(out_swap_p3.settings.pad_of(PlayerId(2)), Some(0));
    assert_eq!(
        out_swap_p3.settings.player(PlayerId(2)).expect("P3").bindings(GameAction::Action1),
        &[PlayerSource::PadButton(GamepadButton::RightTrigger)],
        "untouched P3 template bindings are not injected into recovered P3"
    );

    // Keyboard edit on materialized P3 before assigning P3 pad 3 must NOT seed template pad 2
    // as a swap target to steal pad 3 from pad-only recovered P1.
    let mut fresh_p1_pad3 = PlayerBindings::new();
    fresh_p1_pad3.set_pad(Some(3));
    fresh_p1_pad3.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::A));
    let fresh_two_p1_pad3 = InputSettings::from_players(vec![fresh_p1_pad3, input::default_player_template(1)]);
    let mut local_kb_then_pad3 = InputSettings::default_two_player();
    local_kb_then_pad3.ensure_local_players(3);
    local_kb_then_pad3
        .player_mut(PlayerId(2))
        .expect("P3")
        .bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyK));
    local_kb_then_pad3.assign_pad_swap(PlayerId(2), Some(3)).expect("P3 claims pad 3 locally");
    let out_no_steal = reconcile_recovered_input_checked(fresh_two_p1_pad3, &local_kb_then_pad3, &baseline);
    assert!(!out_no_steal.rejected_pad_transfers.is_empty(), "pad 3 transfer rejected instead of swapping P1 onto template pad 2");
    assert_eq!(out_no_steal.settings.pad_of(PlayerId::P1), Some(3), "P1 keeps pad 3");

    // Swapping P1 onto materialized P3's pad 2 against a 2-player recovered file materializes P3
    // and preserves both P1 = pad 2 and P3 = pad 0.
    let out_two_to_three = reconcile_recovered_input_checked(InputSettings::default_two_player(), &local_swap_p3, &baseline);
    assert!(out_two_to_three.rejected_pad_transfers.is_empty());
    assert_eq!(out_two_to_three.settings.player_count(), 3, "swapped P3 materialized and preserved");
    assert_eq!(out_two_to_three.settings.pad_of(PlayerId::P1), Some(2));
    assert_eq!(out_two_to_three.settings.pad_of(PlayerId(2)), Some(0));

    // Materializing P4 via keyboard edit before assigning P3 pad 3 clears P3's synthetic
    // intermediate template pad 2 so P3 cannot steal pad 3 from pad-only recovered P1.
    let mut fresh_p1_only3 = PlayerBindings::new();
    fresh_p1_only3.set_pad(Some(3));
    fresh_p1_only3.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::A));
    let fresh_two_p4 = InputSettings::from_players(vec![fresh_p1_only3, input::default_player_template(1)]);
    let mut local_p4_then_p3 = InputSettings::default_two_player();
    local_p4_then_p3.ensure_local_players(4);
    local_p4_then_p3
        .player_mut(PlayerId(3))
        .expect("P4")
        .bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyK));
    local_p4_then_p3.assign_pad_swap(PlayerId(2), Some(3)).expect("P3 claims pad 3 locally");
    let out_p4_p3 = reconcile_recovered_input_checked(fresh_two_p4, &local_p4_then_p3, &baseline);
    assert!(!out_p4_p3.rejected_pad_transfers.is_empty(), "intermediate P3 template pad does not steal pad 3");
    assert_eq!(out_p4_p3.settings.pad_of(PlayerId::P1), Some(3), "P1 keeps pad 3");

    // Whole-settings replacement with Action3 = Q followed by confirming MoveUp = W and
    // rebinding MoveUp = Q preserves the resulting swap (Action3 = W, MoveUp = Q).
    let mut p1_with_a3_q = input::default_player_template(0);
    p1_with_a3_q.bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ));
    let mut local_from_then_swap = InputSettings::from_players(vec![p1_with_a3_q, input::default_player_template(1)]);
    local_from_then_swap.mark_dirty();
    local_from_then_swap
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyW))
        .expect("confirm W");
    local_from_then_swap
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("rebind MoveUp = Q swaps W to Action3");
    let out_from_swap = reconcile_recovered_input_checked(
        InputSettings::default_two_player(),
        &local_from_then_swap,
        &baseline,
    );
    assert!(out_from_swap.rejected_pad_transfers.is_empty());
    let p1_fs = out_from_swap.settings.player(PlayerId::P1).expect("P1");
    assert!(p1_fs.bindings(GameAction::MoveUp).contains(&PlayerSource::Keyboard(KeyCode::KeyQ)));
    assert!(p1_fs.bindings(GameAction::Action3).contains(&PlayerSource::Keyboard(KeyCode::KeyW)), "swapped W survives on Action3");

    // Repeated unchanged assign_pad calls stay bounded (deduplicated).
    let mut local_noop_pad = InputSettings::default_two_player();
    for _ in 0..100 {
        local_noop_pad.assign_pad(PlayerId::P1, Some(0));
    }
    assert_eq!(local_noop_pad.collected_edit_ops().len(), 1, "repeated unchanged assign_pad deduplicates");

    // Restoring a protected analog LT binding rejects atomically if the swap placed digital LT
    // on Action2, preventing physical trigger aliasing across two actions.
    let mut fresh_lt_p1 = PlayerBindings::new();
    fresh_lt_p1.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::Space));
    fresh_lt_p1.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::LeftTrigger));
    fresh_lt_p1.bind(GameAction::Action2, PlayerSource::PadButton(GamepadButton::B));
    let mut fresh_lt_p2 = PlayerBindings::new();
    fresh_lt_p2.set_pad(Some(0));
    fresh_lt_p2.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::A));
    let fresh_lt_alias = InputSettings::from_players(vec![fresh_lt_p1, fresh_lt_p2]);
    let mut local_lt_alias = InputSettings::default_two_player();
    local_lt_alias
        .assign_pad_and_rebind(PlayerId::P1, 0, GameAction::Action1, PlayerSource::PadButton(GamepadButton::B))
        .expect("capture pad 0 / B");
    local_lt_alias
        .player_mut(PlayerId::P1)
        .expect("P1")
        .bind(
            GameAction::Action1,
            PlayerSource::PadAxis(input::GamepadAxis::LeftTrigger, input::AxisDirection::Positive),
        );
    local_lt_alias.assign_pad_swap(PlayerId::P1, Some(2)).expect("select pad 2");
    let out_lt_alias = reconcile_recovered_input_checked(fresh_lt_alias, &local_lt_alias, &baseline);
    assert!(!out_lt_alias.rejected_pad_transfers.is_empty(), "trigger alias conflict rejected");
    let p1_lt = out_lt_alias.settings.player(PlayerId::P1).expect("P1");
    let a1_has_lt = p1_lt.bindings(GameAction::Action1).iter().any(|s| s.physical_control() == PlayerSource::PadButton(GamepadButton::LeftTrigger).physical_control());
    let a2_has_lt = p1_lt.bindings(GameAction::Action2).iter().any(|s| s.physical_control() == PlayerSource::PadButton(GamepadButton::LeftTrigger).physical_control());
    assert!(!(a1_has_lt && a2_has_lt), "LT is never bound to both Action1 and Action2");

    // Deferred whole-action clear pruned by a later keyboard rebind still clears MouseRight
    // while preserving the later KeyE and installing RT.
    let mut fresh_rmb = InputSettings::default_two_player();
    fresh_rmb.rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyK)).expect("K");
    fresh_rmb.player_mut(PlayerId::P1).expect("P1").bind(GameAction::MoveUp, PlayerSource::Mouse(winit::event::MouseButton::Right));
    fresh_rmb.rebind_with_swap(PlayerId::P1, GameAction::Action4, PlayerSource::PadButton(GamepadButton::RightTrigger)).expect("RT");
    let mut local_clear_rmb = InputSettings::default_two_player();
    if let Some(p1) = local_clear_rmb.player_mut(PlayerId::P1) {
        for source in p1.bindings(GameAction::MoveUp).to_vec() {
            p1.unbind(GameAction::MoveUp, &source);
        }
        p1.bind(GameAction::MoveUp, PlayerSource::PadButton(GamepadButton::RightTrigger));
    }
    local_clear_rmb.rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyE)).expect("KeyE");
    local_clear_rmb.rebind_with_swap(PlayerId::P1, GameAction::Action4, PlayerSource::PadButton(GamepadButton::RightBumper)).expect("RB");
    let out_rmb = reconcile_recovered_input_checked(fresh_rmb, &local_clear_rmb, &baseline);
    assert!(out_rmb.rejected_pad_transfers.is_empty());
    let p1_rmb = out_rmb.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveUp);
    assert!(p1_rmb.contains(&PlayerSource::Keyboard(KeyCode::KeyE)), "KeyE preserved");
    assert!(p1_rmb.contains(&PlayerSource::PadButton(GamepadButton::RightTrigger)), "RT installed");
    assert!(!p1_rmb.contains(&PlayerSource::Mouse(winit::event::MouseButton::Right)), "cleared RMB removed");

    // Deferred alternate Q retained by later confirmation of W survives after Action3 frees Q.
    let mut fresh_def_q = InputSettings::default_two_player();
    fresh_def_q.rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyK)).expect("K");
    fresh_def_q.rebind_with_swap(PlayerId::P1, GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ)).expect("Q");
    let mut local_def_confirm = InputSettings::default_two_player();
    local_def_confirm.player_mut(PlayerId::P1).expect("P1").bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ));
    local_def_confirm.rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyW)).expect("confirm W");
    local_def_confirm.rebind_with_swap(PlayerId::P1, GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyR)).expect("free Q");
    let out_def_confirm = reconcile_recovered_input_checked(fresh_def_q, &local_def_confirm, &baseline);
    assert!(out_def_confirm.rejected_pad_transfers.is_empty());
    let p1_dc = out_def_confirm.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveUp);
    assert!(p1_dc.contains(&PlayerSource::Keyboard(KeyCode::KeyW)) && p1_dc.contains(&PlayerSource::Keyboard(KeyCode::KeyQ)), "W and deferred Q both survive");
}

/// Tong's kind of defaults: player one aims with the arrows, so player two moves up with I.
fn game_defaults() -> Vec<PlayerBindings> {
    let mut players = InputSettings::default_two_player();
    players.player_mut(PlayerId::P2).expect("P2").unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::ArrowUp));
    players.player_mut(PlayerId::P2).expect("P2").bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyI));
    players.player_mut(PlayerId::P1).expect("P1").bind(GameAction::Custom(3), PlayerSource::Keyboard(KeyCode::ArrowUp));
    [PlayerId::P1, PlayerId::P2].map(|player| players.player(player).expect("a slot").clone()).to_vec()
}

#[test]
fn a_reset_to_a_games_defaults_survives_recovery_of_a_save_with_exchanged_keys() {
    let mut saved = InputSettings::from_players(game_defaults());
    saved.rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::Keyboard(KeyCode::Enter)).expect("swap");
    let baseline = InputSettings::default_two_player();
    let mut local = baseline.clone();
    local.reset_all_to(&game_defaults());

    let recovered = reconcile_recovered_input_checked(saved, &local, &baseline).settings;
    assert_eq!(recovered.prompt_label(PlayerId::P1, GameAction::Action1), "SPACE");
    assert_eq!(recovered.prompt_label(PlayerId::P2, GameAction::Action1), "ENTER");
    assert_eq!(recovered.prompt_label(PlayerId::P2, GameAction::MoveUp), "I");
    assert_eq!(recovered.prompt_label(PlayerId::P1, GameAction::Custom(3)), "UP");
}
