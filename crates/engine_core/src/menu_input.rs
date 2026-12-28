//! Shared menu-screen input: one frame's navigation signals plus wraparound
//! list navigation.
//!
//! Every arcade game's title/select screens read the same four signals
//! (up, down, confirm, back) and move a cursor through a wrapping list.
//! Signals come from the keyboard (W/↑, S/↓, Space/Enter/NumpadEnter, Escape) and from
//! **every connected gamepad** (dpad / left stick, A or Start, B) — menus
//! don't care which player navigates. The engine owns that mechanism; games
//! own what each screen and selection *means*.
//!
//! ```no_run
//! use engine_core::prelude::*;
//!
//! # fn update(ctx: &mut GameContext, selection: u8) {
//! let input = MenuInput::read(ctx.input);
//! let selection = input.navigate(selection, 3);
//! if input.confirm { /* enter the selected item */ }
//! if input.back { /* return to the previous screen */ }
//! # }
//! ```

use input::{GameAction, GamepadButton, GamepadState, InputHandler, MenuStickDirection};
use winit::keyboard::KeyCode;

/// One frame's worth of menu signals, read once per screen update.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuInput {
    /// W/ArrowUp, or any pad's DPadUp / left-stick-up edge, was just pressed.
    pub up: bool,
    /// S/ArrowDown, or any pad's DPadDown / left-stick-down edge, was just pressed.
    pub down: bool,
    /// Space/Enter/NumpadEnter, or any pad's A or Start, was just pressed.
    pub confirm: bool,
    /// Escape, or any pad's B, was just pressed.
    pub back: bool,
}

impl MenuInput {
    /// Read this frame's menu signals from the input handler (keyboard plus
    /// every connected gamepad and remote party-room controller).
    pub fn read(input: &InputHandler) -> Self {
        Self::read_first_seats(input, usize::MAX)
    }

    /// [`read`](Self::read), hearing only the party-room guests in the room's first `seats` seats:
    /// a game whose room is larger than its two-player modes keeps the rest off their menus.
    #[must_use]
    pub fn read_first_seats(input: &InputHandler, seats: usize) -> Self {
        let mut menu = Self {
            up: input.is_key_just_pressed(KeyCode::ArrowUp)
                || input.is_key_just_pressed(KeyCode::KeyW),
            down: input.is_key_just_pressed(KeyCode::ArrowDown)
                || input.is_key_just_pressed(KeyCode::KeyS),
            confirm: input.is_key_just_pressed(KeyCode::Space)
                || input.is_key_just_pressed(KeyCode::Enter)
                || input.is_key_just_pressed(KeyCode::NumpadEnter),
            back: input.is_key_just_pressed(KeyCode::Escape),
        };
        for (_, pad) in input.gamepads().iter() {
            menu.up |= pad_up(pad);
            menu.down |= pad_down(pad);
            menu.confirm |= pad.is_button_just_pressed(GamepadButton::A)
                || pad.is_button_just_pressed(GamepadButton::Start);
            menu.back |= pad.is_button_just_pressed(GamepadButton::B);
        }
        for (_, remote_state) in input.remote_players().iter().filter(|(player, _)| player.index() < seats) {
            menu.up |= remote_state.is_action_just_activated(GameAction::MoveUp)
                || remote_state.menu_direction_just_activated(MenuStickDirection::Up);
            menu.down |= remote_state.is_action_just_activated(GameAction::MoveDown)
                || remote_state.menu_direction_just_activated(MenuStickDirection::Down);
            menu.confirm |= remote_state.is_action_just_activated(GameAction::Action1)
                || remote_state.is_action_just_activated(GameAction::Menu);
            menu.back |= remote_state.is_action_just_activated(GameAction::Action2)
                || remote_state.is_action_just_activated(GameAction::Cancel);
        }
        menu.with_on_screen_controls(input)
    }

