use input::prelude::KeyCode;
use input::{GameAction, GamepadButton, InputSettings, PlayerBindings, PlayerId, PlayerSource};

use super::reconcile::{reconcile_recovered_input, reconcile_recovered_input_checked};
use super::{load_or_create, save, InputSettingsError};

#[test]
fn untouched_materialized_local_players_are_omitted_from_saved_json() -> Result<(), InputSettingsError> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("input.json");
    let mut settings = InputSettings::default_two_player();
    settings.ensure_local_players(4);
    save(&path, &settings)?;
    let reloaded = load_or_create(&path);
    assert_eq!(reloaded.player_count(), 2, "untouched P3/P4 slots stay unpersisted");

    settings.assign_pad_swap(PlayerId(2), Some(5)).expect("assign P3 pad");
    save(&path, &settings)?;
    let reloaded_after_edit = load_or_create(&path);
    assert_eq!(reloaded_after_edit.player_count(), 3, "customized P3 persists");
    assert_eq!(reloaded_after_edit.pad_of(PlayerId(2)), Some(5));

    // Untouched materialized P3/P4 slots never overwrite saved P3 customizations during recovery.
    let mut fresh_with_p3 = InputSettings::default_two_player();
    fresh_with_p3.ensure_local_players(3);
    fresh_with_p3.assign_pad_swap(PlayerId(2), Some(5)).expect("fresh P3 pad");
    if let Some(p3) = fresh_with_p3.player_mut(PlayerId(2)) {
        p3.bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyJ));
    }
    let baseline = InputSettings::default_two_player();
    let mut local_unreadable = InputSettings::default_two_player();
    local_unreadable.ensure_local_players(4);
    local_unreadable
        .rebind_with_swap(PlayerId::P1, GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("edit P1 only");
    let reconciled = reconcile_recovered_input(fresh_with_p3.clone(), &local_unreadable, &baseline);
    assert_eq!(reconciled.persisted_player_count(), 3, "untouched P4 stays unpersisted");
    assert_eq!(reconciled.player_count(), 4, "untouched P4 runtime slot stays active");
    assert_eq!(reconciled.pad_of(PlayerId(2)), Some(5), "recovered P3 pad preserved");
    assert!(reconciled
        .player(PlayerId(2))
        .expect("P3")
        .bindings(GameAction::Action3)
        .contains(&PlayerSource::Keyboard(KeyCode::KeyJ)));

    // Empty remote P3 from ensure_players(4) untouched while P4 is edited must NOT erase saved P3.
    let mut local_remote = InputSettings::default_two_player();
    local_remote.ensure_players(4);
    if let Some(p4) = local_remote.player_mut(PlayerId(3)) {
        p4.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyK));
    }
    let preserved = reconcile_recovered_input(fresh_with_p3, &local_remote, &baseline);
    assert_eq!(preserved.pad_of(PlayerId(2)), Some(5), "untouched empty P3 never erases recovered P3 pad");
    assert!(preserved
        .player(PlayerId(2))
        .expect("P3")
        .bindings(GameAction::Action3)
        .contains(&PlayerSource::Keyboard(KeyCode::KeyJ)));
    assert!(preserved
        .player(PlayerId(3))
        .expect("P4")
        .bindings(GameAction::Action1)
        .contains(&PlayerSource::Keyboard(KeyCode::KeyK)));

    // Newly configured P3 (from ensure_local_players) keeps its template bindings when fresh has only P1/P2.
    let mut local_new_p3 = InputSettings::default_two_player();
    local_new_p3.ensure_local_players(3);
    local_new_p3.assign_pad_swap(PlayerId(2), Some(5)).expect("assign P3 pad 5");
    let merged_new_p3 = reconcile_recovered_input(InputSettings::default_two_player(), &local_new_p3, &baseline);
    assert_eq!(merged_new_p3.pad_of(PlayerId(2)), Some(5));
    assert!(merged_new_p3
        .player(PlayerId(2))
        .expect("P3")
        .bindings(GameAction::Action1)
        .contains(&PlayerSource::PadButton(GamepadButton::A)));

    // Newly configured pad-only P3 whose desired pad 3 is exclusively needed by recovered P1
    // must NOT be persisted as an unusable pad-less player.
    let mut p1_exclusive = PlayerBindings::new();
    p1_exclusive.set_pad(Some(3));
    p1_exclusive.bind(GameAction::MoveUp, PlayerSource::PadButton(GamepadButton::DPadUp));
    let fresh_locked = InputSettings::from_players(vec![p1_exclusive, input::default_player_template(1)]);
    let mut local_p3_pad3 = InputSettings::default_two_player();
    local_p3_pad3.ensure_local_players(3);
    local_p3_pad3.assign_pad_swap(PlayerId(2), Some(3)).expect("P3 pad 3");
    let safe_recovery = reconcile_recovered_input(fresh_locked.clone(), &local_p3_pad3, &baseline);
    assert_eq!(safe_recovery.pad_of(PlayerId::P1), Some(3));
    assert_eq!(safe_recovery.player_count(), 2, "unusable pad-less P3 is not persisted");

    // If newly materialized P3 ALSO has a usable keyboard binding (KeyK on Action3) when its
    // pad cannot be claimed, strip only the pad bindings and preserve the keyboard edit.
    let mut local_p3_kb = InputSettings::default_two_player();
    local_p3_kb.ensure_local_players(3);
    local_p3_kb.assign_pad_swap(PlayerId(2), Some(3)).expect("P3 pad 3");
    local_p3_kb
        .rebind_with_swap(PlayerId(2), GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyK))
        .expect("bind KeyK on P3 Action3");
    let preserved_kb = reconcile_recovered_input(fresh_locked, &local_p3_kb, &baseline);
    assert_eq!(preserved_kb.pad_of(PlayerId::P1), Some(3));
    assert_eq!(preserved_kb.player_count(), 3, "P3 slot retained for usable keyboard binding");
    assert_eq!(preserved_kb.pad_of(PlayerId(2)), None);
    let p3_merged = preserved_kb.player(PlayerId(2)).expect("P3");
    assert_eq!(
        p3_merged.bindings(GameAction::Action3),
        &[PlayerSource::Keyboard(KeyCode::KeyK)],
        "keyboard customization survives even when pad cannot be claimed"
    );
    assert!(
        p3_merged.bindings(GameAction::MoveUp).is_empty(),
        "unusable pad-only bindings are stripped when pad stays None"
    );
    Ok(())
}

