//! Component header layout and action buttons (`Reset`, `Actions`, `Remove`).
//!
//! Pure placement helpers (`header_actions_zone`, `header_button_rect`) share
//! one margin and button-size formula with the rendering code so header action
//! buttons never overlap the ellipsized title or trigger section collapse.

use glam::Vec2;
use ui::{AccessibleRole, FocusedControl, Rect};

use crate::editable_inspector::{EditableInspector, CLOSED_MARKER, OPEN_MARKER};
use crate::field_style::{FieldId, WidgetSlot};
use crate::field_widgets::{announce_inspector_change, component_header};
use crate::layout::GAP;

/// Label for the per-component reset-to-default header button.
pub const RESET_LABEL: &str = "\u{21ba}";
/// Label for the per-component actions menu header button.
pub const MENU_LABEL: &str = "\u{2026}";
/// Label for the per-component remove header button.
pub const REMOVE_LABEL: &str = "X";
/// Square edge length of each header action button in logical points.
pub const HEADER_BUTTON_SIZE: f32 = 18.0;
/// Fallback right-edge zone left to a remove button when no header actions
/// metadata was supplied (standalone tests and demos).
const LEGACY_HEADER_REMOVE_ZONE: f32 = 24.0;

/// Whether `type_name` supports reset, copy, and paste header operations.
/// `Name` is excluded because entity names are unique scene addresses edited
/// via the Name field or rename flow.
pub fn supports_component_ops(type_name: &str) -> bool {
    type_name != "Name"
}

/// Which header action controls the registry block asked `EditableInspector::header`
/// to draw on this component's header row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct HeaderActions {
    pub has_remove: bool,
    pub can_reset: bool,
}

/// Horizontal width at a header's right edge reserved for its action buttons,
/// excluding it from both the ellipsized title and the collapse hit rect.
pub fn header_actions_zone(
    read_only: bool,
    supports_ops: bool,
    has_remove: bool,
    row_height: f32,
) -> f32 {
    if read_only || (!supports_ops && !has_remove) {
        return 0.0;
    }
    let margin = (row_height - HEADER_BUTTON_SIZE) / 2.0;
    let button_count = usize::from(has_remove) + if supports_ops { 2 } else { 0 };
    button_count as f32 * (HEADER_BUTTON_SIZE + margin) + margin
}

/// Bounding rect of the `slot_from_right`-th action button (`0` = rightmost)
/// inside a component header row.
pub fn header_button_rect(
    origin_x: f32,
    header_y: f32,
    width: f32,
    row_height: f32,
    slot_from_right: usize,
) -> Rect {
    let margin = (row_height - HEADER_BUTTON_SIZE) / 2.0;
    let step = HEADER_BUTTON_SIZE + margin;
    let x = (origin_x + width - margin - HEADER_BUTTON_SIZE - slot_from_right as f32 * step)
        .max(origin_x);
    Rect::new(x, header_y + margin, HEADER_BUTTON_SIZE, HEADER_BUTTON_SIZE)
}

impl<'a> EditableInspector<'a> {
    /// Declare the header actions drawn on this component's header row.
    pub fn with_header_actions(mut self, has_remove: bool, can_reset: bool) -> Self {
        self.header_actions = Some(HeaderActions { has_remove, can_reset });
        self
    }

    /// Add a component header. The non-action portion of the header row is the
    /// section's collapse toggle in every mode; when header actions are enabled
    /// and the inspector is writable, right-aligned action buttons and
    /// right-click menu access share this row without overlapping the toggle.
    pub fn header(&mut self, type_name: &str) {
        self.current_component = Some(type_name.to_string());
        if self.scroll_target == Some(type_name) && self.scroll_target_y.is_none() {
            self.scroll_target_y = Some(self.current_y);
        }
        let marker = if self.collapsed { CLOSED_MARKER } else { OPEN_MARKER };
        let full_title = format!("{marker} {type_name}");
        let header_y = self.current_y;
        let row_height = self.style.row_height;
        let header_row = Rect::new(self.x, header_y, self.width, row_height);
        let pointer_in_viewport = self
            .ui
            .field_viewport_bounds()
            .is_none_or(|viewport| viewport.contains(self.ui.mouse_pos()));
        self.ui.rect_rounded(header_row, self.style.header_fill, 2.0);

        let masked_mouse = (!pointer_in_viewport).then(|| self.ui.mask_mouse_input());
        let toggle_width = match self.header_actions {
            Some(actions) => {
                let supports_ops = supports_component_ops(type_name);
                let zone = header_actions_zone(self.read_only, supports_ops, actions.has_remove, row_height);
                let title_width = (self.width - zone).max(0.0);
                let title_budget = (title_width - self.style.indent - GAP).max(0.0);
                let font_size = self.style.header_font;
                let shown = crate::row_layout::ellipsize(&full_title, title_budget, |text| {
                    self.ui.measure_text_styled(text, font_size).x
                });
                let title_bounds = Rect::new(self.x, header_y, title_width, row_height);
                self.ui.label_in_bounds_styled(
                    &shown,
                    title_bounds,
                    ui::TextAlign::Left,
                    self.style.header_color,
                    font_size,
                    self.style.indent,
                );
                if pointer_in_viewport && shown != full_title {
                    self.ui.tooltip(title_bounds, type_name);
                }
                self.current_y = header_y + row_height + GAP;
                self.handle_header_actions(
                    type_name,
                    actions,
                    supports_ops,
                    header_row,
                    pointer_in_viewport,
                );
                title_width
            }
            None => {
                self.current_y = component_header(self.ui, &full_title, self.x, header_y, self.style);
                (self.width - LEGACY_HEADER_REMOVE_ZONE).max(0.0)
            }
        };

        let toggle = Rect::new(self.x, header_y, toggle_width, row_height);
        let toggle_id = FieldId::slot(self.component_index, WidgetSlot::Header);
        if self.ui.interact(toggle_id, toggle, true).clicked {
            self.toggles.header = true;
            let state = if self.collapsed { "expanded" } else { "collapsed" };
            announce_inspector_change(self.ui, None, &format!("{type_name} {state}"));
        }
        if let Some(saved) = masked_mouse {
            self.ui.restore_mouse_input(saved);
        }
        self.field_index = 0;
    }

