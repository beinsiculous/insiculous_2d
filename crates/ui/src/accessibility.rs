//! Accessibility snapshots emitted by canvas-drawn widgets for assistive technology.
//!
//! Each control reports its semantic name, role, value, and state from the same
//! render pass that draws its focus ring or editing box, so assistive technology
//! follows one codebase rather than a parallel mode.

/// ARIA/platform role of a focused canvas-drawn control.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AccessibleRole {
    Button,
    Textbox,
    Spinbutton,
    Checkbox,
    Tab,
    TreeItem,
    MenuItem,
    Region,
}

impl AccessibleRole {
    /// Standard ARIA role token for web DOM twins.
    pub fn aria_role(self) -> &'static str {
        match self {
            Self::Button => "button",
            Self::Textbox => "textbox",
            Self::Spinbutton => "spinbutton",
            Self::Checkbox => "checkbox",
            Self::Tab => "tab",
            Self::TreeItem => "treeitem",
            Self::MenuItem => "menuitem",
            Self::Region => "region",
        }
    }

    /// Plain-English role name for speech live regions.
    pub fn spoken_name(self) -> &'static str {
        match self {
            Self::Button => "button",
            Self::Textbox => "text field",
            Self::Spinbutton => "number field",
            Self::Checkbox => "checkbox",
            Self::Tab => "tab",
            Self::TreeItem => "tree item",
            Self::MenuItem => "menu item",
            Self::Region => "region",
        }
    }
}

/// Semantic snapshot of the currently focused canvas-drawn control.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FocusedControl {
    /// Panel or chrome area owning the control (for example, `"Conductor"`, `"Inspector"`, `"Hierarchy"`).
    pub panel: String,
    /// Full, un-ellipsized human-readable name of the control.
    pub name: String,
    /// Role exposed to assistive technology.
    pub role: AccessibleRole,
    /// Current editable or displayed value, if the control carries one.
    pub value: Option<String>,
    /// Checked state for checkboxes.
    pub checked: Option<bool>,
    /// Expanded or collapsed disclosure state for tree items and headers.
    pub expanded: Option<bool>,
    /// Selected state for tabs and tree items.
    pub selected: Option<bool>,
    /// Whether activation or editing is currently disabled.
    pub disabled: bool,
    /// Whether the current edit buffer fails validation.
    pub invalid: bool,
    /// Additional concise context (section name, transport playhead, row position).
    pub state: Option<String>,
}

impl FocusedControl {
    /// Build a focused control with its panel, full label, and role.
    pub fn new(panel: impl Into<String>, name: impl Into<String>, role: AccessibleRole) -> Self {
        Self {
            panel: panel.into(),
            name: name.into(),
            role,
            value: None,
            checked: None,
            expanded: None,
            selected: None,
            disabled: false,
            invalid: false,
            state: None,
        }
    }

    pub fn with_value(mut self, value: impl Into<String>) -> Self {
        self.value = Some(value.into());
        self
    }

    pub fn with_checked(mut self, checked: bool) -> Self {
        self.checked = Some(checked);
        self
    }

    pub fn with_expanded(mut self, expanded: bool) -> Self {
        self.expanded = Some(expanded);
        self
    }

    pub fn with_selected(mut self, selected: bool) -> Self {
        self.selected = Some(selected);
        self
    }

    pub fn with_disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn with_invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    pub fn with_state(mut self, state: impl Into<String>) -> Self {
        let text = state.into();
        if !text.is_empty() {
            self.state = Some(text);
        }
        self
    }

    /// Concise spoken summary used for live announcements and descriptions.
    pub fn announcement(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if !self.panel.is_empty() {
            parts.push(self.panel.clone());
        }
        if !self.name.is_empty() {
            parts.push(self.name.clone());
        }
        parts.push(self.role.spoken_name().to_string());
        if let Some(value) = self.value.as_deref().filter(|text| !text.is_empty()) {
            parts.push(value.to_string());
        }
        if let Some(checked) = self.checked {
            parts.push(if checked { "checked" } else { "unchecked" }.to_string());
        }
        if let Some(expanded) = self.expanded {
            parts.push(if expanded { "expanded" } else { "collapsed" }.to_string());
        }
        if self.selected == Some(true) {
            parts.push("selected".to_string());
        }
        if self.disabled {
            parts.push("disabled".to_string());
        }
        if self.invalid {
            parts.push("invalid".to_string());
        }
        if let Some(state) = self.state.as_deref().filter(|text| !text.is_empty()) {
            parts.push(state.to_string());
        }
        parts.join(", ")
    }
}

/// One status-bar or transient control-state message queued for assistive technology.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusAnnouncement {
    /// Monotonic revision so repeated identical messages are still recognized as new.
    pub revision: u64,
    /// Full message text (including any `"Error: "` prefix).
    pub text: String,
    /// Whether this message is a persistent error that must not be coalesced away.
    pub is_error: bool,
}

#[cfg(test)]
mod tests {
    use glam::Vec2;

    use crate::{AccessibleRole, FocusedControl, Rect, StatusAnnouncement, UIContext, UiLayer};

