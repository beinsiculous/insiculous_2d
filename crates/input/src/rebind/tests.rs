use super::*;
use crate::gamepad::{AxisDirection, GamepadAxis, GamepadButton};
use crate::input_handler::{InputEvent, InputHandler};
use winit::event::MouseButton;
use winit::keyboard::KeyCode;

#[test]
fn reserved_menu_action_and_reserved_sources_are_rejected_without_mutation() {
    let mut settings = InputSettings::default_two_player();
    assert_eq!(
        settings.rebind_with_swap(PlayerId::P1, GameAction::Menu, PlayerSource::Keyboard(KeyCode::KeyM)),
        Err(RebindError::ReservedAction)
    );
    assert_eq!(
        settings.rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::Keyboard(KeyCode::Escape)),
        Err(RebindError::ReservedSource)
    );
    assert_eq!(
        settings.rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::PadButton(GamepadButton::Start)),
        Err(RebindError::ReservedSource)
    );
    assert!(!settings.is_dirty());
}

#[test]
fn keyboard_swap_exchanges_same_class_and_rejects_unswappable_steal() {
    let mut settings = InputSettings::default_two_player();
    // P1 MoveUp (W) takes P2 MoveUp (ArrowUp) -> swaps W onto P2 MoveUp.
    let outcome = settings
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::ArrowUp))
        .expect("swap succeeds");
    assert_eq!(outcome.swapped_with, Some((PlayerId::P2, GameAction::MoveUp)));
    assert!(settings
        .player(PlayerId::P1)
        .expect("P1")
        .bindings(GameAction::MoveUp)
        .contains(&PlayerSource::Keyboard(KeyCode::ArrowUp)));
    assert!(settings
        .player(PlayerId::P2)
        .expect("P2")
        .bindings(GameAction::MoveUp)
        .contains(&PlayerSource::Keyboard(KeyCode::KeyW)));

    // P1 Action3 has NO keyboard binding by default; trying to steal KeyS from P1 MoveDown must fail (WouldStrand).
    let before = settings.clone();
    assert_eq!(
        settings.rebind_with_swap(PlayerId::P1, GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyS)),
        Err(RebindError::WouldStrand {
            player: PlayerId::P1,
            action: GameAction::MoveDown,
        })
    );
    assert_eq!(
        settings.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveDown),
        before.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveDown),
        "rejected rebind must mutate zero bindings"
    );
}

#[test]
fn trigger_alias_conflict_and_atomic_pad_assign_roll_back_on_error() {
    let mut settings = InputSettings::default_two_player();
    // Bind P1 Action1 to digital LeftTrigger button.
    settings
        .rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::PadButton(GamepadButton::LeftTrigger))
        .expect("bind LT button");

    // Trying to bind P1 MoveLeft to analog LeftTrigger axis conflicts via PhysicalControl::LeftTrigger
    // and would strand Action1's PadButton class because MoveLeft has no PadButton to swap for PadAxis!
    let before_pad_p1 = settings.pad_of(PlayerId::P1);
    let before_pad_p2 = settings.pad_of(PlayerId::P2);
    let result = settings.assign_pad_and_rebind(
        PlayerId::P1,
        1,
        GameAction::MoveLeft,
        PlayerSource::PadAxis(GamepadAxis::LeftTrigger, AxisDirection::Positive),
    );
    assert_eq!(
        result,
        Err(RebindError::WouldStrand {
            player: PlayerId::P1,
            action: GameAction::Action1,
        })
    );
    assert_eq!(settings.pad_of(PlayerId::P1), before_pad_p1, "failed rebind rolls back pad swap");
    assert_eq!(settings.pad_of(PlayerId::P2), before_pad_p2, "failed rebind rolls back peer pad swap");

    // Valid capture on pad 1 swaps P1<->P2 pads AND binds P1 Action1 to PadButton::B atomically.
    let ok = settings
        .assign_pad_and_rebind(PlayerId::P1, 1, GameAction::Action1, PlayerSource::PadButton(GamepadButton::B))
        .expect("valid pad swap + rebind");
    assert_eq!(ok.pad_swapped_with, Some(PlayerId::P2));
    assert_eq!(ok.swapped_with, Some((PlayerId::P1, GameAction::Action2)));
    assert_eq!(settings.pad_of(PlayerId::P1), Some(1));
    assert_eq!(settings.pad_of(PlayerId::P2), Some(0));
}

