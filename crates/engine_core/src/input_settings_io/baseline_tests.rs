use input::{GameAction, GamepadButton, InputSettings, PlayerBindings, PlayerId, PlayerSource};
use winit::keyboard::KeyCode;

use crate::input_settings_io::reconcile::reconcile_recovered_input_checked;

#[test]
fn second_deferred_reset_preserves_first_reconstructed_order_and_class_rebind_keeps_whole_clear() {
    let baseline = InputSettings::default_two_player();

    // Two deferred resets (P1 and P3) with an intervening P1 Action1 = Q rebind:
    // retrying P3's reset must preserve P1's reconstructed order (P1 reset -> Action1 = Q).
    let mut fresh_p1 = input::default_player_template(0);
    let mut fresh_p2 = input::default_player_template(1);
    fresh_p1.unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::KeyW));
    fresh_p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::ArrowUp));
    fresh_p2.unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::ArrowUp));
    fresh_p2.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyW));
    let mut fresh_p3 = PlayerBindings::new();
    fresh_p3.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyJ));
    let mut fresh_p4 = PlayerBindings::new();
    fresh_p4.set_pad(Some(2));
    fresh_p4.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::A));
    let fresh_two_resets = InputSettings::from_players(vec![fresh_p1, fresh_p2, fresh_p3, fresh_p4]);

    let mut local_two_resets = InputSettings::default_two_player();
    local_two_resets.ensure_local_players(4);
    local_two_resets.reset_player_to_defaults(PlayerId::P1).expect("reset P1");
    local_two_resets
        .rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("P1 Action1 = Q");
    local_two_resets.reset_player_to_defaults(PlayerId(2)).expect("reset P3");
    local_two_resets
        .rebind_with_swap(PlayerId::P2, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyI))
        .expect("P2 frees W");
    local_two_resets.assign_pad_swap(PlayerId(3), Some(4)).expect("P4 frees pad 2");
    let out_two = reconcile_recovered_input_checked(fresh_two_resets, &local_two_resets, &baseline);
    assert!(out_two.rejected_pad_transfers.is_empty());
    assert!(
        out_two
            .settings
            .player(PlayerId::P1)
            .expect("P1")
            .bindings(GameAction::Action1)
            .contains(&PlayerSource::Keyboard(KeyCode::KeyQ)),
        "P1 Action1 = Q survives second deferred reset on P3"
    );

    // Clearing Action3 and binding RT, followed by rebinding Action3 to LB, must still
    // clear recovered keyboard Q even after the later pad rebind supersedes the pad class.
    let mut fresh_q_rt = InputSettings::default_two_player();
    if let Some(p1) = fresh_q_rt.player_mut(PlayerId::P1) {
        p1.unbind(GameAction::Action3, &PlayerSource::PadButton(GamepadButton::X));
        p1.bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ));
        p1.unbind(GameAction::Action4, &PlayerSource::PadButton(GamepadButton::Y));
        p1.bind(GameAction::Action4, PlayerSource::PadButton(GamepadButton::RightTrigger));
    }
    let mut local_clear_then_lb = InputSettings::default_two_player();
    if let Some(p1) = local_clear_then_lb.player_mut(PlayerId::P1) {
        p1.unbind(GameAction::Action3, &PlayerSource::PadButton(GamepadButton::X));
        p1.bind(GameAction::Action3, PlayerSource::PadButton(GamepadButton::RightTrigger));
    }
    local_clear_then_lb
        .rebind_with_swap(PlayerId::P1, GameAction::Action3, PlayerSource::PadButton(GamepadButton::LeftBumper))
        .expect("Action3 = LB");
    let out_lb = reconcile_recovered_input_checked(fresh_q_rt, &local_clear_then_lb, &baseline);
    assert!(out_lb.rejected_pad_transfers.is_empty());
    assert_eq!(
        out_lb.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::Action3),
        &[PlayerSource::PadButton(GamepadButton::LeftBumper)],
        "whole-action clear removes recovered Q while keeping LB"
    );

    // Swapping P1 onto materialized P3's pad 2 against a 2-player recovered file where
    // P1 has `pad: None` assigns unowned pad 2 to P1 without fabricating a blocking P3.
    let mut fresh_p1_nopad = input::default_player_template(0);
    fresh_p1_nopad.set_pad(None);
    let fresh_nopad_two = InputSettings::from_players(vec![fresh_p1_nopad, input::default_player_template(1)]);
    let mut local_swap_p3 = InputSettings::default_two_player();
    local_swap_p3.ensure_local_players(3);
    local_swap_p3.assign_pad_swap(PlayerId::P1, Some(2)).expect("swap P1 onto pad 2 locally");
    let out_nopad = reconcile_recovered_input_checked(fresh_nopad_two, &local_swap_p3, &baseline);
    assert!(out_nopad.rejected_pad_transfers.is_empty());
    assert_eq!(out_nopad.settings.pad_of(PlayerId::P1), Some(2), "P1 claims unowned pad 2");
    assert_eq!(out_nopad.settings.pad_of(PlayerId::P2), Some(1));
    assert_eq!(out_nopad.settings.persisted_player_count(), 2, "synthetic P3 does not leak into saved players");

    // Cross-action pruning of a deferred Action4 replacement (unbind Y + bind Q, then
    // rebind Action1 = Q) must NOT erase Action4's working recovered Y binding.
    let mut fresh_a3_q = InputSettings::default_two_player();
    fresh_a3_q
        .player_mut(PlayerId::P1)
        .expect("P1")
        .bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ));
    let mut local_pruned_rep = InputSettings::default_two_player();
    if let Some(p1) = local_pruned_rep.player_mut(PlayerId::P1) {
        p1.unbind(GameAction::Action4, &PlayerSource::PadButton(GamepadButton::Y));
        p1.bind(GameAction::Action4, PlayerSource::Keyboard(KeyCode::KeyQ));
    }
    local_pruned_rep
        .rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("Action1 = Q swaps Space to Action4 locally");
    let out_pruned = reconcile_recovered_input_checked(fresh_a3_q, &local_pruned_rep, &baseline);
    let p1_a4 = out_pruned.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::Action4);
    assert!(!p1_a4.is_empty(), "Action4 retains working binding instead of being erased");
    assert!(p1_a4.contains(&PlayerSource::PadButton(GamepadButton::Y)), "recovered Y preserved");

    // Interleaved bind(MoveUp, Q) -> assign_pad(P2, 3) -> unbind(MoveUp, W) executes atomically:
    // when Action3 owns Q (swappable), K swaps onto Action3; when blocked, K survives on MoveUp.
    let mut fresh_k_a3q = InputSettings::default_two_player();
    fresh_k_a3q.rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyK)).expect("K");
    fresh_k_a3q.player_mut(PlayerId::P1).expect("P1").bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ));
    let mut local_add_pad_unbind = InputSettings::default_two_player();
    local_add_pad_unbind.player_mut(PlayerId::P1).expect("P1").bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ));
    local_add_pad_unbind.assign_pad_swap(PlayerId::P2, Some(3)).expect("P2 pad 3");
    local_add_pad_unbind.player_mut(PlayerId::P1).expect("P1").unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::KeyW));
    let out_atomic_inter = reconcile_recovered_input_checked(fresh_k_a3q.clone(), &local_add_pad_unbind, &baseline);
    assert!(out_atomic_inter.rejected_pad_transfers.is_empty());
    assert!(out_atomic_inter.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveUp).contains(&PlayerSource::Keyboard(KeyCode::KeyQ)));
    assert!(out_atomic_inter.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::Action3).contains(&PlayerSource::Keyboard(KeyCode::KeyK)));
    let mut fresh_blocked_q = fresh_k_a3q;
    fresh_blocked_q.player_mut(PlayerId::P1).expect("P1").bind(GameAction::Menu, PlayerSource::Keyboard(KeyCode::KeyQ));
    let out_blocked_inter = reconcile_recovered_input_checked(fresh_blocked_q, &local_add_pad_unbind, &baseline);
    assert!(!out_blocked_inter.rejected_pad_transfers.is_empty());
    assert!(
        out_blocked_inter.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveUp).contains(&PlayerSource::Keyboard(KeyCode::KeyK)),
        "rejected replacement retains MoveUp = K"
    );

    // Interleaved bind(MoveUp, Q) -> rebind_with_swap(Action1, Q) -> unbind(MoveUp, W)
    // must NOT reorder the earlier Q addition past Action1's swap claim on Q.
    let fresh_defaults = InputSettings::default_two_player();
    let mut local_swap_order = InputSettings::default_two_player();
    local_swap_order
        .player_mut(PlayerId::P1)
        .expect("P1")
        .bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ));
    local_swap_order
        .rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("Action1 = Q swaps Space onto MoveUp");
    local_swap_order
        .player_mut(PlayerId::P1)
        .expect("P1")
        .unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::KeyW));
    let expected_move_up = local_swap_order
        .player(PlayerId::P1)
        .expect("P1")
        .bindings(GameAction::MoveUp)
        .to_vec();
    let expected_action1 = local_swap_order
        .player(PlayerId::P1)
        .expect("P1")
        .bindings(GameAction::Action1)
        .to_vec();
    let out_swap_order = reconcile_recovered_input_checked(fresh_defaults, &local_swap_order, &baseline);
    assert!(out_swap_order.rejected_pad_transfers.is_empty());
    assert_eq!(
        out_swap_order.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveUp),
        expected_move_up.as_slice(),
        "MoveUp retains swapped Space and drops W"
    );
    assert_eq!(
        out_swap_order.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::Action1),
        expected_action1.as_slice(),
        "Action1 keeps Q"
    );

    // Recovered MoveUp = K (with default MoveDown = S, and also with MoveDown = X):
    // bind(MoveUp, Q) -> rebind_with_swap(MoveDown, Q) -> unbind(MoveUp, W) must drop K
    // and retain only the swapped-in key on MoveUp.
    let mut local_swap_replace = InputSettings::default_two_player();
    local_swap_replace
        .player_mut(PlayerId::P1)
        .expect("P1")
        .bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ));
    local_swap_replace
        .rebind_with_swap(PlayerId::P1, GameAction::MoveDown, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("MoveDown = Q swaps S onto MoveUp");
    local_swap_replace
        .player_mut(PlayerId::P1)
        .expect("P1")
        .unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::KeyW));

    let mut fresh_k = InputSettings::default_two_player();
    fresh_k
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyK))
        .expect("disk MoveUp = K");
    let out_k = reconcile_recovered_input_checked(fresh_k.clone(), &local_swap_replace, &baseline);
    assert!(out_k.rejected_pad_transfers.is_empty());
    let p1_up_k = out_k.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveUp);
    assert!(p1_up_k.contains(&PlayerSource::Keyboard(KeyCode::KeyS)), "swapped S preserved");
    assert!(!p1_up_k.contains(&PlayerSource::Keyboard(KeyCode::KeyK)), "recovered K removed");

    let mut fresh_k_x = fresh_k;
    fresh_k_x
        .rebind_with_swap(PlayerId::P1, GameAction::MoveDown, PlayerSource::Keyboard(KeyCode::KeyX))
        .expect("disk MoveDown = X");
    let out_k_x = reconcile_recovered_input_checked(fresh_k_x, &local_swap_replace, &baseline);
    assert!(out_k_x.rejected_pad_transfers.is_empty());
    let p1_up_kx = out_k_x.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveUp);
    assert!(p1_up_kx.contains(&PlayerSource::Keyboard(KeyCode::KeyX)), "runtime-swapped X preserved");
    assert!(!p1_up_kx.contains(&PlayerSource::Keyboard(KeyCode::KeyK)), "recovered K removed");

    // Direct `bind` intentionally sharing Space between Action1 and Custom(1) survives recovery.
    let mut local_shared = InputSettings::default_two_player();
    local_shared
        .player_mut(PlayerId::P1)
        .expect("P1")
        .bind(GameAction::Custom(1), PlayerSource::Keyboard(KeyCode::Space));
    let out_shared =
        reconcile_recovered_input_checked(InputSettings::default_two_player(), &local_shared, &baseline);
    assert!(out_shared.rejected_pad_transfers.is_empty());
    let p1_shared = out_shared.settings.player(PlayerId::P1).expect("P1");
    assert!(p1_shared.bindings(GameAction::Custom(1)).contains(&PlayerSource::Keyboard(KeyCode::Space)));
    assert!(p1_shared.bindings(GameAction::Action1).contains(&PlayerSource::Keyboard(KeyCode::Space)));

    // Interleaved unchanged `assign_pad` calls across players stay bounded in the edit log.
    let mut local_loop = InputSettings::default_two_player();
    for _ in 0..500 {
        local_loop.assign_pad(PlayerId::P1, Some(0));
        local_loop.assign_pad(PlayerId::P2, Some(1));
    }
    assert_eq!(local_loop.collected_edit_ops().len(), 2, "interleaved idempotent assigns compact to 2 ops");
    let out_loop =
        reconcile_recovered_input_checked(InputSettings::default_two_player(), &local_loop, &baseline);
    assert!(out_loop.rejected_pad_transfers.is_empty());
    assert_eq!(out_loop.settings.pad_of(PlayerId::P1), Some(0));
    assert_eq!(out_loop.settings.pad_of(PlayerId::P2), Some(1));

    // Deferred P1 reset followed by P1 Action1 = Enter (swapping Space onto P2),
    // P2 Action1 unbind Space, and P2 MoveUp = I (freeing W): P2's unbind must
    // stay after P1's swap so Space is NOT resurrected on P2.
    let mut fresh_p1_up_arr = input::default_player_template(0);
    let mut fresh_p2_up_w = input::default_player_template(1);
    fresh_p1_up_arr.unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::KeyW));
    fresh_p1_up_arr.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::ArrowUp));
    fresh_p2_up_w.unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::ArrowUp));
    fresh_p2_up_w.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyW));
    let fresh_resurrect = InputSettings::from_players(vec![fresh_p1_up_arr, fresh_p2_up_w]);
    let mut local_resurrect = InputSettings::default_two_player();
    local_resurrect.reset_player_to_defaults(PlayerId::P1).expect("reset P1");
    local_resurrect
        .rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::Keyboard(KeyCode::Enter))
        .expect("P1 Action1 = Enter swaps Space onto P2");
    local_resurrect
        .player_mut(PlayerId::P2)
        .expect("P2")
        .unbind(GameAction::Action1, &PlayerSource::Keyboard(KeyCode::Space));
    local_resurrect
        .rebind_with_swap(PlayerId::P2, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyI))
        .expect("P2 MoveUp = I frees W");
    let out_resurrect =
        reconcile_recovered_input_checked(fresh_resurrect, &local_resurrect, &baseline);
    assert!(out_resurrect.rejected_pad_transfers.is_empty());
    assert!(
        !out_resurrect
            .settings
            .player(PlayerId::P2)
            .expect("P2")
            .bindings(GameAction::Action1)
            .contains(&PlayerSource::Keyboard(KeyCode::Space)),
        "Space removed from P2 after swap must not be resurrected by deferred reset retry"
    );

    // Chained pad exchange through newly materialized P3: P1 claims P3's default pad 2
    // (transferring pad 0 to P3), then P3 claims pad-only P2's pad 5 (transferring pad 0 to P2).
    let mut fresh_p2_pad_only = PlayerBindings::new();
    fresh_p2_pad_only.set_pad(Some(5));
    fresh_p2_pad_only.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::A));
    let fresh_chain =
        InputSettings::from_players(vec![input::default_player_template(0), fresh_p2_pad_only]);
    let mut local_chain = InputSettings::default_two_player();
    local_chain.ensure_local_players(3);
    local_chain.assign_pad_swap(PlayerId::P1, Some(2)).expect("P1 swaps pad 0 with P3 pad 2");
    local_chain.assign_pad_swap(PlayerId(2), Some(5)).expect("P3 claims pad 5");
    let out_chain = reconcile_recovered_input_checked(fresh_chain, &local_chain, &baseline);
    assert!(out_chain.rejected_pad_transfers.is_empty());
    assert_eq!(out_chain.settings.pad_of(PlayerId::P1), Some(2));
    assert_eq!(out_chain.settings.pad_of(PlayerId::P2), Some(0));
    assert_eq!(out_chain.settings.pad_of(PlayerId(2)), Some(5));

    // Confirming one binding (`rebind_with_swap(P1, Action1, Q)`) after a whole-slot
    // replacement (`Action1 = Q, pad = None`) must NOT supersede the replacement's removals
    // and clear P1's pad while leaving old movement / pad-only bindings behind.
    let mut fresh_p2_q = InputSettings::default_two_player();
    fresh_p2_q
        .rebind_with_swap(PlayerId::P2, GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("disk P2 Action1 = Q");
    let mut local_replace_confirm = InputSettings::default_two_player();
    let mut custom_q_only = PlayerBindings::new();
    custom_q_only.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ));
    *local_replace_confirm.player_mut(PlayerId::P1).expect("P1") = custom_q_only;
    local_replace_confirm
        .rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("confirm P1 Action1 = Q");
    let out_replace_confirm =
        reconcile_recovered_input_checked(fresh_p2_q, &local_replace_confirm, &baseline);
    assert!(
        !out_replace_confirm.rejected_pad_transfers.is_empty(),
        "conflicting whole-slot replacement is reported instead of silently stripping pad"
    );
    assert_eq!(
        out_replace_confirm.settings.pad_of(PlayerId::P1),
        Some(0),
        "P1 retains its pad when whole-slot replacement fails so recovered pad-only actions stay usable"
    );

    // Interleaved unbind(Action1, Space) -> assign_pad(P1, ...) -> bind(Action1, KeyQ)
    // stays atomic across both unchanged and changed pad assignments: when P2 owns Q on
    // Action3 (swappable), K swaps to P2; when Q is blocked on Menu, K survives on P1.
    for pad_target in [Some(0), Some(2)] {
        let mut fresh_p1k_p2q = InputSettings::default_two_player();
        fresh_p1k_p2q
            .rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyK))
            .expect("P1 Action1 = K");
        fresh_p1k_p2q
            .player_mut(PlayerId::P2)
            .expect("P2")
            .bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ));

        let mut local_pad_inter = InputSettings::default_two_player();
        local_pad_inter
            .player_mut(PlayerId::P1)
            .expect("P1")
            .unbind(GameAction::Action1, &PlayerSource::Keyboard(KeyCode::Space));
        local_pad_inter.assign_pad(PlayerId::P1, pad_target);
        local_pad_inter
            .player_mut(PlayerId::P1)
            .expect("P1")
            .bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ));

        let out_swapped =
            reconcile_recovered_input_checked(fresh_p1k_p2q.clone(), &local_pad_inter, &baseline);
        assert!(out_swapped.rejected_pad_transfers.is_empty());
        assert!(
            out_swapped
                .settings
                .player(PlayerId::P1)
                .expect("P1")
                .bindings(GameAction::Action1)
                .contains(&PlayerSource::Keyboard(KeyCode::KeyQ))
        );
        assert!(
            out_swapped
                .settings
                .player(PlayerId::P2)
                .expect("P2")
                .bindings(GameAction::Action3)
                .contains(&PlayerSource::Keyboard(KeyCode::KeyK))
        );

        let mut fresh_blocked = fresh_p1k_p2q;
        fresh_blocked
            .player_mut(PlayerId::P2)
            .expect("P2")
            .bind(GameAction::Menu, PlayerSource::Keyboard(KeyCode::KeyQ));
        let out_blocked = reconcile_recovered_input_checked(fresh_blocked, &local_pad_inter, &baseline);
        assert!(!out_blocked.rejected_pad_transfers.is_empty());
        assert!(
            out_blocked
                .settings
                .player(PlayerId::P1)
                .expect("P1")
                .bindings(GameAction::Action1)
                .contains(&PlayerSource::Keyboard(KeyCode::KeyK)),
            "rejected replacement across pad {:?} preserves working KeyK",
            pad_target
        );
    }

    // Deferred P1 reset followed by P2 rebinding MoveUp = W (a no-op on recovered disk
    // where P2 already owns W) and adding I to P2 MoveUp must NOT let the retried reset
    // run after P2's W claim and overwrite P2's W / P1's ArrowUp.
    let mut fresh_p1_arr = input::default_player_template(0);
    let mut fresh_p2_w = input::default_player_template(1);
    fresh_p1_arr.unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::KeyW));
    fresh_p1_arr.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::ArrowUp));
    fresh_p2_w.unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::ArrowUp));
    fresh_p2_w.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyW));
    let fresh_noop_claim = InputSettings::from_players(vec![fresh_p1_arr, fresh_p2_w]);
    let mut local_noop_claim = InputSettings::default_two_player();
    local_noop_claim.reset_player_to_defaults(PlayerId::P1).expect("reset P1");
    local_noop_claim
        .rebind_with_swap(PlayerId::P2, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyW))
        .expect("P2 MoveUp = W swaps ArrowUp onto P1");
    local_noop_claim
        .player_mut(PlayerId::P2)
        .expect("P2")
        .bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyI));
    let out_noop_claim =
        reconcile_recovered_input_checked(fresh_noop_claim, &local_noop_claim, &baseline);
    assert!(
        out_noop_claim
            .settings
            .player(PlayerId::P1)
            .expect("P1")
            .bindings(GameAction::MoveUp)
            .contains(&PlayerSource::Keyboard(KeyCode::ArrowUp)),
        "P1 retains ArrowUp"
    );
    let p2_up = out_noop_claim
        .settings
        .player(PlayerId::P2)
        .expect("P2")
        .bindings(GameAction::MoveUp);
    assert!(p2_up.contains(&PlayerSource::Keyboard(KeyCode::KeyW)), "P2 retains W");
    assert!(p2_up.contains(&PlayerSource::Keyboard(KeyCode::KeyI)), "P2 retains added I");

    // Newly materialized P3 with an explicit pad assignment (`ensure_players(3)` +
    // `assign_pad(P3, Some(2))`) before bindings are configured must NOT be discarded
    // after transferring pad 2 away from P2.
    let mut fresh_p2_pad2 = InputSettings::default_two_player();
    fresh_p2_pad2.assign_pad(PlayerId::P2, Some(2));
    // Give P2 keyboard bindings on all pad-only default actions so clearing P2's pad is legal.
    if let Some(p2) = fresh_p2_pad2.player_mut(PlayerId::P2) {
        p2.bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyN));
        p2.bind(GameAction::Action4, PlayerSource::Keyboard(KeyCode::KeyM));
        p2.bind(GameAction::Select, PlayerSource::Keyboard(KeyCode::KeyB));
    }
    let mut local_pad_before_bind = InputSettings::default_two_player();
    local_pad_before_bind.ensure_players(3);
    local_pad_before_bind.assign_pad(PlayerId(2), Some(2));
    let out_pad_before_bind =
        reconcile_recovered_input_checked(fresh_p2_pad2, &local_pad_before_bind, &baseline);
    assert!(out_pad_before_bind.rejected_pad_transfers.is_empty());
    assert_eq!(out_pad_before_bind.settings.pad_of(PlayerId(2)), Some(2), "P3 keeps explicit pad 2");
    assert_eq!(out_pad_before_bind.settings.pad_of(PlayerId::P2), None);

    // Unbind Action3 X -> rebind Action3 Q -> bind Action3 Y -> unbind Action4 Y
    // (where Action4 started as [Y, RT]) must NOT prematurely restore future Y during
    // the first unbind and swap displaced X onto Action4.
    let mut base_xy_rt = InputSettings::default_two_player();
    base_xy_rt
        .player_mut(PlayerId::P1)
        .expect("P1")
        .bind(GameAction::Action4, PlayerSource::PadButton(GamepadButton::RightTrigger));
    let fresh_xy_rt = InputSettings::from_players(
        (0..base_xy_rt.player_count())
            .map(|idx| base_xy_rt.player(PlayerId(idx as u8)).expect("slot").clone())
            .collect(),
    );
    let mut local_xy_rt = fresh_xy_rt.clone();
    local_xy_rt
        .player_mut(PlayerId::P1)
        .expect("P1")
        .unbind(GameAction::Action3, &PlayerSource::PadButton(GamepadButton::X));
    local_xy_rt
        .rebind_with_swap(PlayerId::P1, GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("Action3 = Q");
    local_xy_rt
        .player_mut(PlayerId::P1)
        .expect("P1")
        .bind(GameAction::Action3, PlayerSource::PadButton(GamepadButton::Y));
    local_xy_rt
        .player_mut(PlayerId::P1)
        .expect("P1")
        .unbind(GameAction::Action4, &PlayerSource::PadButton(GamepadButton::Y));
    let out_xy_rt = reconcile_recovered_input_checked(fresh_xy_rt.clone(), &local_xy_rt, &fresh_xy_rt);
    assert!(out_xy_rt.rejected_pad_transfers.is_empty());
    let p1_a4_final = out_xy_rt.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::Action4);
    assert_eq!(
        p1_a4_final,
        &[PlayerSource::PadButton(GamepadButton::RightTrigger)],
        "Action4 keeps only RT without unintended X swap"
    );

    // Whole-settings replacement via `from_players` that reverses MoveUp from [W, Q] to [Q, W]
    // followed by rebinding MoveUp to S must preserve Q's priority so Q swaps onto MoveDown.
    let mut p1_wq = input::default_player_template(0);
    p1_wq.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ));
    let base_wq = InputSettings::from_players(vec![p1_wq, input::default_player_template(1)]);
    let mut p1_qw = input::default_player_template(0);
    p1_qw.unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::KeyW));
    p1_qw.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ));
    p1_qw.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyW));
    let mut local_reordered = InputSettings::from_players(vec![p1_qw, input::default_player_template(1)]);
    local_reordered.mark_dirty();
    local_reordered
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyS))
        .expect("MoveUp = S swaps leading Q onto MoveDown");
    let out_reordered = reconcile_recovered_input_checked(base_wq.clone(), &local_reordered, &base_wq);
    assert!(out_reordered.rejected_pad_transfers.is_empty());
    let p1_down_reordered = out_reordered
        .settings
        .player(PlayerId::P1)
        .expect("P1")
        .bindings(GameAction::MoveDown);
    assert!(
        p1_down_reordered.contains(&PlayerSource::Keyboard(KeyCode::KeyQ)),
        "reordered MoveUp [Q, W] swaps Q onto MoveDown on recovery"
    );
    assert!(
        !p1_down_reordered.contains(&PlayerSource::Keyboard(KeyCode::KeyW)),
        "W is not swapped onto MoveDown when Q was first"
    );

    // Adding an alternate pad button (`PadButton(RightTrigger)`) to P1's mixed
    // keyboard+mouse+pad Action1 must NOT classify Action1 as pad-only and steal
    // P2's saved pad 0 when recovered storage has P1 on `pad: None` and P2 on pad 0.
    let mut fresh_p1_none_p2_pad0 = InputSettings::default_two_player();
    if let Some(p2) = fresh_p1_none_p2_pad0.player_mut(PlayerId::P2) {
        p2.bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyN));
        p2.bind(GameAction::Action4, PlayerSource::Keyboard(KeyCode::KeyM));
        p2.bind(GameAction::Select, PlayerSource::Keyboard(KeyCode::KeyB));
    }
    fresh_p1_none_p2_pad0.assign_pad(PlayerId::P1, None);
    fresh_p1_none_p2_pad0.assign_pad(PlayerId::P2, Some(0));
    let mut local_add_rt = InputSettings::default_two_player();
    local_add_rt
        .player_mut(PlayerId::P1)
        .expect("P1")
        .bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::RightTrigger));
    let out_add_rt =
        reconcile_recovered_input_checked(fresh_p1_none_p2_pad0, &local_add_rt, &baseline);
    assert!(out_add_rt.rejected_pad_transfers.is_empty());
    assert_eq!(out_add_rt.settings.pad_of(PlayerId::P1), None, "P1 keeps saved pad: None");
    assert_eq!(out_add_rt.settings.pad_of(PlayerId::P2), Some(0), "P2 keeps saved pad 0");
    assert!(
        out_add_rt
            .settings
            .player(PlayerId::P1)
            .expect("P1")
            .bindings(GameAction::Action1)
            .contains(&PlayerSource::PadButton(GamepadButton::RightTrigger)),
        "alternate RT binding is still added to P1 Action1"
    );

    // Same for `rebind_with_swap(P1, Action1, PadButton(RightTrigger))` on a mixed
    // keyboard+mouse+pad action: must NOT steal P2's saved pad 0.
    let mut local_rebind_rt = InputSettings::default_two_player();
    local_rebind_rt
        .rebind_with_swap(
            PlayerId::P1,
            GameAction::Action1,
            PlayerSource::PadButton(GamepadButton::RightTrigger),
        )
        .expect("rebind P1 Action1 pad button to RT");
    let mut fresh_p1_none_p2_pad0_b = InputSettings::default_two_player();
    if let Some(p2) = fresh_p1_none_p2_pad0_b.player_mut(PlayerId::P2) {
        p2.bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyN));
        p2.bind(GameAction::Action4, PlayerSource::Keyboard(KeyCode::KeyM));
        p2.bind(GameAction::Select, PlayerSource::Keyboard(KeyCode::KeyB));
    }
    fresh_p1_none_p2_pad0_b.assign_pad(PlayerId::P1, None);
    fresh_p1_none_p2_pad0_b.assign_pad(PlayerId::P2, Some(0));
    let out_rebind_rt =
        reconcile_recovered_input_checked(fresh_p1_none_p2_pad0_b, &local_rebind_rt, &baseline);
    assert!(out_rebind_rt.rejected_pad_transfers.is_empty());
    assert_eq!(out_rebind_rt.settings.pad_of(PlayerId::P1), None, "P1 keeps saved pad: None");
    assert_eq!(out_rebind_rt.settings.pad_of(PlayerId::P2), Some(0), "P2 keeps saved pad 0");

    // Unbinding W then re-binding W on MoveUp ([W, Q] -> [Q, W]) followed by
    // `rebind_with_swap(MoveUp, S)` must preserve the reordering so Q swaps onto MoveDown.
    let mut local_readd_w = base_wq.clone();
    local_readd_w
        .player_mut(PlayerId::P1)
        .expect("P1")
        .unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::KeyW));
    local_readd_w
        .player_mut(PlayerId::P1)
        .expect("P1")
        .bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyW));
    local_readd_w
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyS))
        .expect("MoveUp = S swaps Q onto MoveDown");
    let out_readd_w = reconcile_recovered_input_checked(base_wq.clone(), &local_readd_w, &base_wq);
    assert!(out_readd_w.rejected_pad_transfers.is_empty());
    let p1_down_readd = out_readd_w
        .settings
        .player(PlayerId::P1)
        .expect("P1")
        .bindings(GameAction::MoveDown);
    assert!(p1_down_readd.contains(&PlayerSource::Keyboard(KeyCode::KeyQ)), "Q swaps onto MoveDown");
    assert!(!p1_down_readd.contains(&PlayerSource::Keyboard(KeyCode::KeyW)), "W not swapped onto MoveDown");

    // Edit -> clone restoration (`*player_mut(P1) = original`) where P1 and P2 intentionally
    // share their sole Action1 binding (`Q`) in the former file must preserve both players' `Q`.
    let dir = std::env::temp_dir().join(format!("insiculous_shared_clone_restore_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let former_shared = dir.join("former_shared.json");
    let primary_shared = dir.join("primary_shared.json");
    std::fs::write(&former_shared, r#"{"version":2,"players":[{"pad":null,"bindings":[{"action":"Action1","sources":[{"Keyboard":"KeyQ"}]}]},{"pad":null,"bindings":[{"action":"Action1","sources":[{"Keyboard":"KeyQ"}]}]}]}"#).expect("write former");
    let (mut shared_local, _) = crate::input_settings_io::load_with_former_and_status(&primary_shared, &former_shared);
    let shared_base = shared_local.clone();
    let original_p1 = shared_local.player(PlayerId::P1).expect("P1").clone();
    if let Some(p1) = shared_local.player_mut(PlayerId::P1) {
        p1.unbind(GameAction::Action1, &PlayerSource::Keyboard(KeyCode::KeyQ));
        p1.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyR));
    }
    *shared_local.player_mut(PlayerId::P1).expect("P1") = original_p1;
    let (rec_shared, _) = crate::input_settings_io::recover_and_save_input(&primary_shared, Some(&former_shared), &shared_local, &shared_base, true, false, None).expect("recover shared clone restore");
    assert_eq!(rec_shared.player(PlayerId::P1).expect("P1").bindings(GameAction::Action1), &[PlayerSource::Keyboard(KeyCode::KeyQ)]);
    assert_eq!(rec_shared.player(PlayerId::P2).expect("P2").bindings(GameAction::Action1), &[PlayerSource::Keyboard(KeyCode::KeyQ)]);
    let reload_shared = crate::input_settings_io::load_or_create(&primary_shared);
    assert_eq!(reload_shared.player(PlayerId::P1).expect("P1").bindings(GameAction::Action1), &[PlayerSource::Keyboard(KeyCode::KeyQ)]);
    assert_eq!(reload_shared.player(PlayerId::P2).expect("P2").bindings(GameAction::Action1), &[PlayerSource::Keyboard(KeyCode::KeyQ)]);
    let _ = std::fs::remove_dir_all(&dir);
}
