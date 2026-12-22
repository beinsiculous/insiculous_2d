//! Native development chat. Capture keystrokes before either input dispatch path.

mod attachment;
mod bridge;
mod clipboard;
mod composer;
mod library;
mod library_keys;
mod panel;
mod replies;
mod scene;
mod sessions;
mod snapshot;

use bridge::{Chat, MAX_MESSAGE_BYTES as PROMPT_BYTES};
use input::InputHandler;
use std::collections::HashSet;
use ui::TextEditState;
use winit::event::{ElementState, WindowEvent};
use winit::keyboard::{KeyCode, PhysicalKey};

const REMOVE_PREVIEW: &str = "Remove the preview before exporting or clearing pins.";

#[derive(Default)]
pub(super) struct Harness {
    pub(super) bookmarks: Option<crate::bookmarks::Bookmarks>,
    tools: scene::Tools,
    open: bool,
    clipboard: clipboard::Clipboard,
    composer: composer::Composer,
    modifiers: winit::keyboard::ModifiersState,
    clipboard_notice: Option<&'static str>,
    captured: HashSet<PhysicalKey>,
    draft: TextEditState,
    chat: Chat,
    sessions: sessions::Sessions,
    preview: attachment::Preview,
    scroll: usize,
    layout: panel::Layout,
}

impl Harness {
    pub(super) fn capture(
        &mut self,
        event: &WindowEvent,
        input: &InputHandler,
        ui: &ui::UIContext,
    ) -> bool {
        match event {
            WindowEvent::Focused(false) => {
                self.captured.clear();
                self.clipboard.cancel();
                self.clipboard_notice = None;
                self.composer.forget_pointer();
                self.modifiers = Default::default();
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                self.layout.confirm_visible = false
            }
            WindowEvent::CursorLeft { .. } => self.composer.forget_pointer(),
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } => {
                let key = event.physical_key;
                if !self.owns(key, event.state, event.repeat, input) {
                    return false;
                }
                if !is_synthetic && event.state == ElementState::Pressed && self.open_or_toggle(key)
                {
                    if let Some(action) =
                        clipboard::shortcut(key, &event.logical_key, self.modifiers)
                    {
                        // Several edit events may precede the next redraw.
                        if matches!(
                            action,
                            PhysicalKey::Code(KeyCode::ArrowUp | KeyCode::ArrowDown)
                        ) {
                            let width = self.composer.width(ui.window_size().x) - 2.0 * panel::PAD;
                            self.composer.refresh_rows(ui, &self.draft, width);
                        }
                        self.press(action, event.text.as_deref(), event.repeat);
                    }
                }
                return true;
            }
            WindowEvent::CursorMoved { position, .. } if self.open => {
                if self.composer.motion(
                    glam::Vec2::new(position.x as f32, position.y as f32),
                    &mut self.draft,
                ) {
                    self.preview.visible = false;
                }
            }
            WindowEvent::MouseInput {
                button: winit::event::MouseButton::Left,
                state,
                ..
            } if self.open => {
                if *state == ElementState::Released {
                    self.composer.cancel();
                } else {
                    self.clipboard.cancel();
                    self.clipboard_notice = None;
                    if self.chat.library.is_none()
                        && self.sessions.menu.is_none()
                        && !self.tools.active
                        && !self.chat.pending
                        && self
                            .composer
                            .press(&mut self.draft, self.modifiers.shift_key())
                    {
                        self.chat.recall_depth = 0;
                    }
                    return true;
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                ..
            } if self.open => return true,
            WindowEvent::MouseWheel { delta, .. } if self.open => {
                if self.showing_transcript() {
                    let lines = self.layout.wheel_lines(delta);
                    self.scroll_by(lines);
                }
                return true;
            }
            _ => {}
        }
        false
    }

    fn leave_reader(&mut self) {
        if self.chat.reading.is_some() {
            self.chat.select_reply(None);
            self.layout = panel::Layout::default();
            self.scroll = 0;
        }
    }

    // The transcript follows the bottom. A focused answer starts at its first row.
    fn scroll_by(&mut self, lines_up: isize) {
        let change = if self.chat.reading.is_some() || self.chat.library.is_some() {
            lines_up.saturating_neg()
        } else {
            lines_up
        };
        self.scroll = self.scroll.saturating_add_signed(change);
    }

    fn showing_transcript(&self) -> bool {
        (self.chat.attachment.is_none() || self.chat.pending)
            && self.sessions.menu.is_none()
            && !(self.tools.active && self.tools.reviewing())
    }

