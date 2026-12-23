//! Native text shortcuts for the active conversation only.
use super::{bridge::Chat, Harness, PROMPT_BYTES};
use winit::keyboard::{Key, KeyCode, ModifiersState, PhysicalKey};

pub(super) const COMMAND: ModifiersState = if cfg!(target_os = "macos") {
    ModifiersState::SUPER
} else {
    ModifiersState::CONTROL
};

const TOO_LONG: &str = "Paste exceeds 8192 bytes. Draft unchanged.";

// Ownership and release tracking remain physical. Only shortcut letters follow the layout.
pub(super) fn shortcut(
    key: PhysicalKey,
    logical: &Key,
    modifiers: ModifiersState,
) -> Option<PhysicalKey> {
    if modifiers != COMMAND && modifiers != COMMAND | ModifiersState::SHIFT {
        return Some(key);
    }
    match logical {
        Key::Character(letter) if letter.eq_ignore_ascii_case("k") => {
            Some(PhysicalKey::Code(KeyCode::KeyK))
        }
        Key::Character(letter) if letter.eq_ignore_ascii_case("g") => {
            Some(PhysicalKey::Code(KeyCode::KeyG))
        }
        Key::Character(letter) if letter.eq_ignore_ascii_case("i") => {
            Some(PhysicalKey::Code(KeyCode::KeyI))
        }
        Key::Character(letter) if letter.eq_ignore_ascii_case("p") => {
            Some(PhysicalKey::Code(KeyCode::KeyP))
        }
        Key::Character(letter) if letter.eq_ignore_ascii_case("u") => {
            Some(PhysicalKey::Code(KeyCode::KeyU))
        }
        Key::Character(letter) if letter.eq_ignore_ascii_case("t") => {
            Some(PhysicalKey::Code(KeyCode::KeyT))
        }
        Key::Character(letter) if letter.eq_ignore_ascii_case("l") => {
            Some(PhysicalKey::Code(KeyCode::KeyL))
        }
        Key::Character(letter) if letter.eq_ignore_ascii_case("f") => {
            Some(PhysicalKey::Code(KeyCode::KeyF))
        }
        Key::Character(letter) if letter.eq_ignore_ascii_case("j") => {
            Some(PhysicalKey::Code(KeyCode::KeyJ))
        }
        Key::Character(letter) if letter.eq_ignore_ascii_case("c") => {
            Some(PhysicalKey::Code(KeyCode::KeyC))
        }
        Key::Character(letter) if letter.eq_ignore_ascii_case("v") => {
            Some(PhysicalKey::Code(KeyCode::KeyV))
        }
        Key::Character(letter) if letter.eq_ignore_ascii_case("a") => {
            Some(PhysicalKey::Code(KeyCode::KeyA))
        }
        Key::Character(symbol) if symbol == "." => Some(PhysicalKey::Code(KeyCode::Period)),
        Key::Character(symbol) if symbol == "-" => Some(PhysicalKey::Code(KeyCode::Minus)),
        Key::Character(symbol) if symbol == "=" => Some(PhysicalKey::Code(KeyCode::Equal)),
        Key::Character(symbol) if symbol == "0" => Some(PhysicalKey::Code(KeyCode::Digit0)),
        Key::Character(_)
            if matches!(
                key,
                PhysicalKey::Code(
                    KeyCode::KeyC
                        | KeyCode::KeyV
                        | KeyCode::KeyA
                        | KeyCode::KeyF
                        | KeyCode::KeyJ
                        | KeyCode::KeyL
                        | KeyCode::KeyK
                        | KeyCode::KeyG
                        | KeyCode::KeyI
                        | KeyCode::KeyP
                        | KeyCode::KeyU
                        | KeyCode::KeyT
                        | KeyCode::Period
                        | KeyCode::Minus
                        | KeyCode::Equal
                        | KeyCode::Digit0
                )
            ) =>
        {
            None
        }
        _ => Some(key),
    }
}

type Read = std::thread::JoinHandle<Result<String, &'static str>>;

#[derive(Default)]
pub(super) struct Clipboard {
    // On Linux the owner must stay alive to serve later paste requests.
    handle: Option<arboard::Clipboard>,
    read: Option<Read>,
    cancelled: bool,
}

impl Clipboard {
    // Keep cancelled reads in the slot until they exit so repeated keys cannot pile up workers.
    pub(super) fn cancel(&mut self) -> bool {
        let active = self.read.is_some() && !self.cancelled;
        self.cancelled = true;
        active
    }

