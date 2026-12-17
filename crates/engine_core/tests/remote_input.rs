//! Headless game-loop integration tests for remote player input and room cues.

use engine_core::prelude::{
    Game, GameAction, GameConfig, GameContext, MenuInput, PauseAction, PauseMenu, PlayerId,
    RoomCue, Vec2, REMOTE_ACTION_1, REMOTE_ACTION_CANCEL, REMOTE_ACTION_MENU,
    REMOTE_ACTION_MOVE_DOWN, REMOTE_ACTION_MOVE_UP,
};
use engine_core::test_support::GameHarness;
use input::{InputEvent, InputHandler, InputSettings};

#[derive(Default)]
struct RemoteProbeGame {
    player_two_move_y_history: Vec<f32>,
    player_four_action_edges: Vec<bool>,
    cue_emitted: bool,
}

impl Game for RemoteProbeGame {
    fn init(&mut self, ctx: &mut GameContext) {
        ctx.players.ensure_players(4);
    }

    fn update(&mut self, ctx: &mut GameContext) {
        self.player_two_move_y_history
            .push(ctx.players.move_y(PlayerId::P2, ctx.input));
        let player_four_pressed =
            ctx.players.just_activated(PlayerId(3), GameAction::Action1, ctx.input);
        self.player_four_action_edges.push(player_four_pressed);
        if player_four_pressed {
            ctx.emit_room_cue(&RoomCue::haptic(PlayerId(3), "hit"));
            self.cue_emitted = true;
        }
    }
}

#[test]
fn test_headless_game_receives_remote_player_input_and_times_out_silent_seats() {
    let mut harness = GameHarness::new(RemoteProbeGame::default(), GameConfig::new("RemoteProbe"));

    // Frame 1: P2 holds remote MoveUp, P4 presses Action1.
    harness.step(
        0.1,
        &[
            InputEvent::RemotePlayerUpdated {
                player: PlayerId::P2,
                action_mask: REMOTE_ACTION_MOVE_UP,
                move_x: 0.0,
                move_y: 0.0,
            },
            InputEvent::RemotePlayerUpdated {
                player: PlayerId(3),
                action_mask: REMOTE_ACTION_1,
                move_x: 0.0,
                move_y: 0.0,
            },
        ],
    );

    // Frame 2: P2 stays silent for 0.3s (still below 0.5s timeout), P4 stays held (no edge).
    harness.step(0.3, &[]);

    // Frame 3: another 0.25s silence (total 0.55s >= 0.5s) auto-releases both seats.
    harness.step(0.25, &[]);

    let game = harness.game();
    assert_eq!(game.player_two_move_y_history, vec![1.0, 1.0, 0.0]);
    assert_eq!(game.player_four_action_edges, vec![true, false, false]);
    assert!(game.cue_emitted);
}

#[test]
fn test_remote_controller_can_open_navigate_confirm_and_cancel_pause_menu() {
    let settings = InputSettings::default_two_player();
    let mut input = InputHandler::new();
    let mut pause_menu = PauseMenu::new();
    let window_size = Vec2::new(800.0, 600.0);

    // Remote P2 opens the pause menu with Menu.
    input.queue_event(InputEvent::RemotePlayerUpdated {
        player: PlayerId::P2,
        action_mask: REMOTE_ACTION_MENU,
        move_x: 0.0,
        move_y: 0.0,
    });
    input.process_queued_events();
    assert_eq!(
        pause_menu.update(&settings, &input, window_size),
        PauseAction::Idle
    );
    assert!(pause_menu.is_active());
    input.end_frame();

    // Remote P2 navigates down via MoveDown and confirms Restart via Action1.
    input.queue_event(InputEvent::RemotePlayerUpdated {
        player: PlayerId::P2,
        action_mask: REMOTE_ACTION_MOVE_DOWN,
        move_x: 0.0,
        move_y: 0.0,
    });
    input.process_queued_events();
    assert_eq!(
        pause_menu.update(&settings, &input, window_size),
        PauseAction::Idle
    );
    input.end_frame();

    input.queue_event(InputEvent::RemotePlayerUpdated {
        player: PlayerId::P2,
        action_mask: REMOTE_ACTION_1,
        move_x: 0.0,
        move_y: 0.0,
    });
    input.process_queued_events();
    assert_eq!(
        pause_menu.update(&settings, &input, window_size),
        PauseAction::Restart
    );
    assert!(!pause_menu.is_active());
    input.end_frame();

    // Re-open with Menu, navigate with analog stick crossing, then back out with Cancel.
    input.queue_event(InputEvent::RemotePlayerUpdated {
        player: PlayerId::P2,
        action_mask: REMOTE_ACTION_MENU,
        move_x: 0.0,
        move_y: 0.0,
    });
    input.process_queued_events();
    pause_menu.update(&settings, &input, window_size);
    assert!(pause_menu.is_active());
    input.end_frame();

    input.queue_event(InputEvent::RemotePlayerUpdated {
        player: PlayerId::P2,
        action_mask: 0,
        move_x: 0.0,
        move_y: -0.8,
    });
    input.process_queued_events();
    let stick_menu_input = MenuInput::read(&input);
    assert!(stick_menu_input.down);
    assert!(!stick_menu_input.up);
    pause_menu.update(&settings, &input, window_size);
    input.end_frame();

    input.queue_event(InputEvent::RemotePlayerUpdated {
        player: PlayerId::P2,
        action_mask: REMOTE_ACTION_CANCEL,
        move_x: 0.0,
        move_y: 0.0,
    });
    input.process_queued_events();
    assert_eq!(
        pause_menu.update(&settings, &input, window_size),
        PauseAction::Resumed
    );
    assert!(!pause_menu.is_active());
}
