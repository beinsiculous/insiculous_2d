//! Dispatch for inspector component header context-menu actions.

use engine_core::Game;

use super::EditorGame;

impl<G: Game> EditorGame<G> {
    /// Queue a Copy, Reset, or Paste component action to run against the live
    /// world on the inspector pass, refusing mutations while Play is running.
    pub(super) fn queue_component_menu_action(
        &mut self,
        action: editor::context_menu::ComponentMenuAction,
    ) {
        if self.editor.is_playing() {
            self.editor
                .status_bar
                .show_error("Pause or stop Play before changing components");
            return;
        }
        self.editor.inspector_state.queue_component_action(action);
    }
}
