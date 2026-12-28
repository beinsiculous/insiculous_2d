//! Playing a game through [`GameHarness`] with fingers alone.

use glam::Vec2;
use input::{GameAction, InputHandler, TouchPhase};
use winit::dpi::PhysicalPosition;
use winit::event::{DeviceId, Touch, WindowEvent};

use super::GameHarness;
use crate::contexts::GameContext;
use crate::game::Game;
use crate::pause::{PauseMenu, PauseRow};
use crate::touch::{SafeInsets, Surface};

/// A phone screen's shape, in CSS pixels or points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PhoneScreen {
    Portrait,
    Landscape,
}

impl PhoneScreen {
    pub(crate) fn surface(self) -> Surface {
        let points = match self {
            PhoneScreen::Portrait => Vec2::new(390.0, 700.0),
            PhoneScreen::Landscape => Vec2::new(844.0, 390.0),
        };
        Surface { size: points * 2.0, pixels_per_point: 2.0, insets: SafeInsets::default() }
    }
}

/// What a game tells [`GameHarness::play_a_match_by_touch`] about itself.
pub struct TouchMatch<G: Game> {
    /// The middle of the row that leads to a match, on each menu from the title on.
    pub rows: Vec<fn(&G, &GameContext) -> Vec2>,
    pub in_a_match: fn(&G) -> bool,
    pub pause: fn(&G) -> &PauseMenu,
    /// Leave a mark on the match that a restart wipes, and find it again.
    pub mark: fn(&mut G),
    pub is_marked: fn(&G) -> bool,
    /// A direction that moves the player from the start of a match, and where they are.
    pub steers: (GameAction, fn(&GameHarness<G>) -> f32),
}

/// The middle of row `index` of `panel`.
pub fn row_centre(panel: &crate::menu_panel::MenuPanel, index: usize) -> Vec2 {
    let row = panel.row_rect(index);
    row.position() + row.size() / 2.0
}

impl<G: Game> GameHarness<G> {
    /// Start, steer, pause, resume and restart a match with fingers alone, on a phone held each
    /// way. Panics where the game strays from it.
    pub fn play_a_match_by_touch(new: impl Fn() -> Self, walk: &TouchMatch<G>) {
        for screen in [PhoneScreen::Portrait, PhoneScreen::Landscape] {
            let mut harness = new();
            harness.use_phone(screen);
            harness.settle_after_a_tap();
            for (menu, row) in walk.rows.iter().enumerate() {
                assert!(!(walk.in_a_match)(harness.game()), "{screen:?}: menu {menu} was skipped by one tap");
                let centre = harness.context(|game, ctx| row(game, ctx));
                harness.tap_window(centre);
                harness.settle_after_a_tap();
            }
            assert!((walk.in_a_match)(harness.game()), "{screen:?}: the menus lead to a match");

            let (direction, place) = walk.steers;
            let (from, (start, active)) = (place(&harness), harness.gesture_for(direction));
            harness.finger(0, TouchPhase::Started, start);
            if active != start {
                harness.finger(0, TouchPhase::Moved, active);
            }
            for _ in 0..30 {
                harness.step(harness.delta_time, &[]);
            }
            harness.finger(0, TouchPhase::Ended, active);
            assert_ne!(place(&harness), from, "{screen:?}: {direction:?} moves the player");

            let paused = |harness: &Self| (walk.pause)(harness.game()).is_active();
            harness.tap_control(GameAction::Menu);
            assert!(paused(&harness), "{screen:?}: Menu pauses");
            harness.tap_control(GameAction::Menu);
            assert!(!paused(&harness), "{screen:?}: Menu resumes");

            harness.tap_control(GameAction::Menu);
            harness.tap_pause_row(walk, PauseRow::Settings);
            assert!((walk.pause)(harness.game()).settings_open(), "{screen:?}: Settings opens");
            harness.tap_control(GameAction::Menu);
            assert!(paused(&harness) && !(walk.pause)(harness.game()).settings_open(), "{screen:?}: Menu goes back one step");
            harness.tap_pause_row(walk, PauseRow::Resume);
            assert!(!paused(&harness) && (walk.in_a_match)(harness.game()), "{screen:?}: Resume resumes");

            (walk.mark)(harness.game_mut());
            harness.tap_control(GameAction::Menu);
            harness.tap_pause_row(walk, PauseRow::Restart);
            assert!((walk.in_a_match)(harness.game()) && !paused(&harness), "{screen:?}: Restart plays on");
            assert!(!(walk.is_marked)(harness.game()), "{screen:?}: and from the start");
        }
    }

