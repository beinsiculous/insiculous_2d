//! Keep browser-native text composition and assistive actions on the same draft.
use super::{Command, View};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(module = "/src/players_menu/access/controls.js")]
extern "C" {
    fn present_players(json: &str);
    fn next_player_command() -> Option<String>;
    fn close_players();
    fn clear_player_input();
    pub(crate) fn page_tab(enabled: bool);
}

#[derive(Default)]
pub(crate) struct Access(Option<View>);
impl Access {
    pub(in crate::players_menu) fn present(&mut self, view: View) {
        if self.0.as_ref() == Some(&view) {
            return;
        }
        if let Ok(json) = serde_json::to_string(&view) {
            present_players(&json);
            self.0 = Some(view);
        }
    }
    pub(in crate::players_menu) fn command(&mut self) -> Option<Command> {
        let command = serde_json::from_str(&next_player_command()?).ok()?;
        if matches!(command, Command::Replace(_)) {
            self.0 = None;
        }
        Some(command)
    }
    pub(in crate::players_menu) fn clear_input(&mut self) {
        clear_player_input();
    }
    pub(in crate::players_menu) fn take_text(&mut self) -> String {
        String::new()
    }
    pub(in crate::players_menu) fn close(&mut self) {
        self.0 = None;
        close_players();
    }
    pub(in crate::players_menu) fn reduced_motion(&self) -> bool {
        web_sys::window()
            .and_then(|window| {
                window
                    .match_media("(prefers-reduced-motion: reduce)")
                    .ok()
                    .flatten()
            })
            .is_some_and(|query| query.matches())
    }
}
