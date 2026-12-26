//! Keep browser-native text composition and assistive actions on the same draft.
use super::{Command, MenuSelection, View};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(module = "/src/players_menu/access/controls.js")]
extern "C" {
    fn present_players(json: &str);
    fn next_player_command() -> Option<String>;
    fn close_players();
    fn clear_player_input();
    pub(crate) fn page_tab(enabled: bool);
    fn watch_picture(listener: Option<js_sys::Function>);
    pub(crate) fn frame_presented();
    pub(crate) fn sharing_picture() -> bool;
    pub(crate) fn picture_allowed() -> bool;
}

/// Keep names on the host. Install with the video track disabled, before
/// sending it to a guest. This synchronous setter grants permission to
/// show a frame. The host combines it with consent and must stop its track
/// if disabling it fails. Stop the track before clearing the listener.
/// A hidden page waits for fresh public frames after becoming visible.
#[wasm_bindgen]
pub fn set_room_picture_listener(listener: Option<js_sys::Function>) {
    watch_picture(listener);
}

#[derive(Default)]
pub(crate) struct Access {
    view: Option<View>,
    selection: MenuSelection,
}
impl Access {
    pub(crate) fn menu_choice(&mut self, label: &str) -> &str {
        self.selection.choice(label).unwrap_or_default()
    }

    pub(in crate::players_menu) fn present(&mut self, view: View) {
        if self.view.as_ref() == Some(&view) {
            return;
        }
        if let Ok(json) = serde_json::to_string(&view) {
            self.selection.open();
            present_players(&json);
            self.view = Some(view);
        }
    }
    pub(in crate::players_menu) fn command(&mut self) -> Option<Command> {
        let command = serde_json::from_str(&next_player_command()?).ok()?;
        if matches!(command, Command::Replace(_)) {
            self.view = None;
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
        self.view = None;
        self.selection.close();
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