    /// Add a component header with an [X] remove button.
    ///
    /// Returns `true` if the remove button was clicked.
    pub fn header_with_remove(&mut self, type_name: &str) -> bool {
        self.header_actions.get_or_insert(HeaderActions {
            has_remove: true,
            can_reset: false,
        });
        self.header(type_name);
        self.toggles.remove_clicked
    }

    fn handle_header_actions(
        &mut self,
        type_name: &str,
        actions: HeaderActions,
        supports_ops: bool,
        header_row: Rect,
        pointer_in_viewport: bool,
    ) {
        if self.read_only {
            return;
        }
        let mouse_pos = self.ui.mouse_pos();
        if pointer_in_viewport
            && supports_ops
            && self.ui.mouse_right_just_pressed()
            && header_row.contains(mouse_pos)
            && !self.ui.is_input_blocked_at(mouse_pos)
        {
            self.toggles.menu_request = Some(mouse_pos);
        }

        let mut slot_from_right = 0;
        if actions.has_remove {
            let rect = header_button_rect(
                self.x,
                header_row.y,
                self.width,
                self.style.row_height,
                slot_from_right,
            );
            let id = FieldId::slot(self.component_index, WidgetSlot::Remove);
            let clicked = self.ui.button(id, REMOVE_LABEL, rect);
            if pointer_in_viewport {
                self.ui.tooltip(rect, &format!("Remove {type_name}"));
            }
            if self.ui.is_focused(id) {
                self.ui.set_focused_control(FocusedControl::new(
                    "Inspector",
                    format!("{type_name} · Remove"),
                    AccessibleRole::Button,
                ));
            }
            if clicked {
                self.toggles.remove_clicked = true;
            }
            slot_from_right += 1;
        }

        if supports_ops {
            let menu_rect = header_button_rect(
                self.x,
                header_row.y,
                self.width,
                self.style.row_height,
                slot_from_right,
            );
            let menu_id = FieldId::slot(self.component_index, WidgetSlot::ComponentMenu);
            let menu_clicked = self.ui.button(menu_id, MENU_LABEL, menu_rect);
            if pointer_in_viewport {
                self.ui.tooltip(menu_rect, &format!("{type_name} actions"));
            }
            if self.ui.is_focused(menu_id) {
                self.ui.set_focused_control(FocusedControl::new(
                    "Inspector",
                    format!("{type_name} · Actions"),
                    AccessibleRole::Button,
                ));
            }
            if menu_clicked {
                self.toggles.menu_request = Some(Vec2::new(menu_rect.x, menu_rect.bottom()));
            }
            slot_from_right += 1;

            let reset_rect = header_button_rect(
                self.x,
                header_row.y,
                self.width,
                self.style.row_height,
                slot_from_right,
            );
            let reset_id = FieldId::slot(self.component_index, WidgetSlot::Reset);
            let reset_clicked = self.ui.button_styled(reset_id, RESET_LABEL, reset_rect, actions.can_reset);
            if pointer_in_viewport {
                let reset_tooltip = if actions.can_reset {
                    format!("Reset {type_name} to default")
                } else {
                    format!("No default constructor registered for {type_name}")
                };
                self.ui.tooltip(reset_rect, &reset_tooltip);
            }
            if self.ui.is_focused(reset_id) {
                self.ui.set_focused_control(
                    FocusedControl::new(
                        "Inspector",
                        format!("{type_name} · Reset to default"),
                        AccessibleRole::Button,
                    )
                    .with_disabled(!actions.can_reset),
                );
            }
            if reset_clicked {
                self.toggles.reset_clicked = true;
            }
        }
    }
}