    /// Local-only menu navigation for Settings / Pause overlays: reads local
    /// keyboard, connected local gamepads and the on-screen controls, never inspects `remote_players()`,
    /// and excludes `GamepadButton::Start` from `confirm` so `Start` remains
    /// exclusively reserved for Pause/Cancel.
    #[must_use]
    pub fn read_local(input: &InputHandler) -> Self {
        let mut menu = Self {
            up: input.is_key_just_pressed(KeyCode::ArrowUp)
                || input.is_key_just_pressed(KeyCode::KeyW),
            down: input.is_key_just_pressed(KeyCode::ArrowDown)
                || input.is_key_just_pressed(KeyCode::KeyS),
            confirm: input.is_key_just_pressed(KeyCode::Space)
                || input.is_key_just_pressed(KeyCode::Enter)
                || input.is_key_just_pressed(KeyCode::NumpadEnter),
            back: input.is_key_just_pressed(KeyCode::Escape),
        };
        for (_, pad) in input.gamepads().iter() {
            menu.up |= pad_up(pad);
            menu.down |= pad_down(pad);
            menu.confirm |= pad.is_button_just_pressed(GamepadButton::A);
            menu.back |= pad.is_button_just_pressed(GamepadButton::B);
        }
        menu.with_on_screen_controls(input)
    }

    /// Add the on-screen controls, which are this machine's own. Their Menu button is Back
    /// here and Pause in play; a phone controller's confirms, but it has a Back of its own.
    fn with_on_screen_controls(mut self, input: &InputHandler) -> Self {
        let controls = input.touches().controls();
        self.up |= controls.is_action_just_activated(GameAction::MoveUp)
            || controls.menu_direction_just_activated(MenuStickDirection::Up);
        self.down |= controls.is_action_just_activated(GameAction::MoveDown)
            || controls.menu_direction_just_activated(MenuStickDirection::Down);
        self.confirm |= controls.is_action_just_activated(GameAction::Action1);
        self.back |= controls.is_action_just_activated(GameAction::Menu);
        self
    }

    /// Whether this machine confirmed a title row: [`read_local`](Self::read_local)'s confirm, or a
    /// local pad's Start, which a title screen has no pause to reserve it for. For the rows a
    /// Party Room guest must not reach. Never inspects `remote_players()`.
    #[must_use]
    pub fn read_local_title_confirm(input: &InputHandler) -> bool {
        Self::read_local(input).confirm || Self::read_local_start_pressed(input)
    }

    /// Local-only horizontal step (`-1`, `0`, or `+1`) for sliders and cycle rows.
    /// Never inspects `remote_players()`.
    #[must_use]
    pub fn read_local_horizontal(input: &InputHandler) -> i8 {
        let mut left = input.is_key_just_pressed(KeyCode::ArrowLeft)
            || input.is_key_just_pressed(KeyCode::KeyA);
        let mut right = input.is_key_just_pressed(KeyCode::ArrowRight)
            || input.is_key_just_pressed(KeyCode::KeyD);
        for (_, pad) in input.gamepads().iter() {
            left |= pad_left(pad);
            right |= pad_right(pad);
        }
        let controls = input.touches().controls();
        left |= controls.is_action_just_activated(GameAction::MoveLeft)
            || controls.menu_direction_just_activated(MenuStickDirection::Left);
        right |= controls.is_action_just_activated(GameAction::MoveRight)
            || controls.menu_direction_just_activated(MenuStickDirection::Right);
        (right as i8) - (left as i8)
    }

    /// Local-only tab switch delta (`-1`, `0`, or `+1`) from `LB`/`RB`,
    /// `PageUp`/`PageDown`, and `Shift+Tab`/`Tab`. Never inspects `remote_players()`.
    #[must_use]
    pub fn read_local_tab_delta(input: &InputHandler) -> i8 {
        let shift = input.is_key_pressed(KeyCode::ShiftLeft)
            || input.is_key_pressed(KeyCode::ShiftRight);
        let tab = input.is_key_just_pressed(KeyCode::Tab);
        let mut prev = (tab && shift) || input.is_key_just_pressed(KeyCode::PageUp);
        let mut next = (tab && !shift) || input.is_key_just_pressed(KeyCode::PageDown);
        for (_, pad) in input.gamepads().iter() {
            prev |= pad.is_button_just_pressed(GamepadButton::LeftBumper);
            next |= pad.is_button_just_pressed(GamepadButton::RightBumper);
        }
        (next as i8) - (prev as i8)
    }

    /// Keep the last local menu device through quiet frames. A connected
    /// controller alone must not displace keyboard instructions.
    #[cfg(feature = "player-menu")]
    pub(crate) fn gamepad_hint(input: &InputHandler, previous: bool) -> bool {
        if !input.keyboard().just_pressed_keys().is_empty()
            || input.mouse().any_button_just_pressed()
        {
            return false;
        }
        input.gamepads().iter().any(|(_, pad)| {
            previous
                || pad_up(pad)
                || pad_down(pad)
                || pad_left(pad)
                || pad_right(pad)
                || pad.just_pressed_buttons().iter().any(|button| {
                    matches!(
                        button,
                        GamepadButton::A
                            | GamepadButton::B
                            | GamepadButton::Start
                            | GamepadButton::LeftBumper
                            | GamepadButton::RightBumper
                    )
                })
        })
    }

