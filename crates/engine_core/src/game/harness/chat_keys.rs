use super::{attachment, clipboard, panel, Harness, REMOVE_PREVIEW};
use ui::TextEditState;
use winit::keyboard::{KeyCode, PhysicalKey};
impl Harness {
    pub(super) fn press_chat_key(&mut self, key: PhysicalKey, text: Option<&str>, repeat: bool) {
        use KeyCode::*;
        let shift = self.modifiers.shift_key();
        match key {
            PhysicalKey::Code(F8 | Escape) if !repeat => {
                self.composer.forget_pointer();
                self.open = !self.open;
                if !self.open {
                    self.leave_reader();
                    if self.chat.error == Some(REMOVE_PREVIEW) {
                        self.chat.error = None;
                    }
                    self.chat.hide_attachment();
                    self.preview.cancel();
                }
            }
            PhysicalKey::Code(direction @ (PageUp | PageDown))
                if !self.chat.pending && self.chat.has_selection() =>
            {
                if repeat || self.preview.moved {
                    return;
                }
                self.preview.moved = true;
                let page = self.preview.source_page;
                self.preview.source_page = if direction == PageUp {
                    page.saturating_sub(1)
                } else {
                    (page + 1).min(self.preview.source_pages.saturating_sub(1))
                };
                self.preview.visible = false;
            }
            PhysicalKey::Code(PageUp) => self.scroll_by(4),
            PhysicalKey::Code(PageDown) => self.scroll_by(-4),
            _ if self.chat.pending => {}
            PhysicalKey::Code(Enter | NumpadEnter | F9) if self.preview.busy() => {}
            PhysicalKey::Code(code @ (F1 | F2)) if self.chat.combined() && !repeat => {
                if code == F1 {
                    self.chat.next_item();
                } else if self.preview.visible {
                    self.chat.review_item();
                }
                self.preview.visible = false;
            }
            PhysicalKey::Code(F7) if self.chat.has_selection() => {
                if key == PhysicalKey::Code(F7) && !repeat {
                    self.chat.remove_item();
                    self.chat.error = None;
                }
            }
            PhysicalKey::Code(F7 | F10) if self.chat.claude => {
                self.chat.error = Some("Claude accepts text only.");
            }
            PhysicalKey::Code(F7) if !repeat => self.toggle(attachment::Kind::State),
            PhysicalKey::Code(F10) if !repeat => self.toggle(attachment::Kind::Screenshot),
            PhysicalKey::Code(Enter | NumpadEnter) if shift => {
                if !repeat && !self.replace_selection("\n") {
                    self.clipboard_notice = Some("Message limit reached.");
                }
            }
            PhysicalKey::Code(Enter | NumpadEnter) if !repeat => {
                if self.chat.attachment.is_some() && self.modifiers != clipboard::COMMAND {
                    return;
                }
                if !self.project_ready() {
                    return;
                }
                if !self.draft.text.trim().is_empty()
                    && (self.chat.attachment.is_none() || self.preview.visible)
                {
                    self.chat.draft.clone_from(&self.draft.text);
                    self.scroll = 0;
                    self.preview.visible = false;
                    self.leave_reader();
                    self.chat.send(false);
                }
            }
            PhysicalKey::Code(F9) if !repeat => {
                self.chat.send(true);
                self.draft = TextEditState::default();
                self.layout = panel::Layout::default();
                self.scroll = 0;
            }
            PhysicalKey::Code(direction @ (ArrowUp | ArrowDown)) => {
                if shift {
                    self.chat.recall_depth = 0;
                }
                if shift || (self.chat.recall_depth == 0 && !self.draft.text.is_empty()) {
                    self.composer
                        .vertical(&mut self.draft, direction == ArrowDown, shift);
                    return;
                }
                if repeat {
                    return;
                }
                let depth = if direction == ArrowUp {
                    self.chat.recall_depth + 1
                } else {
                    self.chat.recall_depth.saturating_sub(1)
                };
                if let Some(question) = self.chat.recall(depth) {
                    self.draft.text = question;
                    self.draft.end(false);
                }
            }
            PhysicalKey::Code(Backspace) => self.draft.backspace(),
            PhysicalKey::Code(Delete) => self.draft.delete(),
            PhysicalKey::Code(ArrowLeft) => self.draft.move_left(shift),
            PhysicalKey::Code(ArrowRight) => self.draft.move_right(shift),
            PhysicalKey::Code(Home) => self.draft.home(shift),
            PhysicalKey::Code(End) => self.draft.end(shift),
            _ => {
                for character in text
                    .unwrap_or_default()
                    .chars()
                    .filter(|value| !value.is_control())
                {
                    if !self.replace_selection(character.encode_utf8(&mut [0; 4])) {
                        self.clipboard_notice = Some("Message limit reached.");
                        break;
                    }
                }
            }
        }
        if self.draft.selected_range().is_some() {
            self.chat.recall_depth = 0;
        }
        if self.chat.recall_depth > 0
            && self
                .chat
                .questions
                .iter()
                .rev()
                .nth(self.chat.recall_depth - 1)
                != Some(&self.draft.text)
        {
            self.chat.recall_depth = 0;
        }
    }
}