    fn open_or_toggle(&self, key: PhysicalKey) -> bool {
        self.open
            || key == PhysicalKey::Code(KeyCode::F8)
            || (self.bookmarks.is_some() && key == PhysicalKey::Code(KeyCode::F12))
    }

    fn owns(
        &mut self,
        key: PhysicalKey,
        state: ElementState,
        repeat: bool,
        input: &InputHandler,
    ) -> bool {
        if state == ElementState::Released {
            return self.captured.remove(&key);
        }
        if repeat && self.captured.contains(&key) {
            return true;
        }
        if !self.open_or_toggle(key) {
            return false;
        }
        // Repeats and releases for a key held before opening still belong to the game.
        if let PhysicalKey::Code(code) = key {
            if input.key_down_with_queued_events(code) {
                return false;
            }
        }
        self.captured.insert(key);
        true
    }

    fn press(&mut self, key: PhysicalKey, text: Option<&str>, repeat: bool) {
        use KeyCode::*;
        if self.clipboard.cancel() && matches!(key, PhysicalKey::Code(Enter | NumpadEnter)) {
            self.clipboard_notice = Some("Paste cancelled. Check the draft before sending.");
            return;
        }
        if !repeat {
            self.composer.cancel();
            self.clipboard_notice = None;
        }
        if self.library_key(key, text, repeat)
            || self.tool_key(key, repeat)
            || self.session_key(key, repeat)
        {
            return;
        }
        if self.modifiers == clipboard::COMMAND && !self.tools.active {
            match key {
                PhysicalKey::Code(direction @ (PageUp | PageDown)) => {
                    if !repeat && !self.preview.busy() && self.chat.browse(direction == PageUp) {
                        self.layout = panel::Layout::default();
                        self.scroll = 0;
                    }
                    return;
                }
                PhysicalKey::Code(Period) => {
                    if self.chat.pending && !repeat {
                        self.chat.cancel();
                        self.preview.visible = false;
                        self.layout = panel::Layout::default();
                        self.scroll = 0;
                    }
                    return;
                }
                PhysicalKey::Code(KeyA) if !self.chat.pending => {
                    self.chat.recall_depth = 0;
                    self.draft.select_all();
                    return;
                }
                PhysicalKey::Code(code @ (Minus | Equal | Digit0)) => {
                    self.composer.resize(match code {
                        Minus => -64.0,
                        Equal => 64.0,
                        _ => 0.0,
                    });
                    self.preview.visible = false;
                    return;
                }
                _ => {}
            }
        }
        if self.clipboard_key(key, repeat) {
            return;
        }
        if let (Some(bookmarks), PhysicalKey::Code(code)) = (&mut self.bookmarks, key) {
            match code {
                F12 if !repeat => bookmarks.pin(),
                F11 | F6 if !repeat && (self.chat.attachment.is_some() || self.preview.busy()) => {
                    self.chat.error = Some(REMOVE_PREVIEW);
                    return;
                }
                F11 if !repeat => bookmarks.export(),
                F6 if !repeat => bookmarks.clear(),
                F12 | F11 | F6 => return,
                _ => return self.press_chat_key(key, text, repeat),
            }
            self.layout = panel::Layout::default();
            self.scroll = 0;
            return;
        }
        self.press_chat_key(key, text, repeat);
    }