#[test]
fn ensure_local_players_seeds_templates_without_dirtying_or_expanding_persisted_count() {
    let mut settings = InputSettings::default_two_player();
    assert_eq!(settings.persisted_player_count(), 2);
    settings.ensure_local_players(4);
    assert_eq!(settings.player_count(), 4);
    assert_eq!(settings.persisted_player_count(), 2, "untouched materialized slots stay unpersisted");
    assert!(!settings.is_dirty());
    assert_eq!(settings.pad_of(PlayerId(2)), Some(2));
    assert_eq!(settings.pad_of(PlayerId(3)), Some(3));
    assert!(settings
        .player(PlayerId(2))
        .expect("P3")
        .bindings(GameAction::Action1)
        .contains(&PlayerSource::PadButton(GamepadButton::A)));

    // Rebinding P3 promotes persisted_player_count to include P3.
    settings
        .rebind_with_swap(PlayerId(2), GameAction::Action1, PlayerSource::PadButton(GamepadButton::X))
        .expect("rebind P3");
    assert_eq!(settings.persisted_player_count(), 3);
    assert!(settings.is_dirty());
}

#[test]
fn reset_player_detects_cross_player_conflict_and_reset_all_recovers_atomically() {
    let mut settings = InputSettings::default_two_player();
    // Swap W and ArrowUp between P1 and P2 so P2 now depends exclusively on W for MoveUp.
    settings
        .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::ArrowUp))
        .expect("swap");

    let conflict = settings.reset_player_to_defaults(PlayerId::P1);
    assert_eq!(
        conflict,
        Err(ResetConflict {
            blocked_by: PlayerId::P2,
            action: GameAction::MoveUp,
        })
    );
    // Still untouched after rejected reset.
    assert!(settings
        .player(PlayerId::P2)
        .expect("P2")
        .bindings(GameAction::MoveUp)
        .contains(&PlayerSource::Keyboard(KeyCode::KeyW)));

    // Reset All restores every player cleanly.
    settings.reset_all_to_defaults();
    assert!(settings
        .player(PlayerId::P1)
        .expect("P1")
        .bindings(GameAction::MoveUp)
        .contains(&PlayerSource::Keyboard(KeyCode::KeyW)));
    assert!(settings
        .player(PlayerId::P2)
        .expect("P2")
        .bindings(GameAction::MoveUp)
        .contains(&PlayerSource::Keyboard(KeyCode::ArrowUp)));
}

#[test]
fn axis_driven_move_x_and_move_y_follow_rebound_axes_with_analog_magnitude() {
    let mut settings = InputSettings::default_two_player();
    // Rebind P1 MoveRight to RightStickX Positive and MoveLeft to RightStickX Negative.
    settings
        .rebind_with_swap(
            PlayerId::P1,
            GameAction::MoveRight,
            PlayerSource::PadAxis(GamepadAxis::RightStickX, AxisDirection::Positive),
        )
        .expect("rebind right");
    settings
        .rebind_with_swap(
            PlayerId::P1,
            GameAction::MoveLeft,
            PlayerSource::PadAxis(GamepadAxis::RightStickX, AxisDirection::Negative),
        )
        .expect("rebind left");

    let mut input = InputHandler::new();
    input.queue_event(InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickX, 0.9));
    input.queue_event(InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, -0.4));
    input.process_queued_events();

    assert!(
        (settings.move_x(PlayerId::P1, &input) - (-0.4)).abs() < 1e-6,
        "move_x must read rebound RightStickX analog magnitude and ignore unbound LeftStickX"
    );

    // Also verify default mouse binding on P1 Action1 still coexists cleanly.
    assert!(settings
        .player(PlayerId::P1)
        .expect("P1")
        .bindings(GameAction::Action1)
        .contains(&PlayerSource::Mouse(MouseButton::Left)));
}

#[test]
fn player_mut_edit_on_materialized_slot_survives_later_transaction_on_earlier_player() {
    let mut settings = InputSettings::default_two_player();
    settings.ensure_local_players(4);
    if let Some(p4) = settings.player_mut(PlayerId(3)) {
        p4.bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyK));
    }
    // A subsequent transaction on P1 must NOT drop P4's dirty flag or persistence eligibility.
    settings
        .rebind_with_swap(PlayerId::P1, GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ))
        .expect("rebind P1");
    assert_eq!(settings.persisted_player_count(), 4, "P4 remains eligible for persistence");
    assert!(settings.take_dirty());
    assert_eq!(settings.persisted_player_count(), 4, "P4 stays persisted after take_dirty");
}

