//! Each project has two independent, process-local conversations.
use super::{bridge::Chat, panel::Layout, Harness};
use std::path::Path;
use ui::TextEditState;
use winit::keyboard::{KeyCode, PhysicalKey};

#[derive(Default)]
pub(super) struct Sessions {
    assets: Option<String>,
    pub(super) other: Chat,
    other_draft: TextEditState,
    pub menu: Option<String>,
    transfer: Option<String>,
    selected: Option<usize>,
    reset: bool,
    identity: Option<(u64, u64)>,
    pub reviewed: bool,
}

fn project_path(assets: &str) -> std::path::PathBuf {
    let path = Path::new(assets);
    let root = if path.ends_with("assets") {
        path.parent().unwrap_or(path)
    } else {
        path
    };
    Path::new(".").join(root)
}

impl Sessions {
    pub(super) fn test_path(&self) -> Option<std::path::PathBuf> {
        self.assets.as_deref().map(project_path)
    }
}

fn project_root(assets: &str) -> Option<std::path::PathBuf> {
    project_path(assets)
        .canonicalize()
        .ok()
        .filter(|path| path.is_dir())
        .map(super::test_runner::launcher_path)
}

impl Harness {
    pub(super) fn bind_project(&mut self, assets: &str) {
        if self.sessions.assets.as_deref() == Some(assets) {
            return;
        }
        let project = project_root(assets);
        if self.sessions.assets.is_some() || self.chat.project.is_some() {
            self.navigator = Default::default();
            self.composer.clear_project();
            self.clipboard.cancel();
            self.clipboard_notice = None;
            if self.tools.active {
                self.switch_tools();
            }
            self.tools = super::scene::Tools::default();
            self.chat
                .change_project(std::mem::take(&mut self.draft.text));
            self.sessions
                .other
                .change_project(std::mem::take(&mut self.sessions.other_draft.text));

            self.sessions = Sessions {
                other: std::mem::take(&mut self.sessions.other),
                ..Sessions::default()
            };
            self.draft = TextEditState::default();
            self.preview.cancel();
            self.refresh();
        }
        self.sessions.identity = project
            .as_deref()
            .and_then(super::retained::directory_identity);
        self.chat.project = project.clone();
        self.sessions.assets = Some(assets.to_owned());
        self.sessions.other.project = project;
        self.sessions.other.claude = !self.chat.claude;
    }

    pub(super) fn project_ready(&mut self) -> bool {
        let Some(assets) = self.sessions.assets.clone() else {
            self.chat.error = Some("Waiting for project. Try again.");
            return false;
        };
        let previous = self.chat.project.clone();
        if previous.is_none() {
            let Some(root) = project_root(&assets) else {
                self.chat.error = Some("Project unavailable. Check the asset directory.");
                return false;
            };
            self.sessions.identity = super::retained::directory_identity(&root);
            if self.sessions.identity.is_none() {
                self.chat.error = Some("Cannot verify project identity. Draft kept.");
                return false;
            }
            self.chat.project = Some(root.clone());
            self.sessions.other.project = Some(root);
            return true;
        }
        let current = project_root(&assets);
        let identity = current
            .as_deref()
            .and_then(super::retained::directory_identity);
        if identity.is_none() || self.sessions.identity.is_none() {
            self.chat.error = Some("Cannot verify project identity. Draft kept.");
            return false;
        }
        if current == previous && identity == self.sessions.identity {
            return true;
        }
        if self.chat.attachment.is_some() {
            self.chat.error = Some("Project changed. Selection not sent.");
            return false;
        }
        self.sessions.assets = None;
        self.bind_project(&assets);

        false
    }

    fn refresh(&mut self) {
        self.layout = Layout::default();
        self.scroll = 0;
        self.sessions.reviewed = false;
    }

    fn switch_session(&mut self) {
        std::mem::swap(&mut self.chat, &mut self.sessions.other);
        std::mem::swap(&mut self.draft, &mut self.sessions.other_draft);
    }

    fn session_prompt(&self, reset: bool) -> String {
        let root = self
            .chat
            .project
            .as_ref()
            .map(|path| super::continuity::visible_path(path))
            .unwrap_or_else(|| "Project unavailable".into());
        if reset && self.tools.active {
            return format!("Reset scene tools?\nDiscard {} draft bytes, scene replies and the last result.\nF6 confirm    Esc cancel",self.draft.text.len());
        }
        if reset {
            self.chat.reset_preview(&root, self.draft.text.len())
        } else {
            self.chat
                .chooser(&self.sessions.other, &root, self.sessions.selected)
        }
    }