    /// Whether any local connected gamepad just pressed `GamepadButton::Start`.
    /// Never inspects `remote_players()`.
    #[must_use]
    pub fn read_local_start_pressed(input: &InputHandler) -> bool {
        input
            .gamepads()
            .iter()
            .any(|(_, pad)| pad.is_button_just_pressed(GamepadButton::Start))
    }

    /// Move `current` through a `count`-item list with wraparound.
    /// `up` takes precedence when both directions fire on the same frame.
    pub fn navigate(&self, current: u8, count: u8) -> u8 {
        if count == 0 {
            return 0;
        }
        if self.up {
            if current == 0 { count - 1 } else { current - 1 }
        } else if self.down {
            (current + 1) % count
        } else {
            current
        }
    }
}

/// Pad "up" edge: DPadUp just pressed, or the left stick's Schmitt-trigger menu
/// direction just entered Up (stick Y positive = up).
fn pad_up(pad: &GamepadState) -> bool {
    pad.is_button_just_pressed(GamepadButton::DPadUp)
        || pad.left_stick_menu_just_activated(MenuStickDirection::Up)
}

/// Pad "down" edge: DPadDown just pressed, or the left stick's Schmitt-trigger menu
/// direction just entered Down.
fn pad_down(pad: &GamepadState) -> bool {
    pad.is_button_just_pressed(GamepadButton::DPadDown)
        || pad.left_stick_menu_just_activated(MenuStickDirection::Down)
}

fn pad_left(pad: &GamepadState) -> bool {
    pad.is_button_just_pressed(GamepadButton::DPadLeft)
        || pad.left_stick_menu_just_activated(MenuStickDirection::Left)
}

