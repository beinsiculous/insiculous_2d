use input::prelude::{KeyCode, MouseButton};
use input::{GameAction, GamepadButton, InputSettings, PlayerBindings, PlayerId, PlayerSource};

use super::reconcile::reconcile_recovered_input_checked;

#[test]
fn rejected_capture_rolls_back_passive_swap_side_effects_and_collision_suppression_preserves_disk_keys() {
    let baseline = InputSettings::default_two_player();

    // Capturing B on pad 1 for Action1 locally swaps A onto Action2.
    // When disk P1 has pad 0, Action1 keyboard/mouse-only, Action2=B, Action3=A,
    // rejecting the capture must NOT commit Action2=A or swap B onto Action3.
    let mut fresh_p1 = PlayerBindings::new();
    fresh_p1.set_pad(Some(0));
    fresh_p1.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::Space));
    fresh_p1.bind(GameAction::Action1, PlayerSource::Mouse(MouseButton::Left));
    fresh_p1.bind(GameAction::Action2, PlayerSource::PadButton(GamepadButton::B));
    fresh_p1.bind(GameAction::Action3, PlayerSource::PadButton(GamepadButton::A));
    let fresh_swap_side_effect = InputSettings::from_players(vec![
        fresh_p1,
        input::default_player_template(1),
    ]);

    let mut local_capture = InputSettings::default_two_player();
    local_capture
        .assign_pad_and_rebind(
            PlayerId::P1,
            1,
            GameAction::Action1,
            PlayerSource::PadButton(GamepadButton::B),
        )
        .expect("fallback capture swaps A onto Action2");

    let outcome = reconcile_recovered_input_checked(fresh_swap_side_effect, &local_capture, &baseline);
    assert!(!outcome.rejected_pad_transfers.is_empty());
    assert_eq!(outcome.settings.pad_of(PlayerId::P1), Some(0));
    assert_eq!(outcome.settings.pad_of(PlayerId::P2), Some(1));
    let p1 = outcome.settings.player(PlayerId::P1).expect("P1");
    assert_eq!(
        p1.bindings(GameAction::Action2),
        &[PlayerSource::PadButton(GamepadButton::B)],
        "Action2 must remain B when capture is rejected"
    );
    assert_eq!(
        p1.bindings(GameAction::Action3),
        &[PlayerSource::PadButton(GamepadButton::A)],
        "Action3 must remain A when capture is rejected"
    );

    // Materialized P2 whose ArrowUp was collision-suppressed against single-player P1
    // must NOT delete P2's recovered MoveUp = KeyI when only P2 Action1 is edited.
    let mut p1_arrows = PlayerBindings::new();
    p1_arrows.set_pad(Some(0));
    p1_arrows.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::ArrowUp));
    p1_arrows.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::Space));
    let single_baseline = InputSettings::from_players(vec![p1_arrows.clone()]);

    let mut local_with_suppressed_p2 = single_baseline.clone();
    local_with_suppressed_p2.ensure_local_players(2);
    local_with_suppressed_p2
        .rebind_with_swap(PlayerId::P2, GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("edit only P2 Action1");

    let mut fresh_p2_key_i = input::default_player_template(1);
    fresh_p2_key_i.unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::ArrowUp));
    fresh_p2_key_i.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyI));
    let fresh_primary = InputSettings::from_players(vec![p1_arrows, fresh_p2_key_i]);

    let preserved = reconcile_recovered_input_checked(
        fresh_primary,
        &local_with_suppressed_p2,
        &single_baseline,
    );
    assert!(preserved.rejected_pad_transfers.is_empty());
    let p2 = preserved.settings.player(PlayerId::P2).expect("P2");
    assert!(
        p2.bindings(GameAction::MoveUp).contains(&PlayerSource::Keyboard(KeyCode::KeyI)),
        "collision-suppressed ArrowUp must not delete recovered MoveUp = KeyI"
    );
    assert!(
        p2.bindings(GameAction::Action1).contains(&PlayerSource::Keyboard(KeyCode::KeyQ)),
        "explicit P2 Action1 = KeyQ edit survives"
    );

    // Chained rebinds: MoveUp = KeyS (swaps W -> MoveDown), then MoveUp = KeyQ.
    // Replaying against default disk reproduces MoveUp = Q and MoveDown = W exactly.
    let mut local_chained = InputSettings::default_two_player();
    local_chained
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyS))
        .expect("MoveUp = S swaps W onto MoveDown");
    local_chained
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("MoveUp = Q leaves MoveDown = W");
    let chained = reconcile_recovered_input_checked(
        InputSettings::default_two_player(),
        &local_chained,
        &baseline,
    );
    assert!(chained.rejected_pad_transfers.is_empty());
    let p1_chained = chained.settings.player(PlayerId::P1).expect("P1");
    assert!(p1_chained.bindings(GameAction::MoveUp).contains(&PlayerSource::Keyboard(KeyCode::KeyQ)));
    assert!(p1_chained.bindings(GameAction::MoveDown).contains(&PlayerSource::Keyboard(KeyCode::KeyW)));
    assert!(!p1_chained.bindings(GameAction::MoveDown).contains(&PlayerSource::Keyboard(KeyCode::KeyS)));

    // Rejected pad capture (pad 0 locked to P2) does NOT discard an independent
    // keyboard edit (Action1 = KeyQ) committed on the same action.
    let mut fresh_p1_kb = PlayerBindings::new();
    fresh_p1_kb.set_pad(None);
    fresh_p1_kb.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::Space));
    let mut fresh_p2_pad0_only = PlayerBindings::new();
    fresh_p2_pad0_only.set_pad(Some(0));
    fresh_p2_pad0_only.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::A));
    let mut local_kb_then_rejected_capture = InputSettings::default_two_player();
    local_kb_then_rejected_capture
        .rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("rebind Action1 keyboard to Q");
    local_kb_then_rejected_capture
        .assign_pad_and_rebind(PlayerId::P1, 0, GameAction::Action1, PlayerSource::PadButton(GamepadButton::A))
        .expect("capture default pad 0 / A on fallback");
    let mixed = reconcile_recovered_input_checked(
        InputSettings::from_players(vec![fresh_p1_kb, fresh_p2_pad0_only]),
        &local_kb_then_rejected_capture,
        &baseline,
    );
    assert!(!mixed.rejected_pad_transfers.is_empty());
    assert_eq!(mixed.settings.pad_of(PlayerId::P1), None);
    assert_eq!(mixed.settings.pad_of(PlayerId::P2), Some(0));
    assert!(
        mixed
            .settings
            .player(PlayerId::P1)
            .expect("P1")
            .bindings(GameAction::Action1)
            .contains(&PlayerSource::Keyboard(KeyCode::KeyQ)),
        "independent keyboard Q edit survives even when pad 0 capture is rejected"
    );

    // Retrying an earlier capture after a later pad selection preserves the later pad selection.
    let mut fresh_p1_kb_for_pad2 = PlayerBindings::new();
    fresh_p1_kb_for_pad2.set_pad(None);
    fresh_p1_kb_for_pad2.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::Space));
    let mut fresh_p2_locked0 = PlayerBindings::new();
    fresh_p2_locked0.set_pad(Some(0));
    fresh_p2_locked0.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::A));
    let mut local_capture_then_pad2 = InputSettings::default_two_player();
    local_capture_then_pad2
        .assign_pad_and_rebind(PlayerId::P1, 0, GameAction::Action1, PlayerSource::PadButton(GamepadButton::A))
        .expect("capture pad 0 / A");
    local_capture_then_pad2
        .assign_pad_swap(PlayerId::P1, Some(2))
        .expect("then select pad 2 for P1");
    let kept_pad2 = reconcile_recovered_input_checked(
        InputSettings::from_players(vec![fresh_p1_kb_for_pad2, fresh_p2_locked0]),
        &local_capture_then_pad2,
        &baseline,
    );
    assert!(kept_pad2.rejected_pad_transfers.is_empty());
    assert_eq!(kept_pad2.settings.pad_of(PlayerId::P1), Some(2), "later pad 2 selection preserved");
    assert_eq!(kept_pad2.settings.pad_of(PlayerId::P2), Some(0), "P2 keeps pad 0");
    assert!(kept_pad2.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::Action1).contains(&PlayerSource::PadButton(GamepadButton::A)));

    // Direct pad-only addition on a pad-less recovered player atomically claims the available pad.
    let mut fresh_kb_only = PlayerBindings::new();
    fresh_kb_only.set_pad(None);
    fresh_kb_only.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::Space));
    let mut local_direct_rt = InputSettings::default_two_player();
    if let Some(p1) = local_direct_rt.player_mut(PlayerId::P1) {
        p1.bind(GameAction::Action3, PlayerSource::PadButton(GamepadButton::RightTrigger));
    }
    let direct_rt = reconcile_recovered_input_checked(
        InputSettings::from_players(vec![fresh_kb_only, input::default_player_template(1)]),
        &local_direct_rt,
        &baseline,
    );
    assert!(direct_rt.rejected_pad_transfers.is_empty());
    assert_eq!(direct_rt.settings.pad_of(PlayerId::P1), Some(0));
    assert!(direct_rt.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::Action3).contains(&PlayerSource::PadButton(GamepadButton::RightTrigger)));

    // Interleaved direct replacements across MoveUp and MoveDown replace saved K and J cleanly.
    let mut fresh_kj = InputSettings::default_two_player();
    fresh_kj
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyK))
        .expect("saved MoveUp = K");
    fresh_kj
        .rebind_with_swap(PlayerId::P1, GameAction::MoveDown, PlayerSource::Keyboard(KeyCode::KeyJ))
        .expect("saved MoveDown = J");
    let mut local_interleaved = InputSettings::default_two_player();
    if let Some(p1) = local_interleaved.player_mut(PlayerId::P1) {
        p1.unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::KeyW));
        p1.unbind(GameAction::MoveDown, &PlayerSource::Keyboard(KeyCode::KeyS));
        p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyE));
        p1.bind(GameAction::MoveDown, PlayerSource::Keyboard(KeyCode::KeyQ));
    }
    let interleaved = reconcile_recovered_input_checked(fresh_kj, &local_interleaved, &baseline);
    assert!(interleaved.rejected_pad_transfers.is_empty());
    let p1_inter = interleaved.settings.player(PlayerId::P1).expect("P1");
    assert!(p1_inter.bindings(GameAction::MoveUp).contains(&PlayerSource::Keyboard(KeyCode::KeyE)));
    assert!(!p1_inter.bindings(GameAction::MoveUp).contains(&PlayerSource::Keyboard(KeyCode::KeyK)));
    assert!(p1_inter.bindings(GameAction::MoveDown).contains(&PlayerSource::Keyboard(KeyCode::KeyQ)));
    assert!(!p1_inter.bindings(GameAction::MoveDown).contains(&PlayerSource::Keyboard(KeyCode::KeyJ)));

    // Earlier AssignPad(P1, Some(0)) that failed must NOT overwrite a later committed
    // AssignPadAndRebind(P1, 2, Action1, A) on retry.
    let mut fresh_p1_no_pad = PlayerBindings::new();
    fresh_p1_no_pad.set_pad(None);
    fresh_p1_no_pad.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::Space));
    let mut fresh_p2_pad0 = PlayerBindings::new();
    fresh_p2_pad0.set_pad(Some(0));
    fresh_p2_pad0.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::A));
    let mut local_pad0_then_cap2 = InputSettings::default_two_player();
    local_pad0_then_cap2.assign_pad_swap(PlayerId::P1, Some(0)).expect("select pad 0");
    local_pad0_then_cap2
        .assign_pad_and_rebind(PlayerId::P1, 2, GameAction::Action1, PlayerSource::PadButton(GamepadButton::A))
        .expect("then capture pad 2 / A");
    let kept_cap2 = reconcile_recovered_input_checked(
        InputSettings::from_players(vec![fresh_p1_no_pad, fresh_p2_pad0]),
        &local_pad0_then_cap2,
        &baseline,
    );
    assert!(kept_cap2.rejected_pad_transfers.is_empty());
    assert_eq!(kept_cap2.settings.pad_of(PlayerId::P1), Some(2), "later capture pad 2 preserved");
    assert_eq!(kept_cap2.settings.pad_of(PlayerId::P2), Some(0), "P2 retains pad 0");

    // Later Rebind(P1, Action1, RT) supersedes only the binding of an earlier failed
    // AssignPadAndRebind(P1, 0, Action1, A), preserving its pad 0 claim over recovered pad 5.
    let mut fresh_p1_pad5 = PlayerBindings::new();
    fresh_p1_pad5.set_pad(Some(5));
    fresh_p1_pad5.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::Space));
    fresh_p1_pad5.bind(GameAction::Action2, PlayerSource::PadButton(GamepadButton::A));
    let mut local_cap0_then_rt = InputSettings::default_two_player();
    local_cap0_then_rt
        .assign_pad_and_rebind(PlayerId::P1, 0, GameAction::Action1, PlayerSource::PadButton(GamepadButton::A))
        .expect("capture pad 0 / A");
    local_cap0_then_rt
        .rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::PadButton(GamepadButton::RightTrigger))
        .expect("then rebind Action1 to RT");
    let kept_pad0_rt = reconcile_recovered_input_checked(
        InputSettings::from_players(vec![fresh_p1_pad5, input::default_player_template(1)]),
        &local_cap0_then_rt,
        &baseline,
    );
    assert!(kept_pad0_rt.rejected_pad_transfers.is_empty());
    assert_eq!(kept_pad0_rt.settings.pad_of(PlayerId::P1), Some(0), "explicit pad 0 claim preserved");
    assert!(
        kept_pad0_rt
            .settings
            .player(PlayerId::P1)
            .expect("P1")
            .bindings(GameAction::Action1)
            .contains(&PlayerSource::PadButton(GamepadButton::RightTrigger))
    );

    // Deferred ResetPlayer(P1) unblocked by a later P2 rebind preserves P1's post-reset Action1 = Q.
    let mut fresh_swapped_w = InputSettings::default_two_player();
    fresh_swapped_w
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::ArrowUp))
        .expect("saved P1 MoveUp = ArrowUp, P2 MoveUp = W");
    let mut local_reset_then_edits = InputSettings::default_two_player();
    local_reset_then_edits.reset_player_to_defaults(PlayerId::P1).expect("reset P1");
    local_reset_then_edits
        .rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("rebind P1 Action1 = Q");
    local_reset_then_edits
        .rebind_with_swap(PlayerId::P2, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyI))
        .expect("rebind P2 MoveUp = I (frees W)");
    let reset_preserved_q = reconcile_recovered_input_checked(
        fresh_swapped_w,
        &local_reset_then_edits,
        &baseline,
    );
    assert!(reset_preserved_q.rejected_pad_transfers.is_empty());
    let p1_reset_q = reset_preserved_q.settings.player(PlayerId::P1).expect("P1");
    assert!(p1_reset_q.bindings(GameAction::MoveUp).contains(&PlayerSource::Keyboard(KeyCode::KeyW)));
    assert!(
        p1_reset_q.bindings(GameAction::Action1).contains(&PlayerSource::Keyboard(KeyCode::KeyQ)),
        "post-reset Action1 = Q must survive when deferred ResetPlayer retries"
    );

    // Interleaved direct set_pad edits across P2 and P1 replay in global chronological order.
    let mut local_interleaved_pads = InputSettings::default_two_player();
    if let Some(p2) = local_interleaved_pads.player_mut(PlayerId::P2) {
        p2.set_pad(Some(2));
        p2.set_pad(Some(3));
    }
    if let Some(p1) = local_interleaved_pads.player_mut(PlayerId::P1) {
        p1.set_pad(Some(2));
    }
    if let Some(p2) = local_interleaved_pads.player_mut(PlayerId::P2) {
        p2.set_pad(Some(0));
    }
    let chrono_pads = reconcile_recovered_input_checked(
        InputSettings::default_two_player(),
        &local_interleaved_pads,
        &baseline,
    );
    assert!(chrono_pads.rejected_pad_transfers.is_empty());
    assert_eq!(chrono_pads.settings.pad_of(PlayerId::P1), Some(2), "P1 gets pad 2 in chronological order");
    assert_eq!(chrono_pads.settings.pad_of(PlayerId::P2), Some(0), "P2 gets pad 0 in chronological order");

    // Deferred direct bind(MoveUp, Q) superseded by later Rebind(MoveUp, E) does not resurrect Q.
    let mut fresh_a3_q = InputSettings::default_two_player();
    fresh_a3_q
        .rebind_with_swap(PlayerId::P1, GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("saved Action3 = Q");
    let mut local_superseded_direct = InputSettings::default_two_player();
    if let Some(p1) = local_superseded_direct.player_mut(PlayerId::P1) {
        p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ));
    }
    local_superseded_direct
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyE))
        .expect("rebind MoveUp to E");
    local_superseded_direct
        .rebind_with_swap(PlayerId::P1, GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyR))
        .expect("rebind Action3 to R");
    let no_resurrect = reconcile_recovered_input_checked(fresh_a3_q, &local_superseded_direct, &baseline);
    assert!(no_resurrect.rejected_pad_transfers.is_empty());
    let move_up_nr = no_resurrect.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveUp);
    assert!(move_up_nr.contains(&PlayerSource::Keyboard(KeyCode::KeyE)));
    assert!(!move_up_nr.contains(&PlayerSource::Keyboard(KeyCode::KeyQ)), "superseded Q must not resurrect");

    // Deferred ResetPlayer(P1) does NOT silently clobber a later cross-player swap onto P1.
    let mut fresh_cross_swap = InputSettings::default_two_player();
    fresh_cross_swap
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::ArrowUp))
        .expect("saved P1 MoveUp = ArrowUp, P2 MoveUp = W");
    let mut local_cross_swap = InputSettings::default_two_player();
    local_cross_swap.reset_player_to_defaults(PlayerId::P1).expect("reset P1");
    local_cross_swap
        .rebind_with_swap(PlayerId::P2, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::Space))
        .expect("P2 takes Space");
    local_cross_swap
        .rebind_with_swap(PlayerId::P2, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyI))
        .expect("P2 takes I");
    let safe_cross = reconcile_recovered_input_checked(fresh_cross_swap, &local_cross_swap, &baseline);
    assert!(!safe_cross.rejected_pad_transfers.is_empty(), "conflicting out-of-order reset is rejected");
    assert!(
        !safe_cross
            .settings
            .player(PlayerId::P1)
            .expect("P1")
            .bindings(GameAction::Action1)
            .contains(&PlayerSource::Keyboard(KeyCode::Space)),
        "P1 Action1 keeps the committed cross-player swap instead of silently reverting to Space"
    );

    // Later explicit pad 0 claim by P2 protects P2's pad 0 against an earlier failed P1 claim.
    let mut fresh_p1_kb_only = PlayerBindings::new();
    fresh_p1_kb_only.set_pad(None);
    fresh_p1_kb_only.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::Space));
    let mut fresh_p2_pad0_exclusive = PlayerBindings::new();
    fresh_p2_pad0_exclusive.set_pad(Some(0));
    fresh_p2_pad0_exclusive.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::A));
    let mut local_cross_pad_supersede = InputSettings::default_two_player();
    local_cross_pad_supersede.assign_pad_swap(PlayerId::P1, Some(0)).expect("P1 claims pad 0");
    local_cross_pad_supersede.assign_pad_swap(PlayerId::P2, Some(0)).expect("P2 claims pad 0");
    local_cross_pad_supersede
        .rebind_with_swap(PlayerId::P2, GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("P2 Action1 += Q");
    let cross_pad = reconcile_recovered_input_checked(
        InputSettings::from_players(vec![fresh_p1_kb_only, fresh_p2_pad0_exclusive]),
        &local_cross_pad_supersede,
        &baseline,
    );
    assert!(cross_pad.rejected_pad_transfers.is_empty());
    assert_eq!(cross_pad.settings.pad_of(PlayerId::P2), Some(0), "P2's later pad 0 claim wins");
    assert_eq!(cross_pad.settings.pad_of(PlayerId::P1), None, "P1's superseded earlier claim skipped");

    // Separated bind(MoveUp, Q) ... AssignPad ... unbind(MoveUp, Q) ... Rebind(Action3, R)
    // does NOT resurrect Q on MoveUp when Action3 frees Q.
    let mut fresh_sep_q = InputSettings::default_two_player();
    fresh_sep_q
        .rebind_with_swap(PlayerId::P1, GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("saved Action3 = Q");
    let mut local_sep_bind_unbind = InputSettings::default_two_player();
    if let Some(p1) = local_sep_bind_unbind.player_mut(PlayerId::P1) {
        p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ));
    }
    local_sep_bind_unbind.assign_pad_swap(PlayerId::P1, Some(2)).expect("P1 pad 2");
    if let Some(p1) = local_sep_bind_unbind.player_mut(PlayerId::P1) {
        p1.unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::KeyQ));
    }
    local_sep_bind_unbind
        .rebind_with_swap(PlayerId::P1, GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyR))
        .expect("P1 Action3 = R");
    let sep_outcome = reconcile_recovered_input_checked(fresh_sep_q, &local_sep_bind_unbind, &baseline);
    assert!(sep_outcome.rejected_pad_transfers.is_empty());
    assert!(
        !sep_outcome
            .settings
            .player(PlayerId::P1)
            .expect("P1")
            .bindings(GameAction::MoveUp)
            .contains(&PlayerSource::Keyboard(KeyCode::KeyQ)),
        "explicitly unbound Q must not resurrect across pad-op boundary"
    );

    // Later Rebind(P1, Action1, Q) protects Q against an earlier deferred Rebind(P1, Action4, Q).
    let mut fresh_a3_owns_q = InputSettings::default_two_player();
    fresh_a3_owns_q
        .rebind_with_swap(PlayerId::P1, GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("saved Action3 = Q");
    let mut local_q_supersede = InputSettings::default_two_player();
    local_q_supersede
        .rebind_with_swap(PlayerId::P1, GameAction::Action4, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("local Action4 = Q");
    if let Some(p1) = local_q_supersede.player_mut(PlayerId::P1) {
        p1.bind(GameAction::Action4, PlayerSource::Keyboard(KeyCode::KeyK));
    }
    local_q_supersede
        .rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("local Action1 = Q");
    let protected_q = reconcile_recovered_input_checked(fresh_a3_owns_q, &local_q_supersede, &baseline);
    assert!(protected_q.rejected_pad_transfers.is_empty());
    let p1_q = protected_q.settings.player(PlayerId::P1).expect("P1");
    assert!(p1_q.bindings(GameAction::Action1).contains(&PlayerSource::Keyboard(KeyCode::KeyQ)), "later Action1 = Q preserved");
    assert!(p1_q.bindings(GameAction::Action4).contains(&PlayerSource::Keyboard(KeyCode::KeyK)), "Action4 keeps K");

    // Intervening P2 pad edit between unbind(MoveUp, W) and bind(MoveUp, E) still replaces saved Q.
    let mut fresh_move_up_q = InputSettings::default_two_player();
    fresh_move_up_q
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("saved MoveUp = Q");
    let mut local_split_replace = InputSettings::default_two_player();
    if let Some(p1) = local_split_replace.player_mut(PlayerId::P1) {
        p1.unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::KeyW));
    }
    local_split_replace.assign_pad(PlayerId::P2, Some(3));
    if let Some(p1) = local_split_replace.player_mut(PlayerId::P1) {
        p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyE));
    }
    let split_replace = reconcile_recovered_input_checked(fresh_move_up_q, &local_split_replace, &baseline);
    assert!(split_replace.rejected_pad_transfers.is_empty());
    let p1_sr = split_replace.settings.player(PlayerId::P1).expect("P1");
    assert!(p1_sr.bindings(GameAction::MoveUp).contains(&PlayerSource::Keyboard(KeyCode::KeyE)));
    assert!(!p1_sr.bindings(GameAction::MoveUp).contains(&PlayerSource::Keyboard(KeyCode::KeyQ)), "saved Q replaced cleanly despite intervening P2 pad op");

    // Deferred ResetPlayer(P1) followed by chained MoveUp=S then MoveUp=Q preserves MoveDown=W.
    let mut fresh_reset_chain = InputSettings::default_two_player();
    fresh_reset_chain
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::ArrowUp))
        .expect("saved P1 MoveUp = ArrowUp, P2 MoveUp = W");
    let mut local_reset_chain = InputSettings::default_two_player();
    local_reset_chain.reset_player_to_defaults(PlayerId::P1).expect("reset P1");
    local_reset_chain
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyS))
        .expect("MoveUp = S swaps W -> MoveDown");
    local_reset_chain
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("MoveUp = Q leaves MoveDown = W");
    local_reset_chain
        .rebind_with_swap(PlayerId::P2, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyI))
        .expect("P2 frees W");
    let reset_chain = reconcile_recovered_input_checked(fresh_reset_chain, &local_reset_chain, &baseline);
    assert!(reset_chain.rejected_pad_transfers.is_empty());
    let p1_rc = reset_chain.settings.player(PlayerId::P1).expect("P1");
    assert!(p1_rc.bindings(GameAction::MoveUp).contains(&PlayerSource::Keyboard(KeyCode::KeyQ)));
    assert!(p1_rc.bindings(GameAction::MoveDown).contains(&PlayerSource::Keyboard(KeyCode::KeyW)));

    // Partially superseded direct edit (unbind W + bind E + bind RT) trimmed when MoveUp -> Q
    // commits must NOT clear Q when RT retries after Action4 frees RT.
    let mut fresh_a4_rt = InputSettings::default_two_player();
    fresh_a4_rt
        .rebind_with_swap(PlayerId::P1, GameAction::Action4, PlayerSource::PadButton(GamepadButton::RightTrigger))
        .expect("saved Action4 = RT");
    let mut local_partial = InputSettings::default_two_player();
    if let Some(p1) = local_partial.player_mut(PlayerId::P1) {
        p1.unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::KeyW));
        p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyE));
        p1.bind(GameAction::MoveUp, PlayerSource::PadButton(GamepadButton::RightTrigger));
    }
    local_partial
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("rebind MoveUp keyboard = Q");
    local_partial
        .rebind_with_swap(PlayerId::P1, GameAction::Action4, PlayerSource::PadButton(GamepadButton::Y))
        .expect("Action4 frees RT");
    let partial = reconcile_recovered_input_checked(fresh_a4_rt, &local_partial, &baseline);
    assert!(partial.rejected_pad_transfers.is_empty());
    let p1_part = partial.settings.player(PlayerId::P1).expect("P1");
    assert!(p1_part.bindings(GameAction::MoveUp).contains(&PlayerSource::Keyboard(KeyCode::KeyQ)), "later Q preserved");
    assert!(p1_part.bindings(GameAction::MoveUp).contains(&PlayerSource::PadButton(GamepadButton::RightTrigger)), "RT installed");

    // Deferred multi-source direct bind {Q, E} on MoveUp prunes Q once later Action1 = Q commits,
    // installing E on MoveUp without stealing Q from Action1 (which also has R).
    let mut fresh_multi_q = InputSettings::default_two_player();
    fresh_multi_q
        .rebind_with_swap(PlayerId::P1, GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("saved Action3 = Q");
    let mut local_multi = InputSettings::default_two_player();
    if let Some(p1) = local_multi.player_mut(PlayerId::P1) {
        p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ));
        p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyE));
    }
    local_multi
        .rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("Action1 = Q");
    if let Some(p1) = local_multi.player_mut(PlayerId::P1) {
        p1.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyR));
    }
    let multi = reconcile_recovered_input_checked(fresh_multi_q, &local_multi, &baseline);
    assert!(multi.rejected_pad_transfers.is_empty());
    let p1_multi = multi.settings.player(PlayerId::P1).expect("P1");
    assert!(p1_multi.bindings(GameAction::Action1).contains(&PlayerSource::Keyboard(KeyCode::KeyQ)), "Action1 keeps Q");
    assert!(p1_multi.bindings(GameAction::Action1).contains(&PlayerSource::Keyboard(KeyCode::KeyR)));
    assert!(p1_multi.bindings(GameAction::MoveUp).contains(&PlayerSource::Keyboard(KeyCode::KeyE)), "MoveUp gets E");
    assert!(!p1_multi.bindings(GameAction::MoveUp).contains(&PlayerSource::Keyboard(KeyCode::KeyQ)), "obsolete Q pruned");

    // Deferred ResetPlayer(P1) followed by P1 Action1 = Enter (swapping Space -> P2 Action1)
    // preserves Space on P2 Action1 alongside P2's alternate K.
    let mut fresh_reset_peer_swap = InputSettings::default_two_player();
    fresh_reset_peer_swap
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::ArrowUp))
        .expect("saved P1 MoveUp = ArrowUp, P2 MoveUp = W");
    if let Some(p2) = fresh_reset_peer_swap.player_mut(PlayerId::P2) {
        p2.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyK));
    }
    let mut local_reset_peer_swap = InputSettings::default_two_player();
    local_reset_peer_swap.reset_player_to_defaults(PlayerId::P1).expect("reset P1");
    local_reset_peer_swap
        .rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::Keyboard(KeyCode::Enter))
        .expect("P1 Action1 = Enter");
    local_reset_peer_swap
        .rebind_with_swap(PlayerId::P2, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyI))
        .expect("P2 frees W");
    let peer_swap_kept = reconcile_recovered_input_checked(
        fresh_reset_peer_swap,
        &local_reset_peer_swap,
        &baseline,
    );
    assert!(peer_swap_kept.rejected_pad_transfers.is_empty());
    let p2_after_swap = peer_swap_kept.settings.player(PlayerId::P2).expect("P2");
    assert!(p2_after_swap.bindings(GameAction::Action1).contains(&PlayerSource::Keyboard(KeyCode::Space)), "Space preserved on P2 Action1");
    assert!(p2_after_swap.bindings(GameAction::Action1).contains(&PlayerSource::Keyboard(KeyCode::KeyK)));

    // Strict assign_pad_swap(P1, None) is NOT weakened by a later narrow policy on P2.
    let mut fresh_p1_pad_a2 = PlayerBindings::new();
    fresh_p1_pad_a2.set_pad(Some(0));
    fresh_p1_pad_a2.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::Space));
    fresh_p1_pad_a2.bind(GameAction::Action2, PlayerSource::PadButton(GamepadButton::B));
    let mut local_p1_all_kb = PlayerBindings::new();
    local_p1_all_kb.set_pad(Some(0));
    local_p1_all_kb.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::Space));
    local_p1_all_kb.bind(GameAction::Action2, PlayerSource::Keyboard(KeyCode::ShiftLeft));
    local_p1_all_kb.bind(GameAction::Action2, PlayerSource::PadButton(GamepadButton::B));
    let local_strict_baseline =
        InputSettings::from_players(vec![local_p1_all_kb, input::default_player_template(1)]);
    let mut local_strict_then_narrow = local_strict_baseline.clone();
    local_strict_then_narrow.assign_pad_swap(PlayerId::P1, None).expect("strict P1 pad clear");
    local_strict_then_narrow
        .assign_pad_swap_for_actions(PlayerId::P2, Some(3), &[GameAction::Action1])
        .expect("later narrow policy on P2");
    let strict_kept = reconcile_recovered_input_checked(
        InputSettings::from_players(vec![fresh_p1_pad_a2, input::default_player_template(1)]),
        &local_strict_then_narrow,
        &local_strict_baseline,
    );
    assert!(!strict_kept.rejected_pad_transfers.is_empty(), "strict P1 pad clear rejects stranding Action2");
    assert_eq!(strict_kept.settings.pad_of(PlayerId::P1), Some(0));
    assert_eq!(strict_kept.settings.pad_of(PlayerId::P2), Some(3));

    // Clearing Action3 (only PadButton::X) to empty and then binding KeyQ replaces recovered X + KeyJ with KeyQ only.
    let mut fresh_a3_xj = InputSettings::default_two_player();
    fresh_a3_xj.player_mut(PlayerId::P1).expect("P1").bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyJ));
    let mut local_clear_then_q = InputSettings::default_two_player();
    if let Some(p1) = local_clear_then_q.player_mut(PlayerId::P1) {
        p1.unbind(GameAction::Action3, &PlayerSource::PadButton(GamepadButton::X));
        p1.bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ));
    }
    let replaced_a3 = reconcile_recovered_input_checked(fresh_a3_xj, &local_clear_then_q, &baseline);
    assert!(replaced_a3.rejected_pad_transfers.is_empty());
    assert_eq!(replaced_a3.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::Action3), &[PlayerSource::Keyboard(KeyCode::KeyQ)]);

    // Binding Q, unbinding Q, then binding E on MoveUp preserves retained primary key W alongside E.
    let mut local_alt_swap = InputSettings::default_two_player();
    if let Some(p1) = local_alt_swap.player_mut(PlayerId::P1) {
        p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ));
        p1.unbind(GameAction::MoveUp, &PlayerSource::Keyboard(KeyCode::KeyQ));
        p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyE));
    }
    let alt_kept = reconcile_recovered_input_checked(InputSettings::default_two_player(), &local_alt_swap, &baseline);
    let p1_alt = alt_kept.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveUp);
    assert!(p1_alt.contains(&PlayerSource::Keyboard(KeyCode::KeyW)) && p1_alt.contains(&PlayerSource::Keyboard(KeyCode::KeyE)));

    // Whole-slot replacement via `*player_mut(P1) = custom` removes old pad and defaults on recovery.
    let mut custom_p1 = PlayerBindings::new();
    custom_p1.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ));
    custom_p1.bind(GameAction::Menu, PlayerSource::Keyboard(KeyCode::Escape));
    let mut local_replaced_slot = InputSettings::default_two_player();
    *local_replaced_slot.player_mut(PlayerId::P1).expect("P1") = custom_p1;
    let slot_rep = reconcile_recovered_input_checked(InputSettings::default_two_player(), &local_replaced_slot, &baseline);
    assert_eq!(slot_rep.settings.pad_of(PlayerId::P1), None);
    let p1_rep = slot_rep.settings.player(PlayerId::P1).expect("P1");
    assert!(p1_rep.bindings(GameAction::MoveUp).is_empty());
    assert_eq!(p1_rep.bindings(GameAction::Action1), &[PlayerSource::Keyboard(KeyCode::KeyQ)]);
}
