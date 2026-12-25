//! Per-frame synchronization of canvas-drawn editor focus and status messages to
//! web DOM twins (`editor_focus.js`) and native AccessKit trees.

use serde::Serialize;
use ui::FocusedControl;
#[cfg(any(target_arch = "wasm32", test))]
use ui::StatusAnnouncement;

/// Wire payload serialized to `editor_focus.js` (and `playground_focused_control`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FocusedControlPayload {
    pub panel: String,
    pub name: String,
    pub role: &'static str,
    pub value: Option<String>,
    pub checked: Option<bool>,
    pub expanded: Option<bool>,
    pub selected: Option<bool>,
    pub disabled: bool,
    pub invalid: bool,
    pub state: Option<String>,
    pub announcement: String,
}

impl From<&FocusedControl> for FocusedControlPayload {
    fn from(control: &FocusedControl) -> Self {
        Self {
            panel: control.panel.clone(),
            name: control.name.clone(),
            role: control.role.aria_role(),
            value: control.value.clone(),
            checked: control.checked,
            expanded: control.expanded,
            selected: control.selected,
            disabled: control.disabled,
            invalid: control.invalid,
            state: control.state.clone(),
            announcement: control.announcement(),
        }
    }
}

#[cfg(any(target_arch = "wasm32", test))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct StatusPayload<'a> {
    revision: u64,
    text: &'a str,
    is_error: bool,
}

#[cfg(any(target_arch = "wasm32", test))]
#[derive(Debug, Serialize)]
struct EditorFocusUpdate<'a> {
    control: Option<FocusedControlPayload>,
    status: Vec<StatusPayload<'a>>,
}

/// Serialize one focused control for bridge exports (`"null"` when none is focused).
pub fn focused_control_to_json(control: Option<&FocusedControl>) -> String {
    let payload = control.map(FocusedControlPayload::from);
    serde_json::to_string(&payload).unwrap_or_else(|_| "null".to_string())
}

/// Tracks the last control sent to the web twin so idle frames do zero JS work,
/// while forwarding every newly queued status announcement independently.
#[cfg(any(target_arch = "wasm32", test))]
#[derive(Debug, Default)]
pub(crate) struct EditorFocusSync {
    last_control: Option<FocusedControl>,
    mounted: bool,
}

#[cfg(any(target_arch = "wasm32", test))]
impl EditorFocusSync {
    /// Compute the JSON update to send to `editor_focus.js` this frame, or `None`
    /// when nothing changed and no status announcements arrived.
    pub(crate) fn next_web_payload(
        &mut self,
        menu_active: bool,
        control: Option<&FocusedControl>,
        status: &[StatusAnnouncement],
    ) -> Option<String> {
        if menu_active {
            if self.mounted || self.last_control.is_some() {
                self.last_control = None;
                self.mounted = false;
                return Some(String::new());
            }
            return None;
        }
        let control_changed = self.last_control.as_ref() != control;
        if !control_changed && status.is_empty() {
            return None;
        }
        self.last_control = control.cloned();
        if control.is_some() || !status.is_empty() {
            self.mounted = true;
        }
        let update = EditorFocusUpdate {
            control: control.map(FocusedControlPayload::from),
            status: status
                .iter()
                .map(|item| StatusPayload {
                    revision: item.revision,
                    text: item.text.as_str(),
                    is_error: item.is_error,
                })
                .collect(),
        };
        serde_json::to_string(&update).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ui::AccessibleRole;

    #[test]
    fn unchanged_control_emits_no_payload_until_focus_or_status_changes() {
        let mut sync = EditorFocusSync::default();
        let play = FocusedControl::new("Conductor", "Play", AccessibleRole::Button);

        let first = sync.next_web_payload(false, Some(&play), &[]);
        assert!(first.is_some());
        assert_eq!(sync.next_web_payload(false, Some(&play), &[]), None);

        // Status error arrives while focus stays on Play: status still delivers!
        let error = StatusAnnouncement {
            revision: 7,
            text: "Error: Save failed".to_string(),
            is_error: true,
        };
        let with_status = sync
            .next_web_payload(false, Some(&play), &[error])
            .expect("status triggers delivery");
        assert!(with_status.contains("Error: Save failed"));
        assert!(with_status.contains("\"name\":\"Play\""));
    }

    #[test]
    fn active_game_menu_clears_editor_twin_once_and_stays_quiet() {
        let mut sync = EditorFocusSync::default();
        let field = FocusedControl::new("Inspector", "Position X", AccessibleRole::Spinbutton);
        assert!(sync.next_web_payload(false, Some(&field), &[]).is_some());

        assert_eq!(sync.next_web_payload(true, Some(&field), &[]), Some(String::new()));
        assert_eq!(sync.next_web_payload(true, Some(&field), &[]), None);
    }
}