    fn prepare_transfer(&mut self) {
        if !self.sessions.other_draft.text.is_empty() {
            self.chat.error = Some("Destination has a draft. Switch first.");
            return;
        }
        match self
            .chat
            .transfer(&self.sessions.other, self.sessions.selected)
        {
            Err(reason) => self.chat.error = Some(reason),
            Ok(message) => {
                self.chat.error = None;
                self.sessions.menu = Some(self.sessions.other.transfer_preview(&message));
                self.sessions.transfer = Some(message);
            }
        }
    }

    fn stage_transfer(&mut self, message: String) {
        self.switch_session();
        self.draft = TextEditState::default();
        self.draft.text.clone_from(&message);
        self.draft.end(false);
        self.chat.error = None;
        self.chat.draft = message;
    }

    pub(super) fn session_key(&mut self, key: PhysicalKey, repeat: bool) -> bool {
        use KeyCode::*;
        if self.sessions.menu.is_none() {
            if !matches!(key, PhysicalKey::Code(F5 | F9)) || !self.open {
                return false;
            }
            if repeat
                || !self.modifiers.is_empty()
                || self.chat.pending
                || self.sessions.other.pending
                || self.preview.busy()
            {
                return true;
            }
            let reset = key == PhysicalKey::Code(F9);
            if !reset && !self.chat.can_switch(&self.sessions.other) {
                self.chat.error = Some("Remove attachments before switching.");
            } else if reset || self.project_ready() {
                self.sessions.reset = reset;
                self.sessions.selected = self.chat.reading;
                self.leave_reader();
                self.chat.error = None;
                self.sessions.menu = Some(self.session_prompt(reset));
                self.refresh();
            }
            return true;
        }
        if repeat {
            return true;
        }
        let cancel = matches!(key, PhysicalKey::Code(Escape | F5 | F8));
        if cancel {
            self.chat.error = None;
            if key == PhysicalKey::Code(F8) {
                self.open = false;
                self.chat.hide_attachment();
                self.preview.cancel();
            }
        } else {
            if !self.modifiers.is_empty()
                || !self.sessions.reviewed
                || self.chat.pending
                || self.sessions.other.pending
                || (!self.sessions.reset && !self.project_ready())
            {
                return true;
            }
            if self.sessions.reset {
                if key != PhysicalKey::Code(F6)
                    || self.sessions.menu.as_ref() != Some(&self.session_prompt(true))
                {
                    return true;
                }
                if self.tools.active {
                    self.tools.last_result = None;
                }
                self.chat.send(true);
                self.preview.cancel();
                self.draft = TextEditState::default();
                self.composer.clear_project();
            } else if !self.chat.can_switch(&self.sessions.other) {
                return true;
            } else if let Some(message) = self.sessions.transfer.as_ref() {
                if key != PhysicalKey::Code(F3) {
                    return true;
                }
                if !self.sessions.other_draft.text.is_empty()
                    || self
                        .chat
                        .transfer(&self.sessions.other, self.sessions.selected)
                        .as_ref()
                        != Ok(message)
                {
                    self.chat.error = Some("Session changed. Preview again.");
                } else {
                    self.stage_transfer(message.clone());
                }
            } else {
                match key {
                    PhysicalKey::Code(F1) => {
                        self.chat.error = None;
                        self.switch_session();
                    }
                    PhysicalKey::Code(F2) => {
                        self.prepare_transfer();
                        self.refresh();
                        return true;
                    }
                    PhysicalKey::Code(F3 | F4) => {
                        let recover = key == PhysicalKey::Code(F4);
                        match self
                            .chat
                            .reuse(self.sessions.selected, &self.draft.text, recover)
                        {
                            Ok(question) => {
                                self.draft.text = question;
                                if !recover {
                                    self.chat.select_reply(self.sessions.selected);
                                }
                                self.draft.end(false);
                                if recover {
                                    self.chat.recovered();
                                }
                            }
                            Err(reason) => {
                                self.chat.error = Some(reason);
                                return true;
                            }
                        }
                    }
                    _ => return true,
                }
            }
        }
        self.sessions.menu = None;
        self.sessions.transfer = None;
        self.sessions.selected = None;
        self.sessions.reset = false;
        self.refresh();
        true
    }