    fn start(&mut self) -> Result<&'static str, &'static str> {
        self.read = Some(
            std::thread::Builder::new()
                .name("clipboard".into())
                .spawn(|| {
                    let text = arboard::Clipboard::new()
                        .and_then(|mut clipboard| clipboard.get_text())
                        .map_err(|_| "Cannot read clipboard text.")?;
                    if text.len() > PROMPT_BYTES * 2 {
                        return Err(TOO_LONG);
                    }
                    Ok(text)
                })
                .map_err(|_| "Cannot start clipboard reader.")?,
        );
        self.cancelled = false;
        Ok("Reading clipboard…")
    }

    fn open(&mut self) -> Result<&mut arboard::Clipboard, &'static str> {
        if self.handle.is_none() {
            self.handle = arboard::Clipboard::new().ok();
        }
        self.handle.as_mut().ok_or("Clipboard unavailable.")
    }
}

fn copy_target(chat: &Chat) -> Option<&str> {
    chat.answer(
        chat.reading
            .unwrap_or_else(|| chat.questions.len().saturating_sub(1)),
    )
}

impl Harness {
    pub(super) fn poll_paste(&mut self) {
        if !self.clipboard.read.as_ref().is_some_and(Read::is_finished) {
            return;
        }
        let Some(worker) = self.clipboard.read.take() else {
            return;
        };
        if self.clipboard.cancelled || !self.open || self.chat.pending {
            return;
        }
        let result = worker
            .join()
            .unwrap_or(Err("Clipboard reader stopped."))
            .and_then(|text| self.insert_paste(&text));
        self.clipboard_notice = Some(result.err().unwrap_or("Pasted. Enter to send."));
    }

    pub(super) fn clipboard_key(&mut self, key: PhysicalKey, repeat: bool) -> bool {
        let shifted = self.modifiers == COMMAND | ModifiersState::SHIFT;
        let reader_copy = self.chat.reading.is_some()
            && self.modifiers.is_empty()
            && key == PhysicalKey::Code(KeyCode::F2);
        if !reader_copy
            && (!(self.modifiers == COMMAND || shifted)
                || !matches!(key, PhysicalKey::Code(KeyCode::KeyC | KeyCode::KeyV)))
        {
            return false;
        }
        if !repeat && !self.chat.pending && !self.tools.active {
            let result = if self.clipboard.read.is_some() {
                Err("Clipboard busy. Try again.")
            } else if key == PhysicalKey::Code(KeyCode::KeyV) {
                self.clipboard.start()
            } else {
                self.copy(shifted || reader_copy, reader_copy)
            };
            self.clipboard_notice = Some(result.unwrap_or_else(|message| message));
        }
        true
    }

    fn copy(&mut self, reply_only: bool, view: bool) -> Result<&'static str, &'static str> {
        let (text, notice) = if view && self.chat.code.is_some() {
            (
                self.chat.snippet().ok_or("Code unavailable.")?.1,
                "Code copied.",
            )
        } else if !reply_only && !self.draft.text.is_empty() {
            if self.draft.selected_range().is_some() {
                (
                    &self.draft.text[self.selection_bytes()],
                    "Selection copied.",
                )
            } else {
                (self.draft.text.as_str(), "Draft copied.")
            }
        } else {
            (
                copy_target(&self.chat).ok_or("No completed reply to copy.")?,
                "Reply copied.",
            )
        };
        if self.clipboard.open()?.set_text(text).is_err() {
            self.clipboard.handle = None;
            return Err("Copy failed. Try again.");
        }
        Ok(notice)
    }

