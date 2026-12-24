//! Drives a game's Settings menu through a [`GameHarness`] the way a player does. The row
//! order belongs to the engine's menu, so the walk over it lives here, once for every game.

use input::{InputEvent, PlayerId};
use winit::keyboard::KeyCode;

use super::GameHarness;
use crate::game::Game;
use crate::game_config::GameConfig;

const FRAME: f32 = 1.0 / 60.0;
/// More rows than any tab lists, so a walk that has not met its row by then never will.
const MOST_ROWS: usize = 40;

/// `config` with every slot a shipped game saves pointed into `directory` and no older slot to
/// migrate from, so nothing on this machine is read or written and a second harness on the same
/// directory is the game restarted.
pub fn with_settings_saved_in(config: GameConfig, directory: &std::path::Path) -> GameConfig {
    let slot = |name: &str| directory.join(name).to_string_lossy().into_owned();
    let mut config = config
        .with_studio_settings_path(slot("studio.json"))
        .with_game_settings_path(slot("game.json"))
        .with_input_settings_path(slot("input.json"))
        .with_achievement_save_path(slot("achievements.json"))
        .with_score_save_path(slot("scores.json"));
    config.former_input_settings_path = None;
    config.former_achievement_save_path = None;
    config.former_score_save_path = None;
    config
}

impl<G: Game> GameHarness<G> {
    /// Press and release `key`, a frame each.
    pub fn tap(&mut self, key: KeyCode) {
        self.step(FRAME, &[InputEvent::KeyPressed(key)]);
        self.step(FRAME, &[InputEvent::KeyReleased(key)]);
    }

    /// Press and release a Party Room guest's buttons (`input::REMOTE_ACTION_*`), a frame each.
    pub fn tap_remote(&mut self, player: PlayerId, action_mask: u32) {
        let update = |action_mask| InputEvent::RemotePlayerUpdated { player, action_mask, move_x: 0.0, move_y: 0.0 };
        self.step(FRAME, &[update(action_mask)]);
        self.step(FRAME, &[update(0)]);
    }

    /// Whether the last frame drew `text` as one whole label, a menu row's marker aside.
    pub fn draws_text(&self, text: &str) -> bool {
        self.drew_label(|drawn| drawn.trim_start_matches(['▶', ' ']) == text)
    }

    /// The id of the font the last frame drew `text` in, if it drew it as one whole label.
    pub fn font_of(&self, text: &str) -> Option<u32> {
        self.ui_commands().iter().find_map(|command| match command {
            ui::DrawCommand::Text { data, .. } if data.text == text => Some(data.font_id),
            _ => None,
        })
    }

    /// With Settings just opened (on its first tab), bind the selected player's action listed as
    /// `label` in the Controls tab to `key`. The menu is left open on that row.
    ///
    /// # Panics
    /// When the Controls tab lists no such action, its row does not start listening, or it refuses `key`.
    pub fn rebind_in_settings(&mut self, label: &str, key: KeyCode) {
        self.await_a_binding_in_settings(label);
        self.tap(key);
        let bound = format!("{label} -> ");
        assert!(self.drew_label(|drawn| drawn.starts_with(&bound)), "{label} took {key:?}");
    }

    /// The first half of `rebind_in_settings`: `label`'s row waits for the key or button to bind.
    pub fn await_a_binding_in_settings(&mut self, label: &str) {
        self.tap(KeyCode::Tab);
        self.tap(KeyCode::Tab);
        let selected = format!("▶ {label}");
        let mut rows_walked = 0;
        while !self.drew_label(|drawn| drawn == selected) {
            assert!(rows_walked < MOST_ROWS, "the Controls tab lists no action called {label}");
            self.tap(KeyCode::ArrowDown);
            rows_walked += 1;
        }
        self.tap(KeyCode::Enter);
        // The capture banner, not the row's own value: the banner can push a scrolled row out of view.
        let prompt = self.context(|_, ctx| {
            ctx.strings.tr_or("settings.controls.capture_prompt", "Press key or button for").to_string()
        });
        assert!(self.drew_label(|drawn| drawn.starts_with(&prompt)), "{label} is waiting for a key");
    }

    fn drew_label(&self, matches: impl Fn(&str) -> bool) -> bool {
        self.ui_commands().iter().any(|command| match command {
            ui::DrawCommand::TextPlaceholder { text, .. } => matches(text),
            ui::DrawCommand::Text { data, .. } => matches(&data.text),
            _ => false,
        })
    }
}