#[test]
fn pad_swap_and_capture_reject_stranding_a_gamepad_only_owner() {
    let mut settings = InputSettings::default_two_player();
    settings.ensure_local_players(3);
    settings.assign_pad(PlayerId::P1, None);
    // P3 has pad 2 and only pad gameplay bindings (plus keyboard Escape for Menu).
    let before_p1 = settings.pad_of(PlayerId::P1);
    let before_p3 = settings.pad_of(PlayerId(2));

    assert_eq!(
        settings.assign_pad_and_rebind(
            PlayerId::P1,
            2,
            GameAction::Action1,
            PlayerSource::PadButton(GamepadButton::A),
        ),
        Err(RebindError::WouldStrand {
            player: PlayerId(2),
            action: GameAction::Action1,
        })
    );
    assert_eq!(settings.pad_of(PlayerId::P1), before_p1);
    assert_eq!(settings.pad_of(PlayerId(2)), before_p3);
    assert!(matches!(
        settings.assign_pad_swap(PlayerId::P1, Some(2)),
        Err(RebindError::WouldStrand { player: PlayerId(2), .. })
    ));
}

#[test]
fn pad_swap_clears_all_legacy_duplicate_pad_owners_and_existing_source_rebind_dedups_conflicts() {
    // Legacy file with duplicate pad 0 on both P1 and P2, and P3 on pad 2.
    let mut p1 = default_player_template(0);
    p1.set_pad(Some(0));
    let mut p2 = default_player_template(1);
    p2.set_pad(Some(0));
    let mut p3 = default_player_template(2);
    p3.set_pad(Some(2));
    let mut legacy = InputSettings::from_players(vec![p1, p2, p3]);
    let game_policy = [
        GameAction::MoveUp,
        GameAction::MoveDown,
        GameAction::MoveLeft,
        GameAction::MoveRight,
        GameAction::Action1,
        GameAction::Action2,
    ];

    // P3 claims pad 0: P1 gets pad 2, P2 (covered by keyboard under game policy) gets None, P3 gets 0 exclusively.
    let swapped = legacy
        .assign_pad_swap_for_actions(PlayerId(2), Some(0), &game_policy)
        .expect("swap succeeds");
    assert_eq!(swapped, Some(PlayerId::P1));
    assert_eq!(legacy.pad_of(PlayerId(2)), Some(0));
    assert_eq!(legacy.pad_of(PlayerId::P1), Some(2));
    assert_eq!(legacy.pad_of(PlayerId::P2), None);

    // Rebinding an already-bound source with no conflicts is a clean no-op (does not dirty).
    let mut clean = InputSettings::default_two_player();
    clean
        .rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::PadButton(GamepadButton::A))
        .expect("no-op");
    assert!(!clean.is_dirty(), "no-op rebind must not dirty settings");

    // Legacy duplicate PadButton::A on both Action1 and Action2 (where Action2 also has B):
    // rebinding Action1 to A strips the duplicate from Action2 cleanly.
    if let Some(p1) = clean.player_mut(PlayerId::P1) {
        p1.bind(GameAction::Action2, PlayerSource::PadButton(GamepadButton::A));
    }
    let _ = clean.take_dirty();
    clean
        .rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::PadButton(GamepadButton::A))
        .expect("dedup conflict");
    assert!(clean.is_dirty());
    assert!(!clean
        .player(PlayerId::P1)
        .expect("P1")
        .bindings(GameAction::Action2)
        .contains(&PlayerSource::PadButton(GamepadButton::A)));
    assert!(clean
        .player(PlayerId::P1)
        .expect("P1")
        .bindings(GameAction::Action2)
        .contains(&PlayerSource::PadButton(GamepadButton::B)));

    // Binding Action3 to keyboard K on default P3 still protects P3's pad-only movement.
    let mut with_p3 = InputSettings::default_two_player();
    with_p3.ensure_local_players(3);
    with_p3
        .rebind_with_swap(PlayerId(2), GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyK))
        .expect("bind K on P3 Action3");
    assert_eq!(
        with_p3.assign_pad_swap_for_actions(PlayerId(2), None, &game_policy),
        Err(RebindError::WouldStrand {
            player: PlayerId(2),
            action: GameAction::MoveUp,
        })
    );

    // Claiming an already-assigned pad 0 on P1 clears legacy duplicate owner P2.
    let mut dup_p1 = default_player_template(0);
    dup_p1.set_pad(Some(0));
    let mut dup_p2 = default_player_template(1);
    dup_p2.set_pad(Some(0));
    let mut dup = InputSettings::from_players(vec![dup_p1, dup_p2]);
    let deduped = dup
        .assign_pad_swap_for_actions(PlayerId::P1, Some(0), &game_policy)
        .expect("dedup duplicate owner");
    assert_eq!(deduped, Some(PlayerId::P2));
    assert_eq!(dup.pad_of(PlayerId::P1), Some(0));
    assert_eq!(dup.pad_of(PlayerId::P2), None);

    // reset_all_to_defaults keeps untouched materialized P3/P4 clean and unpersisted.
    let mut reset_check = InputSettings::default_two_player();
    reset_check.ensure_local_players(4);
    reset_check.reset_all_to_defaults();
    assert_eq!(reset_check.persisted_player_count(), 2, "untouched P3/P4 remain unpersisted after Reset All");
    assert!(!reset_check.player(PlayerId(2)).expect("P3").is_customized());
}

