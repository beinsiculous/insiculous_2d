//! Each project has two independent, process-local conversations.
use super::{bridge::Chat, panel::Layout, Harness};
use std::path::Path;
use ui::TextEditState;
use winit::keyboard::{KeyCode, PhysicalKey};

#[derive(Default)]
pub(super) struct Sessions {
    assets: Option<String>,
    other: Chat,
    other_draft: TextEditState,
    pub menu: Option<String>,
    transfer: Option<String>,
    pub reviewed: bool,
}

fn project_root(assets: &str) -> Option<std::path::PathBuf> {
    let path = Path::new(assets);
    let root = if path.ends_with("assets") {
        path.parent().unwrap_or(path)
    } else {
        path
    };
    Path::new(".")
        .join(root)
        .canonicalize()
        .ok()
        .filter(|path| path.is_dir())
        .map(launcher_path)
}

// Windows canonicalization adds a verbatim prefix that command shims may reject.
fn launcher_path(path: std::path::PathBuf) -> std::path::PathBuf {
    if cfg!(windows) {
        if let Some(normal) = path.to_str().and_then(|text| text.strip_prefix(r"\\?\")) {
            if normal.as_bytes().get(1) == Some(&b':') && normal.len() < 260 {
                return normal.into();
            }
        }
    }
    path
}

impl Harness {
    pub(super) fn bind_project(&mut self, assets: &str) {
        if self.sessions.assets.as_deref() == Some(assets) {
            return;
        }
        let project = project_root(assets);
        if self.sessions.assets.is_some() || self.chat.project.is_some() {
            self.composer.clear_project();
            self.clipboard.cancel();
            self.clipboard_notice = None;
            self.tools = super::scene::Tools::default();
            self.chat = Chat::default();
            self.sessions = Sessions::default();
            self.draft = TextEditState::default();
            self.preview.cancel();
            self.refresh();
        }
        self.chat.project = project.clone();
        self.sessions.assets = Some(assets.to_owned());
        self.sessions.other.project = project;
        self.sessions.other.claude = true;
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
            self.chat.project = Some(root.clone());
            self.sessions.other.project = Some(root);
            return true;
        }
        if project_root(&assets) == previous {
            return true;
        }
        if self.chat.excerpt().is_some() {
            self.chat.error = Some("Project changed. Source not sent.");
            return false;
        }
        self.sessions.assets = None;
        self.bind_project(&assets);
        self.chat.error = Some("Project changed or unavailable. Chat cleared.");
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

    fn choose(&mut self) {
        let Some(root) = &self.chat.project else {
            self.chat.error = Some("Project unavailable. Reopen the project.");
            return;
        };
        let target = if self.chat.claude { "Codex" } else { "Claude" };
        let action = if self.sessions.other.transcript.is_empty() {
            "Start"
        } else {
            "Resume"
        };
        let mut menu = format!(
            "Project\n{}\n\nF1   {action} {target} without sharing\nEsc   Cancel\n\nLocal snapshots are saved manually.\nClaude uses your login or API key.\nIt may see your email and use your plan quota.",
            root.display()
        );
        if !self.chat.claude {
            menu.push_str("\n\nF2   Preview latest exchange for Claude");
        }
        self.leave_reader();
        self.sessions.menu = Some(menu);
        self.chat.error = None;
    }

    fn prepare_transfer(&mut self) {
        if self.sessions.other.pending
            || !self.sessions.other.draft.is_empty()
            || !self.sessions.other.transcript.is_empty()
            || !self.sessions.other_draft.text.is_empty()
        {
            self.chat.error = Some("Switch to Claude and reset with F9 first.");
            return;
        }
        let Some(latest) = self.chat.transcript.back() else {
            self.chat.error = Some("No completed exchange. F1 starts a separate chat.");
            return;
        };
        let latest = latest.replace("\r\n", "\n").replace('\t', "    ");
        let message = format!("Continue this conversation.\n\n{latest}");
        if message.len() > 8192
            || !message
                .chars()
                .all(|value| value == '\n' || (' '..='~').contains(&value))
        {
            self.chat.error = Some("Use F1 and type a short summary instead.");
            return;
        }
        self.chat.error = None;
        self.sessions.menu = Some(format!(
            "To a fresh Claude chat. Check for secrets.\n\n{message}"
        ));
        self.sessions.transfer = Some(message);
    }

    fn stage_transfer(&mut self, message: String) {
        self.switch_session();
        self.draft.text.clone_from(&message);
        self.draft.end(false);
        self.chat.draft = message;
    }

    pub(super) fn session_key(&mut self, key: PhysicalKey, repeat: bool) -> bool {
        use KeyCode::*;
        if self.sessions.menu.is_none() {
            if key != PhysicalKey::Code(F5) {
                return false;
            }
            if !repeat && !self.chat.pending {
                if self.preview.busy() || self.chat.attachment.is_some() {
                    self.chat.error = Some("Remove the attachment before switching.");
                } else {
                    if !self.project_ready() {
                        return true;
                    }
                    self.choose();
                    self.refresh();
                }
            }
            return true;
        }
        if repeat {
            return true;
        }
        let transferring = self.sessions.transfer.is_some();
        match key {
            PhysicalKey::Code(Escape | F5 | F8) => {
                self.chat.error = None;
                if key == PhysicalKey::Code(F8) {
                    self.open = false;
                }
            }
            PhysicalKey::Code(F1) if !transferring && self.sessions.reviewed => {
                self.chat.error = None;
                self.switch_session()
            }
            PhysicalKey::Code(F2)
                if !transferring && self.sessions.reviewed && !self.chat.claude =>
            {
                self.prepare_transfer();
                self.refresh();
                return true;
            }
            PhysicalKey::Code(F3) if transferring && self.sessions.reviewed => {
                if !self.project_ready() {
                    return true;
                }
                if let Some(message) = self.sessions.transfer.take() {
                    self.stage_transfer(message);
                    self.chat.send(false);
                }
            }
            _ => return true,
        }
        self.sessions.menu = None;
        self.sessions.transfer = None;
        self.refresh();
        true
    }

    pub(super) fn menu_status(&self) -> &'static str {
        if !self.sessions.reviewed {
            "Enlarge window or Esc to cancel"
        } else if self.sessions.transfer.is_some() {
            "F3 send to Claude    Esc cancel"
        } else {
            self.chat.error.unwrap_or("Select a session or press Esc")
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
    fn closed_panel_leaves_session_shortcut_to_the_game() {
        let mut panel = Harness::default();
        assert!(!panel.owns(
            PhysicalKey::Code(F5),
            winit::event::ElementState::Pressed,
            false,
            &input::InputHandler::new()
        ));
    }
}
