//! Regression tests for remote move-axis crossing order, release aim clearing, and
//! independent analog aim tracking without `REMOTE_ACTION_AIM_HOLD`.

use super::{RemotePlayerState, REMOTE_ACTION_1, REMOTE_ACTION_AIM_HOLD};
use crate::gamepad::AxisDirection;
use crate::input_mapping::{GameAction, AXIS_ACTIVATION_THRESHOLD};

#[test]
fn opposite_move_axis_crossings_in_one_frame_report_only_latest_direction() {
    let mut state = RemotePlayerState::default();
    state.apply_update(0, -0.8, -0.8);
    state.apply_update(0, 0.8, 0.8);
    assert!(state.move_x_just_activated(AxisDirection::Positive, AXIS_ACTIVATION_THRESHOLD));
    assert!(!state.move_x_just_activated(AxisDirection::Negative, AXIS_ACTIVATION_THRESHOLD));
    assert!(state.move_y_just_activated(AxisDirection::Positive, AXIS_ACTIVATION_THRESHOLD));
    assert!(!state.move_y_just_activated(AxisDirection::Negative, AXIS_ACTIVATION_THRESHOLD));

    state.clear_frame_state();
    state.apply_update(0, 0.0, 0.0);
    state.clear_frame_state();

    state.apply_update(0, 0.8, 0.8);
    state.apply_update(0, -0.8, -0.8);
    state.apply_update(0, 0.0, 0.0);
    assert!(state.move_x_just_activated(AxisDirection::Negative, AXIS_ACTIVATION_THRESHOLD));
    assert!(!state.move_x_just_activated(AxisDirection::Positive, AXIS_ACTIVATION_THRESHOLD));
    assert!(state.move_y_just_activated(AxisDirection::Negative, AXIS_ACTIVATION_THRESHOLD));
    assert!(!state.move_y_just_activated(AxisDirection::Positive, AXIS_ACTIVATION_THRESHOLD));
}

#[test]
fn move_axis_reversals_and_neutral_reentry_from_active_axis_report_latest_crossing() {
    let mut state = RemotePlayerState::default();
    state.apply_update(0, 0.8, 0.8);
    state.clear_frame_state();

    state.apply_update(0, -0.8, -0.8);
    state.apply_update(0, 0.8, 0.8);
    assert!(state.move_x_just_activated(AxisDirection::Positive, AXIS_ACTIVATION_THRESHOLD));
    assert!(!state.move_x_just_activated(AxisDirection::Negative, AXIS_ACTIVATION_THRESHOLD));
    assert!(state.move_y_just_activated(AxisDirection::Positive, AXIS_ACTIVATION_THRESHOLD));
    assert!(!state.move_y_just_activated(AxisDirection::Negative, AXIS_ACTIVATION_THRESHOLD));

    state.clear_frame_state();
    state.apply_update(0, 0.0, 0.0);
    state.apply_update(0, 0.8, 0.8);
    assert!(state.move_x_just_activated(AxisDirection::Positive, AXIS_ACTIVATION_THRESHOLD));
    assert!(!state.move_x_just_activated(AxisDirection::Negative, AXIS_ACTIVATION_THRESHOLD));
    assert!(state.move_y_just_activated(AxisDirection::Positive, AXIS_ACTIVATION_THRESHOLD));
    assert!(!state.move_y_just_activated(AxisDirection::Negative, AXIS_ACTIVATION_THRESHOLD));
}

#[test]
fn nonzero_release_aim_snapshot_clears_on_next_idle_frame() {
    let aim_actions = [
        GameAction::Custom(0),
        GameAction::Custom(1),
        GameAction::Custom(2),
        GameAction::Custom(3),
    ];
    let mut state = RemotePlayerState::default();
    state.apply_axes_update(REMOTE_ACTION_AIM_HOLD, 0.0, 0.0, 0.5, 0.0);
    state.clear_frame_state();

    state.apply_axes_update(0, 0.0, 0.0, 1.0, 0.0);
    assert_eq!(state.release_aim(), Some((1.0, 0.0)));
    assert_eq!(state.aim(aim_actions), (1.0, 0.0));

    state.clear_frame_state();
    assert_eq!(state.aim(aim_actions), (0.0, 0.0));
    assert_eq!(state.previous_aim(), None);
}

#[test]
fn analog_aim_without_aim_hold_is_preserved_across_grip_release() {
    let aim_actions = [
        GameAction::Custom(0),
        GameAction::Custom(1),
        GameAction::Custom(2),
        GameAction::Custom(3),
    ];
    let mut state = RemotePlayerState::default();
    state.apply_axes_update(REMOTE_ACTION_1, 0.0, 0.0, 1.0, 0.0);
    state.clear_frame_state();

    state.apply_axes_update(REMOTE_ACTION_1, 0.0, 0.0, 0.0, 1.0);
    state.apply_axes_update(0, 0.0, 0.0, 0.0, 0.0);
    assert_eq!(
        state.combined_hold_release_aim(GameAction::Action1, aim_actions),
        Some((0.0, 1.0))
    );
}

#[test]
fn digital_diagonal_release_matches_input_settings_precedence() {
    let aim_actions = [
        GameAction::Custom(0),
        GameAction::Custom(1),
        GameAction::Custom(2),
        GameAction::Custom(3),
    ];
    let [aim_left, _, _, aim_up] = super::REMOTE_ACTION_CUSTOM;
    let settings = crate::player::InputSettings::default_two_player();
    let run_pair = |sequence: &[u32]| {
        let mut input = crate::input_handler::InputHandler::new();
        input.queue_event(crate::input_handler::InputEvent::RemotePlayerUpdated {
            player: crate::player::PlayerId::P2,
            action_mask: REMOTE_ACTION_1 | aim_left | aim_up,
            move_x: 0.0,
            move_y: 0.0,
        });
        input.process_queued_events();
        input.end_frame();
        for &mask in sequence {
            input.queue_event(crate::input_handler::InputEvent::RemotePlayerUpdated {
                player: crate::player::PlayerId::P2,
                action_mask: mask,
                move_x: 0.0,
                move_y: 0.0,
            });
        }
        input.process_queued_events();
        let merged = settings.combined_hold_release_aim(
            crate::player::PlayerId::P2,
            GameAction::Action1,
            aim_actions,
            0.5,
            &input,
        );
        let remote_only = input
            .remote_players()
            .player(crate::player::PlayerId::P2)
            .expect("P2")
            .combined_hold_release_aim(GameAction::Action1, aim_actions);
        (merged, remote_only)
    };

    // Releasing both directions before Grip retains the diagonal on both paths.
    assert_eq!(
        run_pair(&[REMOTE_ACTION_1 | aim_up, REMOTE_ACTION_1, 0]),
        (Some((-1.0, 1.0)), Some((-1.0, 1.0))),
    );
    // Keeping Up held through Grip release narrows both paths to Up.
    assert_eq!(
        run_pair(&[REMOTE_ACTION_1 | aim_up, aim_up]),
        (Some((0.0, 1.0)), Some((0.0, 1.0))),
    );
}