#[test]
fn pad_transfer_protects_secondary_actions_and_never_creates_duplicate_replacement_owners() {
    // Unscoped assign_pad_swap protects every bound non-Menu action (including Action2).
    let mut p1_secondary_pad_only = PlayerBindings::new();
    p1_secondary_pad_only.set_pad(Some(0));
    p1_secondary_pad_only.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyW));
    p1_secondary_pad_only.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::Space));
    p1_secondary_pad_only.bind(GameAction::Action2, PlayerSource::PadButton(GamepadButton::B));
    let mut strict = InputSettings::from_players(vec![p1_secondary_pad_only]);
    assert_eq!(
        strict.assign_pad_swap(PlayerId::P1, None),
        Err(RebindError::WouldStrand {
            player: PlayerId::P1,
            action: GameAction::Action2,
        })
    );
    // An explicit game policy that only uses MoveUp + Action1 may clear the pad safely.
    assert_eq!(
        strict.assign_pad_swap_for_actions(
            PlayerId::P1,
            None,
            &[GameAction::MoveUp, GameAction::Action1],
        ),
        Ok(None)
    );
    assert_eq!(strict.pad_of(PlayerId::P1), None);

    // Legacy duplicate on replacement pad: P1=0, P2=0, P3=2. Calling assign_pad_swap(P1, Some(2))
    // must never leave both P2 and P3 owning pad 0.
    let mut pad_only_p1 = PlayerBindings::new();
    pad_only_p1.set_pad(Some(0));
    pad_only_p1.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::A));
    let mut pad_only_p2 = PlayerBindings::new();
    pad_only_p2.set_pad(Some(0));
    pad_only_p2.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::A));
    let mut pad_only_p3 = PlayerBindings::new();
    pad_only_p3.set_pad(Some(2));
    pad_only_p3.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::A));
    let mut impossible = InputSettings::from_players(vec![pad_only_p1.clone(), pad_only_p2, pad_only_p3.clone()]);
    assert!(matches!(
        impossible.assign_pad_swap(PlayerId::P1, Some(2)),
        Err(RebindError::WouldStrand { .. })
    ));
    assert_eq!(impossible.pad_of(PlayerId::P1), Some(0));
    assert_eq!(impossible.pad_of(PlayerId::P2), Some(0));
    assert_eq!(impossible.pad_of(PlayerId(2)), Some(2));

    // When P2 has keyboard coverage while P3 is pad-only, P3 takes pad 0 and P2 drops to None
    // so both affected pads have strictly one owner.
    let mut kb_p2 = PlayerBindings::new();
    kb_p2.set_pad(Some(0));
    kb_p2.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::Enter));
    kb_p2.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::A));
    let mut solvable = InputSettings::from_players(vec![pad_only_p1, kb_p2, pad_only_p3]);
    assert_eq!(solvable.assign_pad_swap(PlayerId::P1, Some(2)), Ok(Some(PlayerId(2))));
    assert_eq!(solvable.pad_of(PlayerId::P1), Some(2));
    assert_eq!(solvable.pad_of(PlayerId(2)), Some(0));
    assert_eq!(solvable.pad_of(PlayerId::P2), None);

    // Duplicate-pad repair tries every feasible owner regardless of player ordering:
    // P1 (keyboard-covered) and P2 (pad-only) share pad 0; P3 (pad 2) claims pad 0 -> P2 gets pad 2, P1 gets None.
    let mut kb_p1 = PlayerBindings::new();
    kb_p1.set_pad(Some(0));
    kb_p1.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::Space));
    kb_p1.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::A));
    let mut pad_only_owner = PlayerBindings::new();
    pad_only_owner.set_pad(Some(0));
    pad_only_owner.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::A));
    let mut claimant_p3 = PlayerBindings::new();
    claimant_p3.set_pad(Some(2));
    claimant_p3.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::A));
    let mut ordered = InputSettings::from_players(vec![kb_p1, pad_only_owner, claimant_p3]);
    assert_eq!(ordered.assign_pad_swap(PlayerId(2), Some(0)), Ok(Some(PlayerId::P2)));
    assert_eq!(ordered.pad_of(PlayerId(2)), Some(0));
    assert_eq!(ordered.pad_of(PlayerId::P2), Some(2));
    assert_eq!(ordered.pad_of(PlayerId::P1), None);
}