    pub(super) fn menu_status(&self) -> &'static str {
        if !self.sessions.reviewed {
            "Enlarge window or Esc to cancel"
        } else if self.sessions.transfer.is_some() {
            "F3 copy to draft    Esc cancel"
        } else if self.sessions.reset {
            "F6 reset this chat    Esc cancel"
        } else {
            self.chat
                .error
                .unwrap_or("Select a session action or press Esc")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use KeyCode::*;

    fn press(panel: &mut Harness, key: KeyCode) {
        panel.press(PhysicalKey::Code(key), None, false);
    }

    fn conversation() -> Harness {
        let mut panel = Harness::default();
        panel.bind_project("assets");
        press(&mut panel, F8);
        panel.chat.transcript.push_back("older".into());
        panel.chat.transcript.push_back("latest".into());
        panel.draft.insert_char('x');
        panel
    }

    #[test]
    fn local_history_refuses_an_unbound_project_without_clearing_the_draft() {
        let mut panel = Harness::default();
        press(&mut panel, F8);
        panel.draft.insert_char('x');
        panel.modifiers = super::super::clipboard::COMMAND;
        press(&mut panel, KeyJ);
        assert!(panel.chat.library.is_none());
        assert_eq!(panel.draft.text, "x");
    }

    #[test]
    fn snapshots_keep_both_live_chats_when_the_directory_disappears() {
        let project = tempfile::tempdir().unwrap();
        let mut panel = Harness::default();
        panel.bind_project(project.path().to_str().unwrap());
        press(&mut panel, F8);
        panel.chat.record("active".into(), "reply");
        panel.draft.insert_char('x');
        panel.sessions.other.record("parked".into(), "reply");
        panel.sessions.other_draft.insert_char('y');
        drop(project);
        panel.modifiers = super::super::clipboard::COMMAND;
        press(&mut panel, KeyJ);
        assert_eq!(panel.draft.text, "x");
        assert_eq!(panel.sessions.other_draft.text, "y");
        assert_eq!(panel.chat.answer(0), Some("reply"));
        assert_eq!(panel.sessions.other.answer(0), Some("reply"));
        assert!(panel.chat.library.is_some());
    }

    #[test]
    fn preview_needs_separate_visible_confirmation_and_escape_discards_it() {
        let mut panel = conversation();
        press(&mut panel, F5);
        panel.sessions.reviewed = true;
        press(&mut panel, F2);
        assert_eq!(
            panel.sessions.transfer.as_deref(),
            Some("Continue this conversation.\n\nlatest")
        );
        press(&mut panel, F3);
        assert!(!panel.chat.claude && !panel.chat.pending);
        panel.sessions.reviewed = true;
        panel.press(PhysicalKey::Code(F3), None, true);
        press(&mut panel, Enter);
        press(&mut panel, Escape);
        assert!(panel.sessions.transfer.is_none() && !panel.chat.pending);
        assert_eq!(panel.draft.text, "x");
    }

    #[test]
    fn switching_resumes_only_the_selected_project_and_reset_preserves_provider() {
        let mut panel = conversation();
        press(&mut panel, F5);
        panel.sessions.reviewed = true;
        press(&mut panel, F1);
        assert!(
            panel.chat.claude && panel.chat.transcript.is_empty() && panel.draft.text.is_empty()
        );
        press(&mut panel, F9);
        assert!(panel.sessions.reset);
        panel.sessions.reviewed = true;
        press(&mut panel, F6);
        assert!(panel.chat.claude && panel.chat.project.is_some());
        press(&mut panel, F10);
        assert!(!panel.preview.busy());
        press(&mut panel, F5);
        panel.sessions.reviewed = true;
        press(&mut panel, F1);
        assert_eq!(panel.draft.text, "x");
        assert_eq!(panel.chat.transcript.len(), 2);
        press(&mut panel, F5);
        panel.sessions.reviewed = true;
        press(&mut panel, F2);
        panel.bind_project("../assets");
        assert!(panel.sessions.transfer.is_none() && panel.sessions.menu.is_none());
        assert!(panel.chat.transcript.is_empty() && panel.sessions.other.transcript.is_empty());
        assert!(panel.draft.text.is_empty());
        assert_eq!(panel.chat.recovery.as_deref(), Some("x"));
    }

    #[test]
    fn attachments_existing_destination_and_hidden_text_block_transfer() {
        let mut panel = conversation();
        press(&mut panel, F7);
        press(&mut panel, F5);
        assert!(panel.sessions.menu.is_none());
        panel.preview.cancel();
        panel.sessions.other.transcript.push_back("private".into());
        panel.prepare_transfer();
        assert!(panel.sessions.transfer.is_none());
        panel.sessions.other.transcript.clear();
        panel.chat.transcript.push_back("hidden\u{202e}".into());
        panel.prepare_transfer();
        assert!(panel.sessions.transfer.is_none());
    }

    #[test]
    fn unavailable_project_keeps_unsent_draft_and_explains_the_block() {
        let mut panel = Harness::default();
        press(&mut panel, F8);
        panel.draft.insert_char('x');
        press(&mut panel, Enter);
        assert!(panel.chat.error.is_some());
        panel.bind_project("Cargo.toml");
        press(&mut panel, Enter);
        assert_eq!(panel.draft.text, "x");
        assert!(panel.chat.error.is_some() && !panel.chat.pending);
    }

    #[test]
    fn staged_message_matches_preview_and_survives_switching_after_failure() {
        let mut panel = conversation();
        panel.chat.transcript.push_back("line\r\n\tcode".into());
        panel.prepare_transfer();
        let message = panel.sessions.transfer.take().unwrap();
        assert!(message.ends_with("line\n    code"));
        assert!(panel.sessions.menu.take().unwrap().ends_with(&message));
        panel.stage_transfer(message.clone());
        panel.chat.error = Some("failed");
        assert_eq!(panel.draft.text, message);
        assert_eq!(panel.draft.cursor, message.len());
        panel.switch_session();
        panel.prepare_transfer();
        assert!(panel.sessions.transfer.is_none());
        press(&mut panel, F5);
        panel.sessions.reviewed = true;
        press(&mut panel, F1);
        assert_eq!(panel.draft.text, message);
        assert_eq!(panel.chat.draft, message);
        assert!(panel.sessions.other.error.is_none());
    }

    #[test]
    fn selected_exchange_stays_selected_and_transfer_only_populates_a_draft() {
        let mut panel = conversation();
        panel.chat.transcript.clear();
        panel.chat.record("public".into(), "selected");
        panel.chat.record("private".into(), "latest");
        panel.draft = TextEditState::default();
        panel.chat.select_reply(Some(0));
        press(&mut panel, F5);
        panel.sessions.reviewed = true;
        press(&mut panel, F3);
        assert_eq!(panel.draft.text, "public");
        press(&mut panel, F5);
        panel.sessions.reviewed = true;
        press(&mut panel, F2);
        panel.sessions.reviewed = true;
        press(&mut panel, F3);
        assert!(panel.chat.claude && !panel.chat.pending);
        assert_eq!(
            panel.draft.text,
            "Continue this conversation.\n\nYou\npublic\n\nAssistant\nselected"
        );
        assert_eq!(panel.sessions.other_draft.text, "public");
    }

    #[test]
    fn an_unsupported_shortcut_does_not_type_into_a_reset_draft() {
        let mut panel = conversation();
        press(&mut panel, F9);
        panel.sessions.reviewed = true;
        press(&mut panel, F6);
        panel.modifiers = super::super::clipboard::COMMAND;
        panel.press(PhysicalKey::Code(KeyZ), Some("z"), false);
        assert!(panel.draft.text.is_empty());
        panel.modifiers =
            winit::keyboard::ModifiersState::CONTROL | winit::keyboard::ModifiersState::ALT;
        panel.press(PhysicalKey::Code(KeyE), Some("€"), false);
        assert_eq!(panel.draft.text, "€");
    }

    #[test]
    fn closed_panel_leaves_session_shortcut_to_the_game() {
        let mut panel = Harness::default();
        assert!(!panel.owns(
            PhysicalKey::Code(F5),
            winit::event::ElementState::Pressed,
            false,
            &input::InputHandler::new()
        ));
    }
    #[test]
    fn unavailable_project_reset_waits_for_approval_and_keeps_other_chat() {
        let project = tempfile::tempdir().unwrap();
        let mut panel = Harness::default();
        panel.bind_project(project.path().to_str().unwrap());
        press(&mut panel, F8);
        panel.chat.record("active".into(), "reply");
        panel.sessions.other.record("other".into(), "reply");
        drop(project);
        press(&mut panel, F9);
        assert_eq!(panel.sessions.other.answer(0), Some("reply"));
        assert_eq!(panel.chat.answer(0), Some("reply"));
        assert!(panel.sessions.reset);
        panel.sessions.reviewed = true;
        press(&mut panel, F6);
        assert!(panel.chat.transcript.is_empty());
        assert_eq!(panel.sessions.other.answer(0), Some("reply"));
    }

    #[test]
    fn project_change_preserves_the_active_assistant_and_both_recoveries() {
        let project = tempfile::tempdir().unwrap();
        let mut panel = conversation();
        panel.switch_session();
        panel.draft.insert_char('y');
        panel.bind_project(project.path().to_str().unwrap());
        assert!(panel.chat.claude);
        assert_eq!(panel.chat.recovery.as_deref(), Some("y"));
        assert_eq!(panel.sessions.other.recovery.as_deref(), Some("x"));
    }

    #[test]
    fn missing_identity_never_discards_history() {
        let mut panel = conversation();
        panel.sessions.identity = None;
        press(&mut panel, F5);
        assert_eq!(panel.chat.transcript.len(), 2);
    }

    #[test]
    fn local_reset_works_without_an_open_project() {
        let mut panel = Harness::default();
        press(&mut panel, F8);
        panel.draft.insert_char('x');
        press(&mut panel, F9);
        assert!(panel.sessions.reset);
        assert_eq!(panel.draft.text, "x");
    }
}