fn pad_right(pad: &GamepadState) -> bool {
    pad.is_button_just_pressed(GamepadButton::DPadRight)
        || pad.left_stick_menu_just_activated(MenuStickDirection::Right)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::frame;
    use input::{GamepadAxis, InputEvent};

    fn keys(up: bool, down: bool) -> MenuInput {
        MenuInput { up, down, confirm: false, back: false }
    }

    #[test]
    fn navigate_wraps_prefers_up_and_survives_an_empty_list() {
        for (up, down, current, count, expected, why) in [
            (true, false, 0, 3, 2, "up from the top wraps to the last row"),
            (false, true, 2, 3, 0, "down from the bottom wraps to the first row"),
            (false, false, 1, 3, 1, "no input holds the row"),
            (true, true, 1, 3, 0, "up wins over down on the same frame"),
            (true, false, 0, 0, 0, "an empty list must not underflow `count - 1`"),
            (false, true, 0, 0, 0, "an empty list must not wrap either"),
        ] {
            assert_eq!(keys(up, down).navigate(current, count), expected, "{why}");
        }
    }

    #[test]
    fn held_stick_scrolls_once_and_every_pad_drives_menus_alongside_the_keyboard() {
        let mut handler = InputHandler::new();

        // Frame 1: pad 1's stick pushed up — the EDGE fires (not just pad 0).
        frame(&mut handler, &[InputEvent::GamepadAxisUpdated(1, GamepadAxis::LeftStickY, 0.9)]);
        assert!(MenuInput::read(&handler).up);

        // Frame 2: stick still held — no repeat, a menu scrolls one row per push.
        frame(&mut handler, &[InputEvent::GamepadAxisUpdated(1, GamepadAxis::LeftStickY, 0.9)]);
        assert!(!MenuInput::read(&handler).up);

        // Frame 3: stick pushed down — the down edge fires, up stays clear.
        frame(&mut handler, &[InputEvent::GamepadAxisUpdated(1, GamepadAxis::LeftStickY, -0.9)]);
        let input = MenuInput::read(&handler);
        assert_eq!((input.up, input.down), (false, true));

        // Frame 4: dpad on pad 1 navigates; A on pad 0 confirms and B on pad 1
        // backs out in the same frame — every connected pad counts.
        frame(&mut handler, &[
            InputEvent::GamepadAxisUpdated(1, GamepadAxis::LeftStickY, 0.0),
            InputEvent::GamepadButtonPressed(1, GamepadButton::DPadDown),
            InputEvent::GamepadButtonPressed(0, GamepadButton::A),
            InputEvent::GamepadButtonPressed(1, GamepadButton::B),
        ]);
        let input = MenuInput::read(&handler);
        assert_eq!(input, MenuInput { up: false, down: true, confirm: true, back: true });

        // Frame 5: released dpad no longer navigates; the numpad's Enter
        // confirms like the main Enter, with an idle pad still connected.
        frame(&mut handler, &[
            InputEvent::GamepadButtonReleased(1, GamepadButton::DPadDown),
            InputEvent::GamepadButtonReleased(0, GamepadButton::A),
            InputEvent::GamepadButtonReleased(1, GamepadButton::B),
            InputEvent::KeyPressed(KeyCode::NumpadEnter),
        ]);
        let input = MenuInput::read(&handler);
        assert_eq!(input, MenuInput { up: false, down: false, confirm: true, back: false });

        // Frame 6: keyboard W with the idle pad connected reads as plain up.
        frame(&mut handler, &[
            InputEvent::KeyReleased(KeyCode::NumpadEnter),
            InputEvent::KeyPressed(KeyCode::KeyW),
        ]);
        let input = MenuInput::read(&handler);
        assert_eq!(input, MenuInput { up: true, down: false, confirm: false, back: false });
    }

    #[test]
    fn local_helpers_ignore_remote_players_and_exclude_start_from_confirm() {
        let mut handler = InputHandler::new();
        frame(
            &mut handler,
            &[
                InputEvent::RemotePlayerUpdated {
                    player: input::PlayerId::P2,
                    action_mask: input::REMOTE_ACTION_1
                        | input::REMOTE_ACTION_MOVE_UP
                        | input::REMOTE_ACTION_MOVE_LEFT
                        | input::REMOTE_ACTION_MENU,
                    move_x: -1.0,
                    move_y: 1.0,
                },
                InputEvent::GamepadButtonPressed(0, GamepadButton::Start),
            ],
        );
        let local = MenuInput::read_local(&handler);
        assert!(!local.up && !local.down && !local.confirm && !local.back, "Start and remote actions must not trigger read_local");
        assert_eq!(MenuInput::read_local_horizontal(&handler), 0);
        assert!(MenuInput::read_local_start_pressed(&handler));
        assert!(MenuInput::read_local_title_confirm(&handler), "a title row still takes Start");

        // Local LB/RB and horizontal stick edges work cleanly.
        frame(
            &mut handler,
            &[
                InputEvent::GamepadButtonReleased(0, GamepadButton::Start),
                InputEvent::GamepadButtonPressed(0, GamepadButton::RightBumper),
                InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickX, 0.9),
            ],
        );
        assert_eq!(MenuInput::read_local_tab_delta(&handler), 1);
        assert_eq!(MenuInput::read_local_horizontal(&handler), 1);
        assert!(!MenuInput::read_local_start_pressed(&handler));
        assert!(!MenuInput::read_local_title_confirm(&handler), "and never a guest");

        // Shift+Tab cycles backward.
        frame(
            &mut handler,
            &[
                InputEvent::KeyPressed(KeyCode::ShiftLeft),
                InputEvent::KeyPressed(KeyCode::Tab),
            ],
        );
        assert_eq!(MenuInput::read_local_tab_delta(&handler), -1);
    }

    #[test]
    fn diagonal_stick_push_picks_one_dominant_menu_direction() {
        let mut handler = InputHandler::new();

        // Exact 45-degree diagonal breaks ties toward vertical navigation.
        frame(&mut handler, &[
            InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickX, -0.75),
            InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickY, -0.75),
        ]);
        let local = MenuInput::read_local(&handler);
        assert!(local.down && !local.up);
        assert_eq!(MenuInput::read_local_horizontal(&handler), 0);

        frame(&mut handler, &[
            InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickX, 0.0),
            InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickY, 0.0),
        ]);

        // Predominantly vertical push scrolls down without stepping horizontally.
        frame(&mut handler, &[
            InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickX, -0.6),
            InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickY, -0.8),
        ]);
        assert!(MenuInput::read_local(&handler).down);
        assert_eq!(MenuInput::read_local_horizontal(&handler), 0);

        frame(&mut handler, &[
            InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickX, 0.0),
            InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickY, 0.0),
        ]);

        // Predominantly horizontal push steps left without scrolling vertically.
        frame(&mut handler, &[
            InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickX, -0.85),
            InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickY, -0.55),
        ]);
        assert!(!MenuInput::read_local(&handler).down);
        assert_eq!(MenuInput::read_local_horizontal(&handler), -1);

        // Consecutive horizontal -> vertical without neutral fires Up cleanly on frame 2.
        frame(&mut handler, &[
            InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickX, 1.0),
            InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickY, 0.0),
        ]);
        assert_eq!(MenuInput::read_local_horizontal(&handler), 1);
        frame(&mut handler, &[
            InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickX, 0.0),
            InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickY, 0.9),
        ]);
        assert!(MenuInput::read_local(&handler).up);

        // Rolling along the rim without dropping below 0.5 fires Right then Up.
        frame(&mut handler, &[
            InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickX, 0.0),
            InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickY, 0.0),
        ]);
        frame(&mut handler, &[
            InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickX, 0.9),
            InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickY, 0.6),
        ]);
        assert_eq!(MenuInput::read_local_horizontal(&handler), 1);
        assert!(!MenuInput::read_local(&handler).up);
        frame(&mut handler, &[
            InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickX, 0.2),
            InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickY, 0.9),
        ]);
        assert!(MenuInput::read_local(&handler).up);

        // Remote stick transitions directly from right to up without neutral.
        frame(&mut handler, &[InputEvent::RemotePlayerUpdated {
            player: input::PlayerId::P2,
            action_mask: 0,
            move_x: 1.0,
            move_y: 0.0,
        }]);
        assert!(!MenuInput::read(&handler).up);
        frame(&mut handler, &[InputEvent::RemotePlayerUpdated {
            player: input::PlayerId::P2,
            action_mask: 0,
            move_x: 0.0,
            move_y: 0.9,
        }]);
        assert!(MenuInput::read(&handler).up);
    }

    #[test]
    fn diagonal_stick_jitter_does_not_repeat_menu_edges() {
        for (label, samples) in [
            ("above-threshold", [(0.71, 0.70), (0.70, 0.71), (0.71, 0.70), (0.68, 0.72), (0.72, 0.68)]),
            ("threshold-straddling", [(0.51, 0.49), (0.49, 0.51), (0.51, 0.49), (0.48, 0.52), (0.52, 0.48)]),
        ] {
            let mut pad_handler = InputHandler::new();
            for (index, &(move_x, move_y)) in samples.iter().enumerate() {
                frame(&mut pad_handler, &[
                    InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickX, move_x),
                    InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickY, move_y),
                ]);
                let local = MenuInput::read_local(&pad_handler);
                let horizontal = MenuInput::read_local_horizontal(&pad_handler);
                if index == 0 {
                    assert_eq!(horizontal, 1, "{label}: initial push should fire Right once");
                    assert!(!local.up && !local.down);
                } else {
                    assert_eq!(horizontal, 0, "{label}: jitter sample {index} must not re-fire horizontal");
                    assert!(!local.up && !local.down, "{label}: jitter sample {index} must not fire vertical");
                }
            }

            // Intentional rim roll past the hysteresis band still switches to Up.
            frame(&mut pad_handler, &[
                InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickX, 0.2),
                InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickY, 0.9),
            ]);
            assert!(MenuInput::read_local(&pad_handler).up, "{label}: rim roll should fire Up");

            let mut remote_handler = InputHandler::new();
            for (index, &(move_x, move_y)) in samples.iter().enumerate() {
                frame(&mut remote_handler, &[InputEvent::RemotePlayerUpdated {
                    player: input::PlayerId::P2,
                    action_mask: 0,
                    move_x,
                    move_y,
                }]);
                let menu = MenuInput::read(&remote_handler);
                let remote = remote_handler.remote_players().player(input::PlayerId::P2).expect("remote P2");
                let right_edge = remote.menu_direction_just_activated(MenuStickDirection::Right);
                if index == 0 {
                    assert!(right_edge, "{label}: initial remote push should fire Right once");
                    assert!(!menu.up && !menu.down);
                } else {
                    assert!(!right_edge, "{label}: remote jitter sample {index} must not re-fire Right");
                    assert!(!menu.up && !menu.down, "{label}: remote jitter sample {index} must not fire vertical");
                }
            }
        }
    }
}
