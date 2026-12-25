//! Keyboard navigation and accessibility reporting for [`HierarchyPanel`].
//!
//! While `holds_keyboard` is set, arrow keys walk visible entity rows and expand
//! or collapse subtrees without nudging scene entities behind the panel. The
//! primary row draws the focus ring and reports a `TreeItem` snapshot only while
//! the panel genuinely owns keyboard focus; F2 inline rename always reports its
//! focused `Textbox`.

use ecs::{EntityId, Scripts, World, WorldHierarchyExt};
use ui::{AccessibleRole, FocusedControl, UIContext};

use super::{HierarchyPanel, NodeRenderCtx, RowGeometry, PADDING, ROW_HEIGHT};
use crate::entity_names::entity_display_name;
use crate::Selection;

impl HierarchyPanel {
    /// Release keyboard ownership so scene-view shortcuts (such as arrow nudge)
    /// take over again.
    pub fn release_keyboard(&mut self) {
        self.holds_keyboard = false;
    }

    /// Move the primary selection one step up (`down == false`) or down (`down == true`)
    /// through the last rendered visible order.
    pub fn step_selection(&mut self, selection: &mut Selection, down: bool) -> bool {
        if self.visible_order.is_empty() {
            return false;
        }
        let target = match selection
            .primary()
            .and_then(|primary| self.visible_order.iter().position(|&entity| entity == primary))
        {
            Some(index) => {
                if down {
                    (index + 1).min(self.visible_order.len() - 1)
                } else {
                    index.saturating_sub(1)
                }
            }
            None => {
                if down {
                    0
                } else {
                    self.visible_order.len() - 1
                }
            }
        };
        let entity = self.visible_order[target];
        let changed = selection.primary() != Some(entity) || selection.len() != 1;
        selection.select(entity);
        self.reveal_primary = true;
        changed
    }

    /// Collapse an expanded primary entity, or move selection to its parent when it
    /// is already collapsed or has no children.
    pub fn collapse_or_parent(&mut self, world: &World, selection: &mut Selection) -> bool {
        let Some(entity) = selection.primary() else {
            return false;
        };
        let has_children = world
            .get_children(entity)
            .is_some_and(|children| !children.is_empty());
        if has_children && self.is_expanded(entity) {
            self.toggle_expanded(entity);
            self.reveal_primary = true;
            return true;
        }
        if let Some(parent) = world.get_parent(entity) {
            selection.select(parent);
            self.reveal_primary = true;
            return true;
        }
        false
    }

    /// Expand a collapsed primary entity, or select its first child when already expanded.
    pub fn expand_or_first_child(&mut self, world: &World, selection: &mut Selection) -> bool {
        let Some(entity) = selection.primary() else {
            return false;
        };
        let children = world.get_children(entity).map(<[EntityId]>::to_vec).unwrap_or_default();
        if children.is_empty() {
            return false;
        }
        if !self.is_expanded(entity) {
            self.toggle_expanded(entity);
            self.reveal_primary = true;
            return true;
        }
        selection.select(children[0]);
        self.reveal_primary = true;
        true
    }

    /// Scroll the panel so `primary`'s row lies fully inside `[0, viewport_height]`.
    pub(super) fn scroll_primary_into_view(
        &mut self,
        world: &World,
        roots: &[EntityId],
        primary: EntityId,
        viewport_height: f32,
    ) {
        let mut cursor_y = PADDING;
        let Some(row_top) = self.find_row_y(world, roots, primary, &mut cursor_y) else {
            return;
        };
        let current_offset = self.scroll.offset();
        if row_top < current_offset + PADDING {
            self.scroll.scroll_to((row_top - PADDING).max(0.0));
        } else if row_top + ROW_HEIGHT > current_offset + viewport_height - PADDING {
            self.scroll
                .scroll_to((row_top + ROW_HEIGHT + PADDING - viewport_height).max(0.0));
        }
    }

    fn find_row_y(
        &self,
        world: &World,
        entities: &[EntityId],
        target: EntityId,
        cursor_y: &mut f32,
    ) -> Option<f32> {
        for &entity in entities {
            let row_top = *cursor_y;
            if entity == target {
                return Some(row_top);
            }
            *cursor_y += ROW_HEIGHT;
            if let Some(scripts) = world.get::<Scripts>(entity) {
                *cursor_y += scripts.0.len() as f32 * ROW_HEIGHT;
            }
            if self.is_expanded(entity) {
                if let Some(children) = world.get_children(entity) {
                    if let Some(found) = self.find_row_y(world, children, target, cursor_y) {
                        return Some(found);
                    }
                }
            }
        }
        None
    }

    /// Draw the keyboard focus ring and publish a `TreeItem` snapshot for the primary
    /// row while this panel owns keyboard focus.
    pub(super) fn emit_row_focus(
        &self,
        ctx: &mut NodeRenderCtx<'_>,
        entity: EntityId,
        geometry: &RowGeometry,
        is_expanded: bool,
    ) {
        if !self.holds_keyboard
            || ctx.selection.primary() != Some(entity)
            || ctx.ui.focused_widget().is_some()
        {
            return;
        }
        ctx.ui.rect_border(geometry.row_rect, ctx.theme.focus_ring, 2.0, 0.0);
        let name = entity_display_name(ctx.world, entity);
        let mut control = FocusedControl::new("Hierarchy", name, AccessibleRole::TreeItem)
            .with_selected(true);
        if geometry.has_children {
            control = control.with_expanded(is_expanded);
        }
        let selected_count = ctx.selection.len();
        let position = self
            .visible_order
            .iter()
            .position(|&row| row == entity)
            .map(|index| index + 1);
        let state = match (position, selected_count > 1) {
            (Some(row), true) => format!("row {row} of {}, {selected_count} selected", self.visible_order.len()),
            (Some(row), false) => format!("row {row} of {}", self.visible_order.len()),
            (None, true) => format!("{selected_count} selected"),
            (None, false) => String::new(),
        };
        ctx.ui.set_focused_control(control.with_state(state));
    }

    /// Publish a `Textbox` snapshot while an entity's inline F2 rename field holds focus.
    pub(super) fn emit_rename_focus(
        ui: &mut UIContext,
        world: &World,
        entity: EntityId,
        rename_id: &str,
        fallback_value: &str,
    ) {
        if !ui.is_focused(rename_id) {
            return;
        }
        let display_name = entity_display_name(world, entity);
        let live_value = ui.focused_edit_text(rename_id).unwrap_or(fallback_value);
        ui.set_focused_control(
            FocusedControl::new("Hierarchy", format!("Rename {display_name}"), AccessibleRole::Textbox)
                .with_value(live_value)
                .with_state("editing"),
        );
    }
}
