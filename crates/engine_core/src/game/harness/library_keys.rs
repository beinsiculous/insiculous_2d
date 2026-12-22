use super::{clipboard, library::Library, panel::Layout, snapshot::Scope, Harness};
use winit::keyboard::{KeyCode, PhysicalKey};

impl Harness {
    pub(super) fn library_key(
        &mut self,
        key: PhysicalKey,
        text: Option<&str>,
        repeat: bool,
    ) -> bool {
        use KeyCode::*;
        if self.chat.library.is_some() {
            match key {
                PhysicalKey::Code(Escape | F8) if !repeat => {
                    self.chat.library = None;
                    if key == PhysicalKey::Code(F8) {
                        self.press_chat_key(key, None, false)
                    }
                }
                PhysicalKey::Code(PageUp) => {
                    self.scroll_by(4);
                    return true;
                }
                PhysicalKey::Code(PageDown) => {
                    self.scroll_by(-4);
                    return true;
                }
                PhysicalKey::Code(code @ (F1 | F2 | F3 | F4 | F6)) if !repeat => {
                    if code != F6 || self.layout.confirm_visible {
                        self.chat.library_action(match code {
                            F1 => 1,
                            F2 => 2,
                            F3 => 3,
                            F4 => 4,
                            _ => 6,
                        });
                    }
                }
                _ => {
                    if let Some(Library::Find(query)) = &mut self.chat.library {
                        if key == PhysicalKey::Code(Backspace) {
                            query.pop();
                        } else if (!self.modifiers.control_key() || self.modifiers.alt_key())
                            && !self.modifiers.super_key()
                        {
                            query.extend(
                                text.unwrap_or_default()
                                    .chars()
                                    .filter(|letter| !letter.is_control())
                                    .take(64 - query.chars().count()),
                            );
                        }
                    }
                }
            }
        } else {
            if self.tools.active
                || self.sessions.menu.is_some()
                || self.preview.busy()
                || self.chat.pending
                || self.chat.attachment.is_some()
            {
                return false;
            }
            match key {
                PhysicalKey::Code(KeyF | KeyJ) if self.modifiers == clipboard::COMMAND => {
                    if repeat {
                        return true;
                    }
                    let view = if key == PhysicalKey::Code(KeyF) {
                        Library::Find(String::new())
                    } else {
                        // Revalidating for a send can reset both sessions after a move.
                        // A local snapshot belongs to the existing session.
                        if self.chat.project.is_none() {
                            self.clipboard_notice = Some("No project bound. Chat kept.");
                            return true;
                        }
                        Library::snapshots(Scope {
                            app: "engine",
                            project: self.chat.project.clone(),
                        })
                    };
                    self.leave_reader();
                    self.chat.library = Some(view);
                }
                PhysicalKey::Code(F1) if self.chat.reading.is_some() && !repeat => {
                    if !self.chat.cycle_code() {
                        self.clipboard_notice = Some("No code blocks.");
                        return true;
                    }
                }
                _ => return false,
            }
        }
        self.layout = Layout::default();
        self.scroll = 0;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn find_consumes_send_reset_and_tool_keys_without_touching_the_selection() {
        use KeyCode::*;
        let mut panel = Harness::default();
        let press =
            |panel: &mut Harness, code, text| panel.press(PhysicalKey::Code(code), text, false);
        press(&mut panel, F8, None);
        panel.chat.record("q".into(), "~~~\n\tvalue\n~~~");
        panel.draft.text.push_str("draft");
        panel.draft.select_all();
        panel.modifiers = clipboard::COMMAND;
        press(&mut panel, KeyF, None);
        panel.modifiers = Default::default();
        panel.modifiers =
            winit::keyboard::ModifiersState::CONTROL | winit::keyboard::ModifiersState::ALT;
        press(&mut panel, KeyQ, Some("@"));
        assert!(matches!(&panel.chat.library,Some(Library::Find(query)) if query=="@"));
        panel.modifiers = Default::default();
        press(&mut panel, Backspace, None);
        press(&mut panel, KeyV, Some("v"));
        for code in [F5, F7, F9, Enter] {
            press(&mut panel, code, None)
        }
        assert!(!panel.chat.pending);
        assert!(panel.chat.attachment.is_none());
        press(&mut panel, F1, None);
        assert_eq!(panel.chat.reading, Some(0));
        press(&mut panel, F1, None);
        assert_eq!(panel.chat.snippet(), Some(("", "\tvalue\n")));
        assert_eq!(panel.draft.text, "draft");
        assert!(panel.draft.selected_range().is_some());
    }
}
