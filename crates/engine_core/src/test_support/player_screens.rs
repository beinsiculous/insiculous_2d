//! Works a game's player screens by the names its controls have for a screen reader.
use super::GameHarness;
use crate::game::Game;

impl<G: Game> GameHarness<G> {
    /// Choose the control called `name` on the player screen that is open.
    ///
    /// # Panics
    /// When the last frame showed no such control.
    pub fn choose_on_player_screen(&mut self, name: &str) {
        let is_there = self.runner.player_access.click(name);
        assert!(is_there, "no control is called {name}: {:?}", self.runner.player_access.control_names());
        self.step(1.0 / 60.0, &[]);
        self.step(1.0 / 60.0, &[]);
    }
}