    fn press_chat_key(&mut self, key: PhysicalKey, text: Option<&str>, repeat: bool) {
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
                    self.chat.attachment = None;
                    self.preview.cancel();
                }
            }
            PhysicalKey::Code(PageUp) => self.scroll_by(4),
            PhysicalKey::Code(PageDown) => self.scroll_by(-4),
            _ if self.chat.pending => {}
            PhysicalKey::Code(Enter | NumpadEnter | F9) if self.preview.busy() => {}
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reply_shortcuts_keep_the_draft_and_restore_the_transcript_on_close() {
        let mut panel = Harness::default();
        panel.press(PhysicalKey::Code(KeyCode::F8), None, false);
        panel.draft.text.push_str("typing");
        panel.chat.questions.push_back("why".into());
        panel
            .chat
            .transcript
            .push_back("You\nwhy\n\nAssistant\nanswer".into());
        panel.modifiers = clipboard::COMMAND;
        panel.press(PhysicalKey::Code(KeyCode::PageUp), None, false);
        assert_eq!(panel.chat.reading, Some(0));
        panel.modifiers = Default::default();
        panel.press(PhysicalKey::Code(KeyCode::PageDown), None, false);
        panel.press(PhysicalKey::Code(KeyCode::F4), None, false);
        assert_eq!(panel.scroll, 4);
        assert_eq!(panel.chat.reading, Some(0));
        panel.press(PhysicalKey::Code(KeyCode::Escape), None, false);
        assert_eq!(panel.chat.reading, None);
        assert_eq!(panel.draft.text, "typing");
        assert!(!panel.open);
    }

    #[test]
    fn empty_enter_preserves_reading_and_the_chooser_owns_navigation_until_reset() {
        use KeyCode::*;
        let mut panel = Harness::default();
        panel.bind_project("assets");
        let press = |panel: &mut Harness, code| panel.press(PhysicalKey::Code(code), None, false);
        press(&mut panel, F8);
        panel.chat.questions.push_back("why".into());
        panel
            .chat
            .transcript
            .push_back("You\nwhy\n\nAssistant\nanswer".into());
        panel.modifiers = clipboard::COMMAND;
        press(&mut panel, PageUp);
        panel.modifiers = Default::default();
        press(&mut panel, PageDown);
        press(&mut panel, Enter);
        assert_eq!(panel.scroll, 4);
        assert_eq!(panel.chat.reading, Some(0));
        press(&mut panel, F5);
        assert!(panel.sessions.menu.is_some());
        panel.modifiers = clipboard::COMMAND;
        press(&mut panel, PageUp);
        assert_eq!(panel.chat.reading, None);
        press(&mut panel, Escape);
        press(&mut panel, PageUp);
        assert_eq!(panel.chat.reading, Some(0));
        press(&mut panel, F9);
        assert_eq!(panel.chat.reading, None);
        assert!(panel.chat.transcript.is_empty());
    }

    #[test]
    fn cancellation_stays_in_chat_and_requires_a_fresh_preview() {
        let mut panel = Harness {
            open: true,
            ..Default::default()
        };
        panel.chat.pending = true;
        panel.chat.partial.push_str("partial");
        panel.draft.text.push_str("retry");
        panel.preview.visible = true;
        panel.modifiers = clipboard::COMMAND;
        panel.press(PhysicalKey::Code(KeyCode::Period), None, false);
        assert!(panel.open && !panel.chat.pending && panel.chat.partial.is_empty());
        assert!(!panel.preview.visible);
        assert_eq!(panel.draft.text, "retry");
    }

    #[test]
    fn selecting_a_recalled_question_enters_editing_before_the_next_arrow() {
        let mut panel = Harness::default();
        panel.chat.questions.push_back("old".into());
        panel.chat.questions.push_back("current".into());
        panel.press(PhysicalKey::Code(KeyCode::ArrowUp), None, false);
        panel.modifiers = clipboard::COMMAND;
        panel.press(PhysicalKey::Code(KeyCode::KeyA), None, false);
        panel.modifiers = Default::default();
        panel.press(PhysicalKey::Code(KeyCode::ArrowDown), None, false);
        assert_eq!(panel.draft.text, "current");
        assert_eq!(panel.chat.recall_depth, 0);
    }

    #[test]
    fn recall_only_fills_an_empty_idle_draft_and_leaves_the_cursor_at_the_end() {
        let mut panel = Harness::default();
        panel.chat.questions.push_back("older".into());
        panel.chat.questions.push_back("café".into());
        let recall = PhysicalKey::Code(KeyCode::ArrowUp);
        panel.chat.pending = true;
        panel.press(recall, None, false);
        assert!(panel.draft.text.is_empty());
        panel.chat.pending = false;
        panel.press(recall, None, false);
        let newer = PhysicalKey::Code(KeyCode::ArrowDown);
        panel.press(newer, None, false);
        assert!(panel.draft.text.is_empty());
        panel.press(recall, None, false);
        panel.press(recall, None, false);
        assert_eq!(panel.draft.text, "older");
        panel.press(newer, None, false);
        panel.press(PhysicalKey::Code(KeyCode::KeyA), Some("!"), false);
        panel.press(newer, None, false);
        panel.press(recall, None, false);
        assert_eq!(panel.draft.text, "café!");
        assert!(!panel.chat.pending && panel.chat.attachment.is_none());
    }

    #[test]
    fn the_draft_survives_capture_but_enter_cannot_race_the_preview() {
        let mut panel = Harness::default();
        panel.press(PhysicalKey::Code(KeyCode::F8), None, false);
        panel.press(PhysicalKey::Code(KeyCode::F10), None, false);
        panel.press(PhysicalKey::Code(KeyCode::KeyA), Some("a"), false);
        panel.press(PhysicalKey::Code(KeyCode::Enter), None, false);
        assert!(panel.preview.busy() && !panel.chat.pending);
        panel.press(PhysicalKey::Code(KeyCode::Escape), None, false);
        assert!(!panel.preview.busy());
        assert_eq!(panel.draft.text, "a");
    }

    #[test]
    fn choosing_the_same_attachment_again_removes_it() {
        let mut panel = Harness::default();
        panel.chat.attachment = Some(bridge::Attachment {
            summary: "state".into(),
            png_hex: None,
        });
        panel.press(PhysicalKey::Code(KeyCode::F7), None, false);
        assert!(panel.chat.attachment.is_none() && !panel.preview.busy());
    }

    #[test]
    fn wheel_belongs_to_open_chat_and_accumulates_partial_rows() {
        use winit::dpi::PhysicalPosition;
        use winit::event::{DeviceId, MouseScrollDelta, TouchPhase};
        let input = InputHandler::new();
        let mut panel = Harness::default();
        let wheel = |delta| WindowEvent::MouseWheel {
            device_id: DeviceId::dummy(),
            delta,
            phase: TouchPhase::Moved,
        };
        let up = wheel(MouseScrollDelta::LineDelta(0.0, 1.5));
        let down = wheel(MouseScrollDelta::LineDelta(0.0, -4.0));
        assert!(!panel.capture(&up, &input, &ui::UIContext::new()));
        panel.press(PhysicalKey::Code(KeyCode::F8), None, false);
        assert!(panel.capture(&up, &input, &ui::UIContext::new()));
        assert_eq!(panel.scroll, 1);
        let pixels = wheel(MouseScrollDelta::PixelDelta(PhysicalPosition::new(
            0.0, 12.0,
        )));
        assert!(panel.capture(&pixels, &input, &ui::UIContext::new()));
        assert_eq!(panel.scroll, 2);
        assert!(panel.capture(&down, &input, &ui::UIContext::new()));
        assert_eq!(panel.scroll, 0);
        panel.sessions.menu = Some("Choose".into());
        assert!(panel.capture(&up, &input, &ui::UIContext::new()));
        assert_eq!(panel.scroll, 0);
    }

    #[test]
    fn opening_and_closing_mid_press_preserves_release_ownership() {
        let mut input = InputHandler::new();
        let mut harness = Harness::default();
        let held = PhysicalKey::Code(KeyCode::KeyA);
        input.queue_event(input::InputEvent::KeyPressed(KeyCode::KeyA));
        harness.press(PhysicalKey::Code(KeyCode::F8), None, false);
        assert!(!harness.owns(held, ElementState::Released, false, &input));
        let typed = PhysicalKey::Code(KeyCode::KeyS);
        assert!(harness.owns(typed, ElementState::Pressed, false, &input));
        harness.press(typed, Some("s"), false);
        harness.press(PhysicalKey::Code(KeyCode::Escape), None, false);
        assert!(harness.owns(typed, ElementState::Pressed, true, &input));
        assert!(harness.owns(typed, ElementState::Released, false, &input));
        assert!(!harness.owns(typed, ElementState::Pressed, false, &input));
        assert_eq!(harness.draft.text, "s");
    }
}