#[test]
fn recovery_handles_collision_templates_resets_policies_and_slot_preservation() {
    let baseline = InputSettings::default_two_player();

    // Collision-adjusted pad=None from ensure_local_players is NOT an explicit pad removal:
    // adding a keyboard binding on P3 preserves P3's recovered pad 5.
    let mut local_collision = InputSettings::default_two_player();
    local_collision.assign_pad_swap(PlayerId::P1, Some(2)).expect("P1 takes pad 2");
    local_collision.ensure_local_players(3);
    assert_eq!(local_collision.pad_of(PlayerId(2)), None, "collision suppressed P3 default pad 2");
    local_collision
        .rebind_with_swap(PlayerId(2), GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyK))
        .expect("keyboard edit on P3");

    let mut fresh_p3_pad5 = PlayerBindings::new();
    fresh_p3_pad5.set_pad(Some(5));
    fresh_p3_pad5.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyU));
    fresh_p3_pad5.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::A));
    let fresh_with_p3_pad5 = InputSettings::from_players(vec![
        input::default_player_template(0),
        input::default_player_template(1),
        fresh_p3_pad5,
    ]);
    let kept_pad5 = reconcile_recovered_input(fresh_with_p3_pad5, &local_collision, &baseline);
    assert_eq!(kept_pad5.pad_of(PlayerId(2)), Some(5), "recovered P3 pad 5 is not cleared by collision-suppressed template");
    assert!(kept_pad5
        .player(PlayerId(2))
        .expect("P3")
        .bindings(GameAction::Action3)
        .contains(&PlayerSource::Keyboard(KeyCode::KeyK)));

    // Untouched fallback P2 must never steal P1's saved pad 1 when the recovered file has only P1.
    let mut saved_p1_only = PlayerBindings::new();
    saved_p1_only.set_pad(Some(1));
    saved_p1_only.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyW));
    saved_p1_only.bind(GameAction::MoveUp, PlayerSource::PadButton(GamepadButton::DPadUp));
    saved_p1_only.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::Space));
    saved_p1_only.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::A));
    let fresh_single_player = InputSettings::from_players(vec![saved_p1_only]);
    let mut local_edit_p1_only = InputSettings::default_two_player();
    local_edit_p1_only
        .rebind_with_swap(PlayerId::P1, GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("edit P1 Action3 only");
    let preserved_p1 = reconcile_recovered_input(fresh_single_player, &local_edit_p1_only, &baseline);
    assert_eq!(preserved_p1.player_count(), 1, "untouched fallback P2 is not materialized into single-player file");
    assert_eq!(preserved_p1.pad_of(PlayerId::P1), Some(1), "saved P1 pad 1 stays on P1");
    assert!(preserved_p1
        .player(PlayerId::P1)
        .expect("P1")
        .bindings(GameAction::Action3)
        .contains(&PlayerSource::Keyboard(KeyCode::KeyQ)));

    // Explicit Reset All and Reset Player during unreadable storage survive recovery
    // even though the reset local bindings equal the boot baseline.
    let mut custom_fresh = InputSettings::default_two_player();
    custom_fresh
        .rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("custom P1");
    custom_fresh
        .rebind_with_swap(PlayerId::P2, GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyP))
        .expect("custom P2");

    let mut local_reset_all = InputSettings::default_two_player();
    local_reset_all.reset_all_to_defaults();
    let after_reset_all = reconcile_recovered_input(custom_fresh.clone(), &local_reset_all, &baseline);
    assert!(after_reset_all.player(PlayerId::P1).expect("P1").bindings(GameAction::Action1).contains(&PlayerSource::Keyboard(KeyCode::Space)));
    assert!(after_reset_all.player(PlayerId::P2).expect("P2").bindings(GameAction::Action1).contains(&PlayerSource::Keyboard(KeyCode::Enter)));

    let mut local_reset_p1 = InputSettings::default_two_player();
    local_reset_p1.reset_player_to_defaults(PlayerId::P1).expect("reset P1");
    let after_reset_p1 = reconcile_recovered_input(custom_fresh, &local_reset_p1, &baseline);
    assert!(after_reset_p1.player(PlayerId::P1).expect("P1").bindings(GameAction::Action1).contains(&PlayerSource::Keyboard(KeyCode::Space)));
    assert!(after_reset_p1.player(PlayerId::P2).expect("P2").bindings(GameAction::Action1).contains(&PlayerSource::Keyboard(KeyCode::KeyP)));

    // Policy-approved pad removal carries its action policy into recovery.
    let game_policy = [
        GameAction::MoveUp,
        GameAction::MoveDown,
        GameAction::MoveLeft,
        GameAction::MoveRight,
        GameAction::Action1,
    ];
    let mut local_policy_removal = InputSettings::default_two_player();
    local_policy_removal
        .assign_pad_swap_for_actions(PlayerId::P1, None, &game_policy)
        .expect("policy allows P1 Keyboard Only");
    let outcome = reconcile_recovered_input_checked(
        InputSettings::default_two_player(),
        &local_policy_removal,
        &baseline,
    );
    assert!(outcome.rejected_pad_transfers.is_empty());
    assert_eq!(outcome.settings.pad_of(PlayerId::P1), None);

    // Rejected single-player reset pad claim rolls back and preserves recovered Action3.
    let mut p1_kb_q = PlayerBindings::new();
    p1_kb_q.bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ));
    let mut p2_pad0_only = PlayerBindings::new();
    p2_pad0_only.set_pad(Some(0));
    p2_pad0_only.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::A));
    let fresh_locked_reset = InputSettings::from_players(vec![p1_kb_q, p2_pad0_only]);
    let mut local_rejected_reset = InputSettings::default_two_player();
    local_rejected_reset.reset_player_to_defaults(PlayerId::P1).expect("local reset");
    let rejected_reset = reconcile_recovered_input_checked(fresh_locked_reset, &local_rejected_reset, &baseline);
    assert_eq!(rejected_reset.rejected_pad_transfers.len(), 1);
    assert_eq!(rejected_reset.settings.pad_of(PlayerId::P1), None);
    assert_eq!(
        rejected_reset.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::Action3),
        &[PlayerSource::Keyboard(KeyCode::KeyQ)]
    );

    // Runtime slots materialized via ensure_local_players(4) remain active in memory.
    let mut local_four_player = InputSettings::default_two_player();
    local_four_player.ensure_local_players(4);
    local_four_player
        .rebind_with_swap(PlayerId::P1, GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("edit P1 only");
    let recovered_four = reconcile_recovered_input(InputSettings::default_two_player(), &local_four_player, &baseline);
    assert_eq!(recovered_four.player_count(), 4);
    assert_eq!(recovered_four.persisted_player_count(), 2);
    assert_eq!(recovered_four.pad_of(PlayerId(2)), Some(2));
    assert_eq!(recovered_four.pad_of(PlayerId(3)), Some(3));

    // Editing only P4 after ensure_local_players(4) preserves untouched P3's template controls.
    let mut local_edit_p4 = InputSettings::default_two_player();
    local_edit_p4.ensure_local_players(4);
    local_edit_p4
        .rebind_with_swap(PlayerId(3), GameAction::Action1, PlayerSource::PadButton(GamepadButton::B))
        .expect("rebind P4 only");
    let recovered_p4 = reconcile_recovered_input(InputSettings::default_two_player(), &local_edit_p4, &baseline);
    assert_eq!(recovered_p4.player_count(), 4);
    assert_eq!(recovered_p4.pad_of(PlayerId(2)), Some(2));
    assert!(recovered_p4.player(PlayerId(2)).expect("P3").bindings(GameAction::Action1).contains(&PlayerSource::PadButton(GamepadButton::A)));
    assert!(recovered_p4.player(PlayerId(3)).expect("P4").bindings(GameAction::Action1).contains(&PlayerSource::PadButton(GamepadButton::B)));

    // Recovered single-player reset validates shared keyboard conflicts (W/ArrowUp swapped).
    let mut swapped_fresh = InputSettings::default_two_player();
    swapped_fresh
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::ArrowUp))
        .expect("swap W and ArrowUp");
    let mut local_reset_conflict = InputSettings::default_two_player();
    local_reset_conflict.reset_player_to_defaults(PlayerId::P1).expect("reset P1");
    let conflict_outcome = reconcile_recovered_input_checked(swapped_fresh, &local_reset_conflict, &baseline);
    assert_eq!(conflict_outcome.rejected_pad_transfers.len(), 1);
    assert!(conflict_outcome.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveUp).contains(&PlayerSource::Keyboard(KeyCode::ArrowUp)));
    assert!(conflict_outcome.settings.player(PlayerId::P2).expect("P2").bindings(GameAction::MoveUp).contains(&PlayerSource::Keyboard(KeyCode::KeyW)));

    // Rebinding MoveUp to KeyQ while storage is unreadable must resolve conflicts
    // against recovered Action3 -> KeyQ transactionally (swap W onto Action3, no duplicate Q).
    let mut fresh_action3_q = InputSettings::default_two_player();
    fresh_action3_q
        .rebind_with_swap(PlayerId::P1, GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("saved Action3 = Q");
    let mut local_moveup_q = InputSettings::default_two_player();
    local_moveup_q
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("local MoveUp = Q");
    let resolved_q = reconcile_recovered_input_checked(fresh_action3_q, &local_moveup_q, &baseline);
    assert!(resolved_q.rejected_pad_transfers.is_empty());
    let p1_q = resolved_q.settings.player(PlayerId::P1).expect("P1");
    assert!(p1_q.bindings(GameAction::MoveUp).contains(&PlayerSource::Keyboard(KeyCode::KeyQ)));
    assert!(
        !p1_q.bindings(GameAction::Action3).contains(&PlayerSource::Keyboard(KeyCode::KeyQ)),
        "Q must never remain bound to both MoveUp and Action3"
    );
    assert!(
        p1_q.bindings(GameAction::Action3).contains(&PlayerSource::Keyboard(KeyCode::KeyW)),
        "swapped W moves onto Action3 cleanly"
    );
}

