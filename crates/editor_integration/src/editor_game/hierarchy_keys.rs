//! The Hierarchy panel's keyboard ownership, on the console and asset browser's model.
//!
//! A press inside the Hierarchy panel gives it keyboard focus; a press elsewhere in the
//! dock, hiding or collapsing the panel, Conductor or Dock tab focus, Escape, or entering
//! a play session releases it so Scene View arrow-nudging works undisturbed. While it
//! holds the keyboard, Up/Down walk visible rows and Left/Right collapse or expand subtrees.

use editor::PanelId;
use engine_core::Game;
use winit::keyboard::KeyCode;

use super::panel_press::PanelPress;
use super::shortcuts::KeyRoute;
use super::EditorGame;

/// A key the Hierarchy panel answers while it holds the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum HierarchyKey {
    /// Step selection down (`true`) or up (`false`).
    Step(bool),
    /// Collapse an expanded parent or move selection to its parent.
    CollapseOrParent,
    /// Expand a collapsed parent or move selection to its first child.
    ExpandOrFirstChild,
    /// Release keyboard focus back to the editor.
    Release,
}

impl<G: Game> EditorGame<G> {
    /// Frame start: claim or release the Hierarchy panel's keyboard ownership by
    /// `panel_press`'s rule.
    pub(super) fn settle_hierarchy(&mut self, ui: &ui::UIContext) {
        let press = match self.panel_press(ui, PanelId::HIERARCHY) {
            Some(press) if !self.editor.in_play_session() && !self.conductor_holds_focus() => press,
            _ => return self.editor.hierarchy.release_keyboard(),
        };
        match press {
            PanelPress::Inside => self.editor.hierarchy.holds_keyboard = true,
            PanelPress::Elsewhere => self.editor.hierarchy.release_keyboard(),
            PanelPress::Neither => {}
        }
    }

    /// Route arrow and Escape keys while the Hierarchy panel owns the keyboard.
    pub(super) fn hierarchy_key_route(&self, key: KeyCode) -> Option<KeyRoute> {
        if !self.editor.hierarchy.holds_keyboard {
            return None;
        }
        let hierarchy_key = match key {
            KeyCode::ArrowUp => HierarchyKey::Step(false),
            KeyCode::ArrowDown => HierarchyKey::Step(true),
            KeyCode::ArrowLeft => HierarchyKey::CollapseOrParent,
            KeyCode::ArrowRight => HierarchyKey::ExpandOrFirstChild,
            KeyCode::Escape => HierarchyKey::Release,
            _ => return None,
        };
        Some(KeyRoute::Hierarchy(hierarchy_key))
    }

    /// Execute one Hierarchy keyboard navigation action.
    pub(super) fn run_hierarchy_key(&mut self, key: HierarchyKey, world: &ecs::World) {
        match key {
            HierarchyKey::Step(down) => {
                self.editor.hierarchy.step_selection(&mut self.editor.selection, down);
            }
            HierarchyKey::CollapseOrParent => {
                self.editor.hierarchy.collapse_or_parent(world, &mut self.editor.selection);
            }
            HierarchyKey::ExpandOrFirstChild => {
                self.editor.hierarchy.expand_or_first_child(world, &mut self.editor.selection);
            }
            HierarchyKey::Release => self.editor.hierarchy.release_keyboard(),
        }
    }
}