#[test]
fn swapping_dual_bound_trigger_clears_remaining_trigger_alias_on_source_action() {
    let mut p1 = PlayerBindings::new();
    p1.set_pad(Some(0));
    p1.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::LeftTrigger));
    p1.bind(
        GameAction::Action1,
        PlayerSource::PadAxis(GamepadAxis::LeftTrigger, AxisDirection::Positive),
    );
    p1.bind(GameAction::Action2, PlayerSource::PadButton(GamepadButton::B));
    let mut settings = InputSettings::from_players(vec![p1]);

    // Rebinding Action1 to B moves digital LeftTrigger to Action2 and MUST clear Action1's analog LT alias.
    let outcome = settings
        .rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::PadButton(GamepadButton::B))
        .expect("swap succeeds");
    assert_eq!(outcome.swapped_with, Some((PlayerId::P1, GameAction::Action2)));
    let p1_after = settings.player(PlayerId::P1).expect("P1");
    assert_eq!(p1_after.bindings(GameAction::Action1), &[PlayerSource::PadButton(GamepadButton::B)]);
    assert_eq!(
        p1_after.bindings(GameAction::Action2),
        &[PlayerSource::PadButton(GamepadButton::LeftTrigger)]
    );
}

#[test]
fn ensure_local_players_promotes_untouched_empty_remote_placeholders_cleanly() {
    let mut settings = InputSettings::default_two_player();
    // Remote seats created first, then local players requested: untouched P3/P4
    // EmptyRemote placeholders must be promoted into collision-safe local templates.
    settings.ensure_players(4);
    settings.assign_pad_swap(PlayerId::P1, Some(2)).expect("P1 claims pad 2");
    let _ = settings.take_dirty();

    settings.ensure_local_players(4);
    assert!(!settings.is_dirty(), "promotion must stay clean");
    assert_eq!(settings.persisted_player_count(), 2, "promoted slots stay unpersisted");
    let p3 = settings.player(PlayerId(2)).expect("P3");
    let p4 = settings.player(PlayerId(3)).expect("P4");
    assert_eq!(p3.slot_origin(), crate::SlotOrigin::LocalTemplate);
    assert_eq!(p3.pad(), None, "pad 2 collision with P1 suppressed cleanly");
    assert!(p3.bindings(GameAction::Action1).contains(&PlayerSource::PadButton(GamepadButton::A)));
    assert_eq!(p4.slot_origin(), crate::SlotOrigin::LocalTemplate);
    assert_eq!(p4.pad(), Some(3));
    assert!(p4.bindings(GameAction::Action1).contains(&PlayerSource::PadButton(GamepadButton::A)));

    // Single-player P1 using ArrowUp: appending P2 via ensure_local_players(2)
    // omits ArrowUp from P2 while keeping non-conflicting template keys intact.
    let mut p1_arrows = PlayerBindings::new();
    p1_arrows.set_pad(Some(0));
    p1_arrows.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::ArrowUp));
    p1_arrows.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::Space));
    let mut single_append = InputSettings::from_players(vec![p1_arrows.clone()]);
    single_append.ensure_local_players(2);
    let p2_appended = single_append.player(PlayerId::P2).expect("appended P2");
    assert!(
        !p2_appended.bindings(GameAction::MoveUp).contains(&PlayerSource::Keyboard(KeyCode::ArrowUp)),
        "appended P2 must not duplicate P1's ArrowUp"
    );
    assert!(
        p2_appended.bindings(GameAction::MoveDown).contains(&PlayerSource::Keyboard(KeyCode::ArrowDown)),
        "non-conflicting P2 keyboard defaults survive"
    );
    assert!(
        p2_appended.bindings(GameAction::Menu).contains(&PlayerSource::Keyboard(KeyCode::Escape)),
        "reserved Menu Escape survives"
    );

    // Same shared-control collision check when promoting an untouched EmptyRemote placeholder.
    let mut single_promote = InputSettings::from_players(vec![p1_arrows]);
    single_promote.ensure_players(2);
    single_promote.ensure_local_players(2);
    let p2_promoted = single_promote.player(PlayerId::P2).expect("promoted P2");
    assert!(
        !p2_promoted.bindings(GameAction::MoveUp).contains(&PlayerSource::Keyboard(KeyCode::ArrowUp)),
        "promoted P2 must not duplicate P1's ArrowUp"
    );
    assert!(
        p2_promoted.bindings(GameAction::MoveDown).contains(&PlayerSource::Keyboard(KeyCode::ArrowDown))
    );
}