    #[test]
    fn focused_control_announcement_includes_semantic_fields_in_order() {
        let control = FocusedControl::new("Inspector", "Transform · Position X", AccessibleRole::Spinbutton)
            .with_value("12.50")
            .with_invalid(true)
            .with_state("editing");
        assert_eq!(
            control.announcement(),
            "Inspector, Transform · Position X, number field, 12.50, invalid, editing"
        );

        let tree_item = FocusedControl::new("Hierarchy", "Player", AccessibleRole::TreeItem)
            .with_expanded(false)
            .with_selected(true)
            .with_state("row 2 of 5");
        assert_eq!(
            tree_item.announcement(),
            "Hierarchy, Player, tree item, collapsed, selected, row 2 of 5"
        );
    }

    #[test]
    fn modal_floor_rejects_background_controls_regardless_of_draw_order() {
        let mut ui = UIContext::new();
        let input = input::InputHandler::new();
        ui.begin_frame(&input, Vec2::new(800.0, 600.0));

        ui.set_focused_control(FocusedControl::new("Conductor", "Play", AccessibleRole::Button));
        assert_eq!(ui.focused_control().map(|c| c.name.as_str()), Some("Play"));

        ui.begin_overlay_in(UiLayer::Modal, Rect::new(0.0, 0.0, 800.0, 600.0));
        assert_eq!(ui.focused_control(), None, "opening a modal clears lower-layer focus");
        ui.end_overlay();

        // Background panel drawing AFTER the modal must be rejected by the modal floor.
        ui.set_focused_control(FocusedControl::new("Hierarchy", "Player", AccessibleRole::TreeItem));
        assert_eq!(ui.focused_control(), None, "content behind a modal cannot reclaim focus");

        // Even a Floating panel behind a Modal cannot reclaim focus.
        ui.begin_overlay_in(UiLayer::Floating, Rect::new(0.0, 0.0, 300.0, 400.0));
        ui.set_focused_control(FocusedControl::new("Inspector", "Name", AccessibleRole::Textbox));
        ui.end_overlay();
        assert_eq!(ui.focused_control(), None, "floating panel below modal floor is rejected");

        // A control inside the Modal layer itself is accepted.
        ui.begin_overlay_in(UiLayer::Modal, Rect::new(100.0, 100.0, 400.0, 200.0));
        ui.set_focused_control(FocusedControl::new("Dialog", "Confirm", AccessibleRole::Button));
        ui.end_overlay();
        assert_eq!(ui.focused_control().map(|c| c.name.as_str()), Some("Confirm"));
        ui.end_frame();
    }

    #[test]
    fn floating_overlay_beats_content_layer_in_either_draw_order() {
        let mut ui = UIContext::new();
        let input = input::InputHandler::new();

        // Floating drawn first, Content drawn second: Floating wins.
        ui.begin_frame(&input, Vec2::new(800.0, 600.0));
        ui.begin_overlay_in(UiLayer::Floating, Rect::new(0.0, 0.0, 300.0, 400.0));
        ui.set_focused_control(FocusedControl::new("Inspector", "Overlay Field", AccessibleRole::Textbox));
        ui.end_overlay();
        ui.set_focused_control(FocusedControl::new("Conductor", "Background Button", AccessibleRole::Button));
        assert_eq!(ui.focused_control().map(|c| c.name.as_str()), Some("Overlay Field"));
        ui.end_frame();

        // Content drawn first, Floating drawn second: Floating still wins.
        ui.begin_frame(&input, Vec2::new(800.0, 600.0));
        ui.set_focused_control(FocusedControl::new("Conductor", "Background Button", AccessibleRole::Button));
        ui.begin_overlay_in(UiLayer::Floating, Rect::new(0.0, 0.0, 300.0, 400.0));
        ui.set_focused_control(FocusedControl::new("Inspector", "Overlay Field", AccessibleRole::Textbox));
        ui.end_overlay();
        assert_eq!(ui.focused_control().map(|c| c.name.as_str()), Some("Overlay Field"));
        ui.end_frame();
    }

    #[test]
    fn status_announcements_queue_independently_and_reset_each_frame() {
        let mut ui = UIContext::new();
        let input = input::InputHandler::new();
        ui.begin_frame(&input, Vec2::new(800.0, 600.0));
        ui.push_status_announcement(StatusAnnouncement {
            revision: 1,
            text: "Error: First".to_string(),
            is_error: true,
        });
        ui.push_status_announcement(StatusAnnouncement {
            revision: 2,
            text: "Error: Second".to_string(),
            is_error: true,
        });
        assert_eq!(ui.status_announcements().len(), 2);
        ui.end_frame();

        ui.begin_frame(&input, Vec2::new(800.0, 600.0));
        assert!(ui.status_announcements().is_empty());
        ui.end_frame();
    }

    #[test]
    fn focused_edit_text_returns_live_buffer_only_while_focused() {
        let mut ui = UIContext::new();
        let input = input::InputHandler::new();
        ui.begin_frame(&input, Vec2::new(800.0, 600.0));
        let id = crate::WidgetId::hashed("sample_field");
        assert_eq!(ui.focused_edit_text(id), None);
        ui.focus_text_input(id, "hello");
        assert_eq!(ui.focused_edit_text(id), Some("hello"));
        ui.clear_text_focus();
        assert_eq!(ui.focused_edit_text(id), None);
        ui.end_frame();
    }
}