    fn tap_pause_row(&mut self, walk: &TouchMatch<G>, row: PauseRow) {
        let centre = self.context(|game, ctx| (walk.pause)(game).row_centre(ctx, row));
        self.tap_window(centre);
        self.settle_after_a_tap();
    }

    /// A few frames with no finger down, in which one tap must do nothing more.
    fn settle_after_a_tap(&mut self) {
        for _ in 0..3 {
            self.step(self.delta_time, &[]);
        }
    }

    /// Play on a phone held this way, with the game's on-screen controls up. The touches
    /// below are window events in the phone's own pixels, so they take the whole path a
    /// real finger's do.
    pub fn use_phone(&mut self, screen: PhoneScreen) {
        self.phone = Some(screen);
        self.runner.use_touch_screen(&screen.surface());
    }

    /// Put the application away, as a phone does when the player leaves it.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn suspend(&mut self) {
        self.runner.suspend();
    }

    /// Bring it back.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn resume(&mut self) {
        self.runner.wake();
    }

    /// Whether the on-screen controls are up.
    pub fn touch_controls_shown(&self) -> bool {
        self.runner.touch().view().is_shown()
    }

    /// Whether the placed on-screen controls currently use floating thumbsticks.
    pub fn has_touch_sticks(&self) -> bool {
        self.runner.touch().has_sticks()
    }

    /// The active touch control style reported through `ctx.touch`.
    pub fn touch_style(&self) -> Option<crate::touch::TouchStyle> {
        self.runner.touch().view().style()
    }

    /// Bounds of the placed move (`aim = false`) or aim (`aim = true`) stick in phone pixels.
    pub fn stick_bounds(&self, aim: bool) -> Option<common::Rect> {
        self.runner.touch().stick_bounds(aim)
    }

    /// Step pending touch layout/style changes on the active phone surface.
    pub fn settle_touch(&mut self) {
        if let Some(screen) = self.phone {
            self.runner.settle_touch_on(&screen.surface());
        }
    }

    /// Start and active surface coordinates for `action` (sticks drag from start to active).
    pub fn gesture_for(&self, action: GameAction) -> (Vec2, Vec2) {
        self.runner
            .touch()
            .control_gesture(action)
            .unwrap_or_else(|| panic!("no on-screen control holds {action:?}"))
    }

    /// Queue one change to finger `id` at `position` in the phone's pixels.
    pub fn finger(&mut self, id: u64, phase: TouchPhase, position: Vec2) {
        self.handle_window_event(&WindowEvent::Touch(Touch {
            device_id: DeviceId::dummy(),
            phase,
            location: PhysicalPosition::new(position.x as f64, position.y as f64),
            force: None,
            id,
        }));
    }

    /// Where, in the phone's pixels, `position` in the game's window is.
    pub fn on_phone(&self, position: Vec2) -> Vec2 {
        self.runner.touch().surface_position(position)
    }

    /// Where, in the phone's pixels, the control for `action` is held.
    pub fn control_for(&self, action: GameAction) -> Vec2 {
        self.runner
            .touch()
            .control_position(action)
            .unwrap_or_else(|| {
                if self.runner.touch().control_gesture(action).is_some() {
                    panic!("{action:?} requires a drag on a floating stick; use gesture_for instead");
                }
                panic!("no on-screen control holds {action:?}");
            })
    }

    /// Tap `position` in the game's window: down for a frame, then lifted.
    pub fn tap_window(&mut self, position: Vec2) {
        let position = self.on_phone(position);
        self.tap_phone(position);
    }

    /// Tap the control for `action` (dragging when `action` maps to a floating stick).
    pub fn tap_control(&mut self, action: GameAction) {
        let (start, active) = self.gesture_for(action);
        self.finger(0, TouchPhase::Started, start);
        if active != start {
            self.finger(0, TouchPhase::Moved, active);
        }
        self.step(self.delta_time, &[]);
        self.finger(0, TouchPhase::Ended, active);
        self.step(self.delta_time, &[]);
    }

    fn tap_phone(&mut self, position: Vec2) {
        for phase in [TouchPhase::Started, TouchPhase::Ended] {
            self.finger(0, phase, position);
            self.step(self.delta_time, &[]);
        }
    }

    /// The input as the last step left it.
    pub fn input(&self) -> &InputHandler {
        self.runner.input()
    }
}