#[test]
fn trigger_alias_swap_succeeds_regardless_of_digital_and_analog_insertion_order() {
    for digital_first in [true, false] {
        let mut p1 = crate::default_player_template(0);
        if digital_first {
            p1.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::LeftTrigger));
            p1.bind(GameAction::Action1, PlayerSource::PadAxis(GamepadAxis::LeftTrigger, AxisDirection::Positive));
        } else {
            p1.bind(GameAction::Action1, PlayerSource::PadAxis(GamepadAxis::LeftTrigger, AxisDirection::Positive));
            p1.bind(GameAction::Action1, PlayerSource::PadButton(GamepadButton::LeftTrigger));
        }
        let mut settings = InputSettings::from_players(vec![p1, crate::default_player_template(1)]);
        let outcome = settings
            .rebind_with_swap(
                PlayerId::P1,
                GameAction::MoveUp,
                PlayerSource::PadAxis(GamepadAxis::LeftTrigger, AxisDirection::Positive),
            )
            .expect("swap LeftStickY+ with analog LeftTrigger in either alias order");
        assert_eq!(outcome.swapped_with, Some((PlayerId::P1, GameAction::Action1)));
        let p1_after = settings.player(PlayerId::P1).expect("P1");
        assert!(p1_after.bindings(GameAction::MoveUp).contains(&PlayerSource::PadAxis(GamepadAxis::LeftTrigger, AxisDirection::Positive)));
        assert!(p1_after.bindings(GameAction::Action1).contains(&PlayerSource::PadAxis(GamepadAxis::LeftStickY, AxisDirection::Positive)));
        assert!(p1_after.bindings(GameAction::Action1).contains(&PlayerSource::PadButton(GamepadButton::A)));
    }
}

#[test]
fn confirming_analog_trigger_cleans_same_action_button_alias() {
    let analog = PlayerSource::PadAxis(GamepadAxis::RightTrigger, AxisDirection::Positive);
    let digital = PlayerSource::PadButton(GamepadButton::RightTrigger);

    for combined in [false, true] {
        let mut p1 = crate::default_player_template(0);
        p1.bind(GameAction::MoveRight, digital);
        p1.bind(GameAction::MoveRight, analog);
        let mut settings = InputSettings::from_players(vec![p1, crate::default_player_template(1)]);
        let _ = settings.take_dirty();

        if combined {
            settings
                .assign_pad_and_rebind(PlayerId::P1, 0, GameAction::MoveRight, analog)
                .expect("confirm analog trigger via assign_pad_and_rebind");
        } else {
            settings
                .rebind_with_swap(PlayerId::P1, GameAction::MoveRight, analog)
                .expect("confirm analog trigger via rebind_with_swap");
        }

        assert!(settings.take_dirty(), "alias cleanup must mark settings dirty");
        let bindings = settings.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveRight);
        assert!(bindings.contains(&analog));
        assert!(!bindings.contains(&digital), "button alias must be removed");

        let mut handler = InputHandler::new();
        handler.queue_event(InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightTrigger, 0.6));
        handler.queue_event(InputEvent::GamepadButtonPressed(0, GamepadButton::RightTrigger));
        handler.process_queued_events();
        assert!((settings.move_x(PlayerId::P1, &handler) - 0.6).abs() < 0.01);
    }
}