#[test]
fn recovery_preserves_alternate_bindings_and_orders_pad_and_new_slot_validation() {
    let baseline = InputSettings::default_two_player();

    // Adding alternate keys via PlayerBindings::bind preserves existing same-class keys.
    let mut local_alt_keys = InputSettings::default_two_player();
    if let Some(p1) = local_alt_keys.player_mut(PlayerId::P1) {
        p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ));
        p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyE));
    }
    let alt_outcome = reconcile_recovered_input_checked(
        InputSettings::default_two_player(),
        &local_alt_keys,
        &baseline,
    );
    assert!(alt_outcome.rejected_pad_transfers.is_empty());
    let alt_move_up = alt_outcome.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveUp);
    assert!(alt_move_up.contains(&PlayerSource::Keyboard(KeyCode::KeyW)), "existing W preserved");
    assert!(alt_move_up.contains(&PlayerSource::Keyboard(KeyCode::KeyQ)), "first added key preserved");
    assert!(alt_move_up.contains(&PlayerSource::Keyboard(KeyCode::KeyE)), "second added key preserved");

    // Rejected pad-only edit never undoes a conflict swap committed on another action.
    let mut fresh_p1 = PlayerBindings::new();
    fresh_p1.set_pad(None);
    fresh_p1.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ));
    fresh_p1.bind(GameAction::Action2, PlayerSource::Keyboard(KeyCode::KeyR));
    let mut fresh_p2 = PlayerBindings::new();
    fresh_p2.set_pad(Some(0));
    fresh_p2.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::A));
    let fresh_locked_pad0 = InputSettings::from_players(vec![fresh_p1, fresh_p2]);

    let mut local_pad_only_and_swap = InputSettings::default_two_player();
    if let Some(p1) = local_pad_only_and_swap.player_mut(PlayerId::P1) {
        for existing in p1.bindings(GameAction::Action1).to_vec() {
            p1.unbind(GameAction::Action1, &existing);
        }
        p1.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::A));
    }
    local_pad_only_and_swap
        .rebind_with_swap(PlayerId::P1, GameAction::Action2, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("local Action2 = Q");
    let pad_only_outcome = reconcile_recovered_input_checked(
        fresh_locked_pad0,
        &local_pad_only_and_swap,
        &baseline,
    );
    assert!(!pad_only_outcome.rejected_pad_transfers.is_empty());
    assert_eq!(pad_only_outcome.settings.pad_of(PlayerId::P1), None);
    assert_eq!(pad_only_outcome.settings.pad_of(PlayerId::P2), Some(0));
    let p1_after = pad_only_outcome.settings.player(PlayerId::P1).expect("P1");
    assert!(p1_after.bindings(GameAction::Action2).contains(&PlayerSource::Keyboard(KeyCode::KeyQ)));
    assert!(
        !p1_after.bindings(GameAction::Action1).contains(&PlayerSource::Keyboard(KeyCode::KeyQ)),
        "Q must not end up duplicated on both Action1 and Action2"
    );
    assert!(
        p1_after.bindings(GameAction::Action1).contains(&PlayerSource::Keyboard(KeyCode::KeyR)),
        "swapped R must stay on Action1 when pad-only edit is skipped"
    );

    // Newly materialized player slot validates shared keyboard controls against recovered peers.
    let mut fresh_p1_action3_q = InputSettings::default_two_player();
    fresh_p1_action3_q
        .rebind_with_swap(PlayerId::P1, GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("saved P1 Action3 = Q");
    let mut local_p3_q = InputSettings::default_two_player();
    local_p3_q.ensure_local_players(3);
    local_p3_q
        .rebind_with_swap(PlayerId(2), GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("local P3 Action1 = Q");
    let new_slot_outcome = reconcile_recovered_input_checked(fresh_p1_action3_q, &local_p3_q, &baseline);
    assert!(!new_slot_outcome.rejected_pad_transfers.is_empty());
    assert!(
        new_slot_outcome
            .settings
            .player(PlayerId::P1)
            .expect("P1")
            .bindings(GameAction::Action3)
            .contains(&PlayerSource::Keyboard(KeyCode::KeyQ)),
        "P1 keeps recovered Action3 = Q"
    );
    let p3_after = new_slot_outcome.settings.player(PlayerId(2)).expect("P3");
    assert!(
        !p3_after.bindings(GameAction::Action1).contains(&PlayerSource::Keyboard(KeyCode::KeyQ)),
        "conflicting Q on newly added P3 is rejected instead of duplicating P1's key"
    );
    assert!(
        p3_after.bindings(GameAction::Action1).contains(&PlayerSource::PadButton(GamepadButton::A)),
        "non-conflicting pad bindings on newly added P3 survive"
    );

    // Pad removal made safe by a local keyboard binding edit validates against the new binding.
    let mut fresh_pad_only_p1 = PlayerBindings::new();
    fresh_pad_only_p1.set_pad(Some(0));
    fresh_pad_only_p1.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::A));
    let fresh_pad0_only = InputSettings::from_players(vec![
        fresh_pad_only_p1,
        input::default_player_template(1),
    ]);
    let mut local_kb_then_clear_pad = InputSettings::default_two_player();
    local_kb_then_clear_pad
        .rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("local Action1 = Q");
    local_kb_then_clear_pad
        .assign_pad_swap_for_actions(PlayerId::P1, None, &[GameAction::Action1])
        .expect("local pad = None under policy [Action1]");
    let pad_clear_outcome = reconcile_recovered_input_checked(
        fresh_pad0_only,
        &local_kb_then_clear_pad,
        &baseline,
    );
    assert!(pad_clear_outcome.rejected_pad_transfers.is_empty());
    assert_eq!(pad_clear_outcome.settings.pad_of(PlayerId::P1), None);
    assert!(
        pad_clear_outcome
            .settings
            .player(PlayerId::P1)
            .expect("P1")
            .bindings(GameAction::Action1)
            .contains(&PlayerSource::Keyboard(KeyCode::KeyQ))
    );

    // Explicitly clearing all MoveUp sources removes a custom saved MoveUp -> KeyQ too.
    let mut fresh_custom_move_up = InputSettings::default_two_player();
    fresh_custom_move_up
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("saved MoveUp = Q");
    let mut local_cleared_move_up = InputSettings::default_two_player();
    if let Some(p1) = local_cleared_move_up.player_mut(PlayerId::P1) {
        for source in p1.bindings(GameAction::MoveUp).to_vec() {
            p1.unbind(GameAction::MoveUp, &source);
        }
    }
    let cleared_outcome = reconcile_recovered_input_checked(
        fresh_custom_move_up,
        &local_cleared_move_up,
        &baseline,
    );
    assert!(cleared_outcome.rejected_pad_transfers.is_empty());
    assert!(
        cleared_outcome
            .settings
            .player(PlayerId::P1)
            .expect("P1")
            .bindings(GameAction::MoveUp)
            .is_empty(),
        "explicit action clearing must remove recovered MoveUp -> Q too"
    );

    // Resetting P1 to defaults and clearing P1's pad succeeds when disk held pad-only P1.
    let mut fresh_pad_only_for_reset = PlayerBindings::new();
    fresh_pad_only_for_reset.set_pad(Some(0));
    fresh_pad_only_for_reset.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::A));
    let fresh_reset_pad_only = InputSettings::from_players(vec![
        fresh_pad_only_for_reset,
        input::default_player_template(1),
    ]);
    let mut local_reset_then_clear = InputSettings::default_two_player();
    local_reset_then_clear
        .reset_player_to_defaults(PlayerId::P1)
        .expect("reset P1 to defaults");
    local_reset_then_clear
        .assign_pad_swap_for_actions(PlayerId::P1, None, &[GameAction::Action1])
        .expect("clear P1 pad after reset");
    let reset_clear_outcome = reconcile_recovered_input_checked(
        fresh_reset_pad_only,
        &local_reset_then_clear,
        &baseline,
    );
    assert!(
        reset_clear_outcome.rejected_pad_transfers.is_empty(),
        "reset + pad clear should validate against the reset's default keyboard bindings"
    );
    assert_eq!(reset_clear_outcome.settings.pad_of(PlayerId::P1), None);
    assert!(
        reset_clear_outcome
            .settings
            .player(PlayerId::P1)
            .expect("P1")
            .bindings(GameAction::Action1)
            .contains(&PlayerSource::Keyboard(KeyCode::Space))
    );

    // Explicit capture via assign_pad_and_rebind(P1, 0, ...) preserves the claimed
    // pad 0 even when fallback already had pad 0 and disk had pad: None.
    let mut fresh_kb_only_p1 = PlayerBindings::new();
    fresh_kb_only_p1.set_pad(None);
    fresh_kb_only_p1.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::Space));
    let fresh_p1_no_pad = InputSettings::from_players(vec![
        fresh_kb_only_p1,
        input::default_player_template(1),
    ]);
    let mut local_captured_pad0 = InputSettings::default_two_player();
    local_captured_pad0
        .assign_pad_and_rebind(
            PlayerId::P1,
            0,
            GameAction::Action1,
            PlayerSource::PadButton(GamepadButton::RightTrigger),
        )
        .expect("capture RT on pad 0");
    let captured_outcome = reconcile_recovered_input_checked(
        fresh_p1_no_pad,
        &local_captured_pad0,
        &baseline,
    );
    assert!(captured_outcome.rejected_pad_transfers.is_empty());
    assert_eq!(
        captured_outcome.settings.pad_of(PlayerId::P1),
        Some(0),
        "explicit pad capture must claim pad 0 over recovered pad: None"
    );
    assert!(
        captured_outcome
            .settings
            .player(PlayerId::P1)
            .expect("P1")
            .bindings(GameAction::Action1)
            .contains(&PlayerSource::PadButton(GamepadButton::RightTrigger))
    );

    // Unchanged fallback MouseLeft on P1 Action1 must NOT collide with recovered P2 MouseLeft
    // when P1 only rebound its keyboard key to KeyE.
    let mut fresh_p1_kb_q = PlayerBindings::new();
    fresh_p1_kb_q.set_pad(Some(0));
    fresh_p1_kb_q.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyQ));
    let mut fresh_p2_lmb = PlayerBindings::new();
    fresh_p2_lmb.set_pad(Some(1));
    fresh_p2_lmb.bind(GameAction::Action1, PlayerSource::Mouse(input::prelude::MouseButton::Left));
    let fresh_cross_mouse = InputSettings::from_players(vec![fresh_p1_kb_q, fresh_p2_lmb]);
    let mut local_p1_e = InputSettings::default_two_player();
    local_p1_e
        .rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyE))
        .expect("rebind P1 Action1 keyboard to E");
    let cross_mouse_outcome = reconcile_recovered_input_checked(
        fresh_cross_mouse,
        &local_p1_e,
        &baseline,
    );
    assert!(
        cross_mouse_outcome.rejected_pad_transfers.is_empty(),
        "unrelated keyboard edit must not be rejected by untouched fallback MouseLeft"
    );
    assert_eq!(
        cross_mouse_outcome
            .settings
            .player(PlayerId::P1)
            .expect("P1")
            .bindings(GameAction::Action1),
        &[PlayerSource::Keyboard(KeyCode::KeyE)]
    );
    assert_eq!(
        cross_mouse_outcome
            .settings
            .player(PlayerId::P2)
            .expect("P2")
            .bindings(GameAction::Action1),
        &[PlayerSource::Mouse(input::prelude::MouseButton::Left)]
    );

    // Rejected atomic capture (assign_pad_and_rebind) must roll back its pad swap too.
    let mut fresh_lt_conflict = InputSettings::default_two_player();
    fresh_lt_conflict
        .rebind_with_swap(
            PlayerId::P1,
            GameAction::Action1,
            PlayerSource::PadButton(GamepadButton::LeftTrigger),
        )
        .expect("saved P1 Action1 = digital LT");
    let mut local_conflicting_capture = InputSettings::default_two_player();
    local_conflicting_capture
        .assign_pad_and_rebind(
            PlayerId::P1,
            1,
            GameAction::MoveUp,
            PlayerSource::PadAxis(
                input::GamepadAxis::LeftTrigger,
                input::AxisDirection::Positive,
            ),
        )
        .expect("fallback accepts P1 pad 1 + analog LT on MoveUp");
    let atomic_rejected = reconcile_recovered_input_checked(
        fresh_lt_conflict,
        &local_conflicting_capture,
        &baseline,
    );
    assert!(!atomic_rejected.rejected_pad_transfers.is_empty());
    assert_eq!(atomic_rejected.settings.pad_of(PlayerId::P1), Some(0), "pad swap rolled back on rejected capture");
    assert_eq!(atomic_rejected.settings.pad_of(PlayerId::P2), Some(1), "P2 keeps pad 1");

    // Explicit rebind to existing W followed by alternate bind Q preserves BOTH W and Q over saved E.
    let mut fresh_move_up_e = InputSettings::default_two_player();
    fresh_move_up_e
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyE))
        .expect("saved MoveUp = E");
    let mut local_w_and_q = InputSettings::default_two_player();
    local_w_and_q
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyW))
        .expect("explicit rebind to W");
    if let Some(p1) = local_w_and_q.player_mut(PlayerId::P1) {
        p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ));
    }
    let preserved_alt = reconcile_recovered_input_checked(fresh_move_up_e, &local_w_and_q, &baseline);
    assert!(preserved_alt.rejected_pad_transfers.is_empty());
    let move_up_after = preserved_alt.settings.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveUp);
    assert!(move_up_after.contains(&PlayerSource::Keyboard(KeyCode::KeyW)));
    assert!(move_up_after.contains(&PlayerSource::Keyboard(KeyCode::KeyQ)));
    assert!(!move_up_after.contains(&PlayerSource::Keyboard(KeyCode::KeyE)));
}