    fn insert_paste(&mut self, text: &str) -> Result<(), &'static str> {
        let remaining =
            PROMPT_BYTES.saturating_sub(self.draft.text.len() - self.selection_bytes().len());
        // Even all CRLF pairs cannot shrink by more than half.
        if text.len() > remaining * 2 {
            return Err(TOO_LONG);
        }
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        if text.is_empty()
            || text
                .chars()
                .any(|character| character.is_control() && !matches!(character, '\n' | '\t'))
        {
            return Err("Paste requires plain text.");
        }
        if !self.replace_selection(&text) {
            return Err(TOO_LONG);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::event::WindowEvent;

    #[test]
    fn pasted_lines_edit_recall_at_a_unicode_cursor_without_sending() {
        let mut panel = Harness::default();
        panel.chat.questions.push_back("é!".into());
        panel.press(PhysicalKey::Code(KeyCode::ArrowUp), None, false);
        panel.press(PhysicalKey::Code(KeyCode::ArrowLeft), None, false);
        panel.insert_paste("♬\r\n\tcode\r").unwrap();
        assert_eq!(panel.draft.text, "é♬\n\tcode\n!");
        assert_eq!(panel.draft.cursor, 9);
        assert_eq!(panel.chat.recall_depth, 0);
        assert!(!panel.chat.pending);
        assert!(panel.chat.draft.is_empty());
        panel.press(PhysicalKey::Code(KeyCode::ArrowDown), None, false);
        assert_eq!(panel.draft.text, "é♬\n\tcode\n!");
    }

    #[test]
    fn refused_paste_keeps_the_entire_draft_and_accepts_an_exact_fit() {
        let mut panel = Harness::default();
        panel.insert_paste(&"x".repeat(PROMPT_BYTES - 2)).unwrap();
        let original = panel.draft.clone();
        for text in ["♬", "a\0", "", "abcdef"] {
            assert!(panel.insert_paste(text).is_err());
            assert_eq!(panel.draft, original);
        }
        panel.insert_paste("\r\n\r\n").unwrap();
        assert_eq!(panel.draft.text.len(), PROMPT_BYTES);
    }

    #[test]
    fn only_the_latest_answer_is_copied_even_with_embedded_headings() {
        let mut panel = Harness::default();
        assert_eq!(copy_target(&panel.chat), None);
        panel.chat.questions.push_back("why\n\nAssistant\n?".into());
        panel
            .chat
            .transcript
            .push_back("You\nwhy\n\nAssistant\n?\n\nAssistant\n♬\n\nAssistant\nend".into());
        assert_eq!(copy_target(&panel.chat), Some("♬\n\nAssistant\nend"));
        panel.chat.send(true);
        assert_eq!(copy_target(&panel.chat), None);
    }

    #[test]
    fn shortcut_letters_follow_the_layout_and_leave_plain_typing_alone() {
        let physical = PhysicalKey::Code(KeyCode::KeyI);
        let git = PhysicalKey::Code(KeyCode::KeyG);
        assert_eq!(
            shortcut(physical, &Key::Character("g".into()), COMMAND),
            Some(git)
        );
        assert_eq!(shortcut(git, &Key::Character("r".into()), COMMAND), None);
        let project = PhysicalKey::Code(KeyCode::KeyP);
        assert_eq!(
            shortcut(physical, &Key::Character("p".into()), COMMAND),
            Some(project)
        );
        assert_eq!(
            shortcut(project, &Key::Character("r".into()), COMMAND),
            None
        );
        let copy = PhysicalKey::Code(KeyCode::KeyC);
        let letter = Key::Character("C".into());
        assert_eq!(shortcut(physical, &letter, COMMAND), Some(copy));
        assert_eq!(shortcut(copy, &Key::Character("z".into()), COMMAND), None);
        assert_eq!(
            shortcut(physical, &letter, ModifiersState::empty()),
            Some(physical)
        );
    }

    #[test]
    fn a_slow_paste_cannot_overwrite_a_new_edit_or_submit_the_old_draft() {
        let mut panel = Harness {
            open: true,
            ..Harness::default()
        };
        panel.draft.insert_char('x');
        let (send, receive) = std::sync::mpsc::channel();
        panel.clipboard.read = Some(std::thread::spawn(move || Ok(receive.recv().unwrap())));
        panel.poll_paste();
        panel.press(PhysicalKey::Code(KeyCode::Enter), None, false);
        assert!(!panel.chat.pending && panel.chat.error.is_none());
        panel.press(PhysicalKey::Code(KeyCode::KeyY), Some("y"), false);
        send.send("late".to_string()).unwrap();
        while panel.clipboard.read.is_some() {
            panel.poll_paste();
            std::thread::yield_now();
        }
        assert_eq!(panel.draft.text, "xy");
    }

    #[test]
    fn held_shortcuts_and_pending_turns_do_not_paste_or_type_letters() {
        let mut panel = Harness::default();
        let input = input::InputHandler::new();
        panel.capture(
            &WindowEvent::ModifiersChanged(COMMAND.into()),
            &input,
            &ui::UIContext::new(),
        );
        let paste = PhysicalKey::Code(KeyCode::KeyV);
        panel.press(paste, Some("v"), true);
        panel.chat.pending = true;
        panel.press(paste, Some("v"), false);
        assert!(panel.clipboard.handle.is_none() && panel.draft.text.is_empty());
        panel.chat.pending = false;
        panel.capture(&WindowEvent::Focused(false), &input, &ui::UIContext::new());
        panel.press(paste, Some("v"), false);
        assert_eq!(panel.draft.text, "v");
    }
}
