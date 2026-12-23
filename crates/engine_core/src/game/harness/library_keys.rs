use super::{clipboard, library::Library, panel::Layout, snapshot::Scope, Harness};
use winit::keyboard::{KeyCode, PhysicalKey};

fn accepts_query_text(modifiers: winit::keyboard::ModifiersState) -> bool {
    // Windows reports AltGr as Control and Alt together.
    (!modifiers.control_key() || modifiers.alt_key()) && !modifiers.super_key()
}

impl Harness {
    pub(super) fn library_key(
        &mut self,
        key: PhysicalKey,
        text: Option<&str>,
        repeat: bool,
    ) -> bool {
        use KeyCode::*;
        if !self.open {
            return false;
        }
        if self.chat.saving_source() {
            return true;
        }
        if let Some(Library::Changes(changes)) = &self.chat.library {
            let action = match key {
                PhysicalKey::Code(Escape | F8) if !repeat => 0,
                PhysicalKey::Code(ArrowUp) => 8,
                PhysicalKey::Code(ArrowDown) => 9,
                PhysicalKey::Code(Enter | NumpadEnter) if !repeat => 10,
                PhysicalKey::Code(F1) if !repeat => 1,
                PhysicalKey::Code(F2) if !repeat => 2,
                PhysicalKey::Code(F3) if !repeat => 3,
                PhysicalKey::Code(F4) if !repeat => 4,
                PhysicalKey::Code(F5) if !repeat => 5,
                PhysicalKey::Code(F6) if !repeat => 6,
                _ if changes.typing() => {
                    let subject = &mut self.chat.git_selection.subject;
                    if key == PhysicalKey::Code(Backspace) {
                        subject.pop();
                    } else if accepts_query_text(self.modifiers) && subject.len() <= 120 {
                        subject.extend(
                            text.unwrap_or_default()
                                .chars()
                                .filter(|c| !c.is_control())
                                .take(121 - subject.len()),
                        );
                    }
                    self.layout = Layout::default();
                    return true;
                }
                _ => return true,
            };
            if action == 0 || self.layout.confirm_visible && self.modifiers.is_empty() {
                self.chat.change_action(action);
                if key == PhysicalKey::Code(F8) {
                    self.open = false;
                }
                self.layout = Layout::default();
                self.scroll = 0;
            }
            return true;
        }
        if key == PhysicalKey::Code(F4)
            && !repeat
            && self.modifiers.is_empty()
            && self.chat.library.is_none()
            && self.chat.can_clear_staged()
            && !self.tools.active
            && self.sessions.menu.is_none()
        {
            self.chat.clear_staged_results();
            self.clipboard_notice = Some("Results cleared. Selection still staged.");
            return true;
        }
        if !repeat
            && matches!(
                key,
                PhysicalKey::Code(F2 | F3 | F4 | F6 | Enter | NumpadEnter)
            )
            && !self.chat.validate_tests(&mut self.sessions.other)
        {
            self.layout = Layout::default();
            self.scroll = 0;
            return true;
        }
        if let Some(Library::Tests(tests)) = &mut self.chat.library {
            if tests.operation.choosing && !matches!(key, PhysicalKey::Code(F8)) {
                match key {
                    PhysicalKey::Code(ArrowDown) => tests.operation.choose(true),
                    PhysicalKey::Code(ArrowUp) => tests.operation.choose(false),
                    PhysicalKey::Code(Enter | NumpadEnter) if !repeat => {
                        tests.choose_operation(&self.chat.retained, &self.chat.verification)
                    }
                    PhysicalKey::Code(Escape) if !repeat => tests.operation.menu_cancel(),
                    PhysicalKey::Code(Backspace) if tests.operation.choice == 1 => {
                        tests.operation.filter.pop();
                    }
                    _ if tests.operation.choice == 1 && accepts_query_text(self.modifiers) => {
                        if let Some(text) = text.filter(|text| !text.chars().any(char::is_control))
                        {
                            if tests.operation.filter.len() <= 96 {
                                tests
                                    .operation
                                    .filter
                                    .extend(text.chars().take(97 - tests.operation.filter.len()));
                            }
                        }
                    }
                    _ => {}
                }
                self.layout = Layout::default();
                self.scroll = 0;
                return true;
            }
        }
        if let Some(Library::Project(browser)) = &mut self.chat.library {
            match key {
                PhysicalKey::Code(Escape | F8) if !repeat => {
                    self.chat.library = None;
                    if key == PhysicalKey::Code(F8) {
                        self.press_chat_key(key, None, false);
                    }
                }
                PhysicalKey::Code(F6)
                    if !repeat && self.layout.confirm_visible && self.modifiers.is_empty() =>
                {
                    browser.confirm()
                }
                PhysicalKey::Code(F3)
                    if !repeat && self.layout.confirm_visible && self.modifiers.is_empty() =>
                {
                    browser.type_path()
                }
                PhysicalKey::Code(F1) if !repeat => browser.cancel(),
                PhysicalKey::Code(F5) if !repeat => browser.refresh(),
                PhysicalKey::Code(F2) if !repeat => browser.toggle(),
                PhysicalKey::Code(Enter | NumpadEnter) if !repeat => browser.activate(),
                PhysicalKey::Code(direction @ (ArrowUp | ArrowDown | PageUp | PageDown)) => {
                    browser.step(
                        matches!(direction, ArrowDown | PageDown),
                        matches!(direction, PageUp | PageDown),
                    );
                }
                PhysicalKey::Code(Backspace) => {
                    let mut query = browser.query().to_owned();
                    query.pop();
                    browser.set_query(query);
                }
                _ if accepts_query_text(self.modifiers) => {
                    if let Some(input) = text.filter(|value| !value.chars().any(char::is_control)) {
                        browser.set_query(format!("{}{input}", browser.query()));
                    } else {
                        return true;
                    }
                }
                _ => return true,
            }
        } else if let Some(Library::Source(viewer)) = &mut self.chat.library {
            let changed = match key {
                PhysicalKey::Code(Escape | F8 | F1)
                    if !repeat && (key != PhysicalKey::Code(F1) || viewer.changes.is_some()) =>
                {
                    self.scroll = self.chat.close_source();
                    self.chat.validate_tests(&mut self.sessions.other);
                    self.layout = Layout::default();
                    if key == PhysicalKey::Code(F8) {
                        self.chat.library = None;
                        self.press_chat_key(key, None, false)
                    }
                    return true;
                }
                PhysicalKey::Code(ArrowLeft) => viewer.select(-1),
                PhysicalKey::Code(ArrowRight) => viewer.select(1),
                PhysicalKey::Code(direction @ (ArrowUp | ArrowDown))
                    if self.modifiers.shift_key() || self.modifiers.control_key() =>
                {
                    viewer.step(direction == ArrowDown, self.modifiers.shift_key())
                }
                PhysicalKey::Code(code @ (F2 | F3)) if !repeat => {
                    self.chat.stage_source(code == F3);
                    self.preview.source_page = 0;
                    self.preview.source_pages = 0;
                    self.preview.visible = false;
                    true
                }
                PhysicalKey::Code(ArrowUp) => viewer.page(false),
                PhysicalKey::Code(ArrowDown) => viewer.page(true),
                PhysicalKey::Code(Enter | NumpadEnter) if !repeat => viewer.open(),
                PhysicalKey::Code(PageUp) => {
                    self.scroll_by(4);
                    return true;
                }
                PhysicalKey::Code(PageDown) => {
                    self.scroll_by(-4);
                    return true;
                }
                _ => return true,
            };
            if !changed {
                return true;
            }
        } else if self.chat.library.is_some() {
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
                PhysicalKey::Code(direction @ (ArrowUp | ArrowDown))
                    if matches!(self.chat.library, Some(Library::Tests(_))) =>
                {
                    if let Some(Library::Tests(tests)) = &mut self.chat.library {
                        if let Some(result) = &mut tests.result {
                            result.step(direction == ArrowDown, self.modifiers.shift_key());
                            tests.remember_selection(
                                tests.saved_slot(
                                    &mut self.chat.retained,
                                    &mut self.chat.verification,
                                ),
                            );
                        }
                    }
                }
                PhysicalKey::Code(Enter | NumpadEnter)
                    if !repeat && matches!(self.chat.library, Some(Library::Tests(_))) =>
                {
                    self.chat.open_diagnostic();
                }
                PhysicalKey::Code(F1 | F3 | F6) if matches!(&self.chat.library, Some(Library::Tests(tests)) if tests.result.is_some()) =>
                {
                    return true;
                }
                PhysicalKey::Code(F3 | F10)
                    if !repeat && matches!(self.chat.library, Some(Library::Manifest(_))) =>
                {
                    if !self.chat.claude && !self.chat.has_state() && !self.chat.editing() {
                        self.chat.library = None;
                        self.toggle(if key == PhysicalKey::Code(F3) {
                            super::attachment::Kind::State
                        } else {
                            super::attachment::Kind::Screenshot
                        });
                    }
                }
                PhysicalKey::Code(code @ (F1 | F2 | F3 | F4 | F6)) if !repeat => {
                    if self.layout.confirm_visible
                        || (code != F6 && !matches!(self.chat.library, Some(Library::Review(_))))
                    {
                        if code == F2 && matches!(self.chat.library, Some(Library::Tests(_))) {
                            self.preview.source_page = 0;
                            self.preview.source_pages = 0;
                            self.preview.visible = false;
                        }
                        let revise =
                            code == F1 && matches!(self.chat.library, Some(Library::Review(_)));
                        self.chat.library_action(match code {
                            F1 => 1,
                            F2 => 2,
                            F3 => 3,
                            F4 => 4,
                            _ => 6,
                        });
                        if revise && self.chat.library.is_none() {
                            self.draft.text.clone_from(&self.chat.draft);
                            self.draft.cursor = self.draft.text.chars().count();
                            self.draft.selection_anchor = None;
                        }
                    }
                }
                _ if matches!(self.chat.library, Some(Library::Tests(_))) => return true,
                _ => {
                    if let Some(Library::Find(query)) = &mut self.chat.library {
                        if key == PhysicalKey::Code(Backspace) {
                            query.pop();
                        } else if accepts_query_text(self.modifiers) {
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
                || (self.chat.attachment.is_some()
                    && !(self.modifiers == clipboard::COMMAND
                        && (key == PhysicalKey::Code(KeyI)
                            || matches!(key, PhysicalKey::Code(KeyL | KeyP))
                            || !self.chat.editing() && key == PhysicalKey::Code(KeyT))))
            {
                return false;
            }
            match key {
                PhysicalKey::Code(KeyI) if self.modifiers == clipboard::COMMAND => {
                    if !repeat {
                        self.chat.manifest(self.draft.text.len());
                    }
                }
                PhysicalKey::Code(KeyG) if self.modifiers == clipboard::COMMAND => {
                    if !repeat {
                        self.chat.changes(self.sessions.test_path());
                    }
                }
                PhysicalKey::Code(KeyP) if self.modifiers == clipboard::COMMAND => {
                    if repeat {
                        return true;
                    }
                    self.chat.browse_project(self.sessions.test_path());
                }
                PhysicalKey::Code(code @ (KeyU | KeyT)) if self.modifiers == clipboard::COMMAND => {
                    if repeat {
                        return true;
                    }
                    if code == KeyU && self.chat.undo.is_empty() {
                        self.clipboard_notice = Some("No source edit to undo in this chat.");
                        return true;
                    }
                    self.leave_reader();
                    if code == KeyT {
                        let project = self.sessions.test_path();
                        self.chat.preview_tests(&mut self.sessions.other, project);
                    } else {
                        self.chat.review_undo()
                    }
                }
                PhysicalKey::Code(KeyL) if self.modifiers == clipboard::COMMAND => {
                    if repeat || self.chat.code.is_some() {
                        return true;
                    }
                    self.chat
                        .sources(self.chat.project.clone(), None, self.scroll);
                }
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
    fn printable_altgr_text_reaches_both_search_fields() {
        use winit::keyboard::ModifiersState;
        assert!(accepts_query_text(
            ModifiersState::CONTROL | ModifiersState::ALT
        ));
        assert!(!accepts_query_text(ModifiersState::CONTROL));
        assert!(!accepts_query_text(ModifiersState::SUPER));
    }
    #[test]
    fn modifiers_and_unbound_keys_keep_the_manual_diagnostic_scroll() {
        use super::super::{diagnostics::Diagnostics, test_runner::Tests};
        use KeyCode::*;
        let mut panel = Harness::default();
        let press = |panel: &mut Harness, code| panel.press(PhysicalKey::Code(code), None, false);
        press(&mut panel, F8);
        let mut tests = Tests::preview(None);
        tests.result = Some(Diagnostics::new("Failed\nerror\n --> a.rs:2:1".into()));
        panel.chat.library = Some(Library::Tests(tests));
        panel.scroll = 15;
        press(&mut panel, PageUp);
        for key in [ShiftLeft, ControlRight, F1, F3, F6, KeyX] {
            press(&mut panel, key);
            assert_eq!(panel.scroll, 11);
        }
        press(&mut panel, ArrowDown);
        assert_eq!(panel.scroll, 0);
    }

    #[test]
    fn diagnostic_preview_needs_explicit_send_and_f7_keeps_the_draft() {
        use super::super::{diagnostics::Diagnostics, test_runner::Tests};
        use KeyCode::*;
        let mut panel = Harness::default();
        let press = |panel: &mut Harness, code| panel.press(PhysicalKey::Code(code), None, false);
        press(&mut panel, F8);
        panel.draft.text = "why".into();
        let mut tests = Tests::preview(None);
        tests.result = Some(Diagnostics::new(
            "Failed\nprivate\nerror\n --> main.rs:3:2".into(),
        ));
        panel.chat.library = Some(Library::Tests(tests));
        press(&mut panel, F4);
        panel.modifiers = winit::keyboard::ModifiersState::SHIFT;
        press(&mut panel, ArrowUp);
        panel.modifiers = Default::default();
        press(&mut panel, F2);
        panel.preview.visible = true;
        press(&mut panel, Enter);
        assert!(!panel.chat.pending);
        assert_eq!(
            panel.chat.attachment.as_ref().unwrap().summary,
            "error\n --> main.rs:3:2"
        );
        press(&mut panel, F7);
        assert!(panel.chat.attachment.is_none());
        assert_eq!(panel.draft.text, "why");
    }

    #[test]
    fn source_keys_preserve_the_reader_scroll_and_draft() {
        use KeyCode::*;
        let mut panel = Harness::default();
        let press = |panel: &mut Harness, code| panel.press(PhysicalKey::Code(code), None, false);
        press(&mut panel, F8);
        panel.chat.record("q".into(), "src/main.rs:8 Cargo.toml");
        panel.draft.text = "draft".into();
        panel.modifiers = clipboard::COMMAND;
        press(&mut panel, PageUp);
        panel.scroll = 9;
        press(&mut panel, KeyL);
        panel.modifiers = Default::default();
        for key in [F3, F4, F7, F9, ArrowRight, Enter] {
            press(&mut panel, key)
        }
        assert!(panel
            .chat
            .library
            .as_ref()
            .unwrap()
            .instructions()
            .contains("Cargo.toml"));
        press(&mut panel, Escape);
        assert_eq!(panel.scroll, 9);
        assert_eq!(panel.chat.reading, Some(0));
        assert_eq!(panel.draft.text, "draft");
        assert!(panel.chat.attachment.is_none() && !panel.chat.pending);
    }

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