/// Player two's own defaults for a game whose player one holds the arrows.
fn defaults_off_the_arrows() -> PlayerBindings {
    let mut defaults = crate::default_player_template(1);
    for (action, engines, games) in [
        (GameAction::MoveUp, KeyCode::ArrowUp, KeyCode::KeyI),
        (GameAction::MoveDown, KeyCode::ArrowDown, KeyCode::KeyK),
    ] {
        defaults.unbind(action, &PlayerSource::Keyboard(engines));
        defaults.bind(action, PlayerSource::Keyboard(games));
    }
    defaults
}

#[test]
fn a_reset_to_a_games_defaults_passes_where_the_engines_would_take_the_other_players_key() {
    let aim = GameAction::Custom(1);
    let mut settings = InputSettings::default_two_player();
    *settings.player_mut(PlayerId::P2).expect("P2") = defaults_off_the_arrows();
    settings.player_mut(PlayerId::P1).expect("P1").bind(aim, PlayerSource::Keyboard(KeyCode::ArrowUp));
    settings.rebind_with_swap(PlayerId::P2, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyU)).expect("free");

    let required = [aim, GameAction::MoveUp];
    assert!(settings.clone().reset_player_to_defaults_for_actions(PlayerId::P2, &required).is_err());
    settings.reset_player_to(PlayerId::P2, defaults_off_the_arrows(), &required).expect("nothing is in the way");

    assert_eq!(settings.prompt_label(PlayerId::P2, GameAction::MoveUp), "I");
    assert_eq!(settings.prompt_label(PlayerId::P1, aim), "UP", "player one keeps the key");
    let recorded = settings.collected_edit_ops();
    assert!(
        matches!(recorded.last(), Some(crate::InputEditOp::ReplacePlayer { player: PlayerId::P2, .. })),
        "a recovered save replays what the reset left: {recorded:?}"
    );
}

#[test]
fn a_reset_of_everyone_gives_players_past_the_games_defaults_the_engines() {
    let mut settings = InputSettings::from_players((0..3).map(crate::default_player_template).collect());
    let third = PlayerId(2);
    settings.player_mut(third).expect("P3").bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyI));
    settings.assign_pad_swap(PlayerId::P1, Some(2)).expect("swapped with P3");
    settings.reset_all_to(&[crate::default_player_template(0), defaults_off_the_arrows()]);
    assert_eq!(settings.prompt_label(PlayerId::P1, GameAction::MoveUp), "W");
    assert_eq!(settings.prompt_label(PlayerId::P2, GameAction::MoveUp), "I");
    assert!(!settings.player(third).expect("P3").is_driven_by(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyI)));
    assert_eq!([PlayerId::P1, PlayerId::P2, third].map(|player| settings.pad_of(player)), [Some(0), Some(1), Some(2)]);
}

#[test]
fn a_games_own_aim_is_the_stick_past_its_dead_zone_and_the_keys_otherwise() {
    let aim = [0, 1, 2, 3].map(GameAction::Custom);
    let mut settings = InputSettings::default_two_player();
    let player = settings.player_mut(PlayerId::P1).expect("P1");
    player.bind(aim[3], PlayerSource::Keyboard(KeyCode::KeyT));
    player.bind(aim[1], PlayerSource::PadAxis(GamepadAxis::RightStickX, AxisDirection::Positive));

    let mut handler = InputHandler::new();
    let mut held = |event| {
        handler.queue_event(event);
        handler.process_queued_events();
        settings.aim(PlayerId::P1, aim, 0.5, &handler)
    };
    let pushed = |amount| InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, amount);
    assert_eq!(held(InputEvent::KeyPressed(KeyCode::KeyT)), (0.0, 1.0));
    assert_eq!(held(pushed(0.3)), (0.0, 1.0), "a drifting stick turns nothing");
    assert_eq!(held(pushed(0.9)), (0.9, 0.0), "a pushed stick is the aim");
    assert_eq!(held(pushed(0.0)), (0.0, 1.0));
}
