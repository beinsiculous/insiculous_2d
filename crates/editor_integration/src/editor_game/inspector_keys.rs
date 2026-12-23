//! Tab enters the visible Inspector after the current keyboard owner has declined it.

use editor::PanelId;
use engine_core::{contexts::GameContext, Game};
use winit::keyboard::KeyCode;

use super::{shortcuts::KeyRoute, EditorGame};
use crate::panel_renderer::inspector_field_region;

impl<G: Game> EditorGame<G> {
    pub(super) fn inspector_tab_route(&self, key: KeyCode) -> Option<KeyRoute> {
        if key != KeyCode::Tab || self.editor.is_playing()
            || self.editor.is_add_component_popup_open() || self.editor.inspector_state.color_editor().is_some()
        {
            return None;
        }
        let dock = &self.editor.dock_area;
        if dock.focused_tab().is_some_and(|tab| tab != PanelId::INSPECTOR)
            || dock.narrow_overlay().is_some_and(|panel| panel != PanelId::INSPECTOR)
            || !dock.is_active(PanelId::INSPECTOR)
        {
            return None;
        }
        let bounds = dock.get_panel(PanelId::INSPECTOR)?.content_bounds();
        let entity = self.editor.selection.primary()?;
        (bounds.width > 0.0 && bounds.height > 0.0).then_some(KeyRoute::InspectorTab(entity))
    }

    pub(super) fn enter_inspector(&mut self, entity: ecs::EntityId, ctx: &mut GameContext) {
        let held = |key| ctx.input.key_down_with_queued_events(key);
        let reserved_modifier = [
            KeyCode::ControlLeft, KeyCode::ControlRight,
            KeyCode::AltLeft, KeyCode::AltRight,
            KeyCode::SuperLeft, KeyCode::SuperRight,
        ].into_iter().any(held);
        let backwards = held(KeyCode::ShiftLeft) || held(KeyCode::ShiftRight);
        if !reserved_modifier && ctx.ui.enter_field_region(inspector_field_region(entity), backwards) {
            self.editor.dock_area.clear_tab_focus();
        } else {
            self.call_inner(ctx, |inner, context| inner.on_key_pressed(KeyCode::Tab, context));
        }
    }
}