#[cfg(test)]
mod bookmark_keys {
    use super::*;

    #[test]
    fn attachment_explains_why_bookmark_controls_are_unavailable() {
        let mut panel = Harness {
            bookmarks: Some(crate::bookmarks::Bookmarks::default()),
            ..Harness::default()
        };
        panel.press(PhysicalKey::Code(KeyCode::F8), None, false);
        panel.chat.attachment = Some(bridge::Attachment {
            summary: "state".into(),
            png_hex: None,
        });
        for code in [KeyCode::F6, KeyCode::F11] {
            panel.chat.error = None;
            panel.press(PhysicalKey::Code(code), None, false);
            assert_eq!(panel.chat.error, Some(REMOVE_PREVIEW));
        }
        panel.press(PhysicalKey::Code(KeyCode::Escape), None, false);
        assert!(panel.chat.error.is_none());
    }

    #[test]
    fn pin_is_opt_in_and_never_types_or_repeats_in_chat() {
        let input = InputHandler::new();
        let mut panel = Harness::default();
        let pin = PhysicalKey::Code(KeyCode::F12);
        assert!(!panel.owns(pin, ElementState::Pressed, false, &input));
        panel.bookmarks = Some(crate::bookmarks::Bookmarks::default());
        assert!(panel.owns(pin, ElementState::Pressed, false, &input));
        panel.press(pin, None, false);
        assert!(!panel.open);
        panel.press(PhysicalKey::Code(KeyCode::F8), None, false);
        panel.press(pin, Some("x"), true);
        assert!(panel.draft.text.is_empty());
        assert!(panel.owns(pin, ElementState::Released, false, &input));
    }
}
