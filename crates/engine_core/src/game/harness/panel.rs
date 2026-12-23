mod markup;
pub(super) mod navigation;
mod preview;
mod project;
use super::{
    replies::{blocks, Block},
    Harness,
};
use glam::Vec2;
use ui::{Rect, UIContext, UiLayer};

const SIZE: f32 = 16.0;
const STEP: f32 = 23.0;
pub(super) const PAD: f32 = 16.0;

#[derive(Default)]
pub(super) struct Layout {
    pub(super) confirm_visible: bool,
    markup: markup::Markup,
    project: project::Rows,
    width: f32,
    lines: Vec<String>,
    fractional_lines: f64,
    streamed_bytes: usize,
    font: Option<ui::FontHandle>,
    code_lines: std::collections::HashSet<usize>,
}

impl Layout {
    pub(super) fn invalidate_hits(&mut self) {
        self.confirm_visible = false;
        self.markup.visible.clear();
        self.project.visible.clear();
    }

    fn text(&mut self, ui: &UIContext, text: &str) {
        self.lines
            .extend(wrap(ui, &text.replace('\t', "    "), self.width));
    }

    fn answer(&mut self, ui: &UIContext, answer: &str) {
        self.render(ui, blocks(answer));
        self.references(ui, answer);
    }

    fn render(&mut self, ui: &UIContext, blocks: Vec<Block<'_>>) {
        for block in blocks {
            match block {
                Block::Prose(text) => self.prose(ui, text),
                Block::Code { language, text } => {
                    let start = self.lines.len();
                    let width = (self.width - PAD).max(1.0);
                    let heading = if language.is_empty() {
                        "Code".to_owned()
                    } else {
                        format!("Code  /  {language}")
                    };
                    self.lines.extend(wrap(ui, &heading, width));
                    self.lines
                        .extend(wrap(ui, &text.replace('\t', "    "), width));
                    self.code_lines.extend(start..self.lines.len());
                }
            }
        }
    }

    fn diagnostic_scroll(
        &mut self,
        ui: &UIContext,
        output: super::diagnostics::Output,
        visible: usize,
    ) -> usize {
        let (before, current_and_later) = output.text.split_at(output.focus);
        self.text(ui, before);
        let cursor_row = self.lines.len();
        self.text(ui, current_and_later);
        cursor_row.saturating_sub(visible / 2)
    }

    fn build(&mut self, ui: &UIContext, chat: &super::Chat) {
        if let Some(library) = &chat.library {
            if self.project_rows(ui, library) {
                return;
            }
            self.text(ui, &library.instructions());
            if matches!(library,super::library::Library::Changes(changes) if changes.typing()) {
                self.text(
                    ui,
                    &format!(
                        "> {} ({} bytes)",
                        chat.git_selection.subject.escape_default(),
                        chat.git_selection.subject.len()
                    ),
                );
            }
            if matches!(library, super::library::Library::Manifest(_))
                && !chat.claude
                && !chat.has_state()
                && !chat.editing()
            {
                self.text(ui, "F3 add state   F10 add window");
            }
            if matches!(library, super::library::Library::Find(_)) {
                let results = chat.matches();
                if results.is_empty() {
                    self.text(ui, "No matches.");
                }
                for (number, (_, excerpt)) in results.iter().enumerate() {
                    self.text(ui, &format!("\nF{}   {excerpt}", number + 1));
                }
            }
            return;
        }
        if let Some((language, text)) = chat.snippet() {
            self.render(ui, vec![Block::Code { language, text }]);
            return;
        }
        if let Some(index) = chat.reading {
            if let Some(answer) = chat.answer(index) {
                self.answer(ui, answer);
            }
            return;
        }
        for (index, turn) in chat.transcript.iter().enumerate() {
            if index > 0 {
                self.lines.push(String::new());
            }
            if let (Some(question), Some(answer)) = (chat.questions.get(index), chat.answer(index))
            {
                self.text(
                    ui,
                    &format!("You\n{question}\n\nAssistant  /  Reply {}", index + 1),
                );
                self.answer(ui, answer);
            } else {
                self.text(ui, turn);
            }
        }
    }

    /// Within one turn only the last visual row can change when text arrives.
    fn append_reply(&mut self, ui: &UIContext, partial: &str) -> usize {
        if self.streamed_bytes >= partial.len() {
            return 0;
        }
        let previous = self.lines.len();
        let (shown, added) = partial.split_at(self.streamed_bytes);
        let mut tail = String::new();
        if shown.is_empty() {
            if previous > 0 {
                self.lines.push(String::new());
            }
            self.lines
                .extend(wrap(ui, "Assistant (in progress)", self.width));
        } else if !shown.ends_with('\n') {
            tail = self.lines.pop().unwrap_or_default();
        }
        tail.push_str(&added.replace('\t', "    "));
        self.lines.extend(wrap(ui, &tail, self.width));
        self.streamed_bytes = partial.len();
        self.lines.len().saturating_sub(previous)
    }

    pub(super) fn wheel_lines(&mut self, delta: &winit::event::MouseScrollDelta) -> isize {
        use winit::event::MouseScrollDelta;
        // Trackpads often send less than one text row per event.
        self.fractional_lines += match delta {
            MouseScrollDelta::LineDelta(_, vertical) => f64::from(*vertical),
            MouseScrollDelta::PixelDelta(position) => position.y / f64::from(STEP),
        };
        let lines = self.fractional_lines.trunc() as isize;
        self.fractional_lines = self.fractional_lines.fract();
        lines
    }
}

fn wrap(ui: &UIContext, text: &str, width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.lines() {
        let mut line = String::new();
        let mut used = 0.0;
        for character in paragraph.chars() {
            let advance = ui
                .measure_text_styled(character.encode_utf8(&mut [0; 4]), SIZE)
                .x;
            if used + advance > width && !line.is_empty() {
                lines.push(std::mem::take(&mut line));
                used = 0.0;
            }
            line.push(character);
            used += advance;
        }
        lines.push(line);
    }
    lines
}

fn question_hint(depth: usize, count: usize) -> String {
    let position = count - depth + 1;
    let older = if depth < count { "Up older / " } else { "" };
    let down = if depth == 1 { "blank" } else { "newer" };
    format!("Question {position} of {count}   {older}Down {down} / Enter send")
}

impl Harness {
    pub(in crate::game) fn draw(&mut self, ui: &mut UIContext) {
        if self.captured.is_empty() {
            self.navigator.barrier = false;
        }
        self.poll_paste();
        if self.chat.poll_library() {
            self.chat.validate_tests(&mut self.sessions.other);
            self.scroll = 0;
            self.layout = Layout::default();
        }
        if self.chat.poll() {
            self.layout = Layout::default();
            if self.chat.error.is_none() {
                self.draft = ui::TextEditState::default();
                self.scroll = 0;
            }
        }
        if !self.open {
            return;
        }
        self.layout.markup.visible.clear();
        self.layout.project.visible.clear();
        let window = ui.window_size();
        let width = self.composer.width(window.x);
        let left = window.x - width;
        let bounds = Rect::new(left, 0.0, width, window.y);
        let theme = ui.theme().clone();
        let ink = theme.text.color;
        let accent = theme.text_input.focus_ring;
        let x = left + PAD;
        let available = (width - 2.0 * PAD).max(1.0);
        ui.begin_overlay_in(UiLayer::Modal, bounds);
        ui.push_clip_rect(bounds);
        ui.rect(bounds, theme.panel.background.with_alpha(1.0));
        ui.rect(Rect::new(left, 0.0, 2.0, window.y), accent);
        self.composer.update_pointer_space(ui);
        if self.draw_directory(ui, x, available, window.y) {
            ui.pop_clip_rect();
            ui.end_overlay();
            return;
        }
        ui.label_styled("Harness", Vec2::new(x, 34.0), ink, 22.0);
        ui.label_styled(
            if self.chat.library.is_some() {
                if self.chat.claude {
                    "Claude    /    Esc back"
                } else {
                    "Codex    /    Esc back"
                }
            } else if self.tools.active {
                "Scene tools    /    F4 return"
            } else if self.available_tools() {
                if available < 355. {
                    ""
                } else if self.chat.claude {
                    "Claude"
                } else {
                    "Codex"
                }
            } else if self.chat.claude {
                "Claude    /    F5 sessions    /    Esc close"
            } else {
                "Codex    /    F5 sessions    /    Esc close"
            },
            Vec2::new(x + 120.0, 33.0),
            ink,
            14.0,
        );
        ui.rect(Rect::new(x, 49.0, available, 1.0), theme.panel.border);
        let hidden = self.chat.library.is_some()
            || self.sessions.menu.is_some()
            || (self.tools.active && self.tools.reviewing());
        let field = self.composer.field(ui, &self.draft, x, available, hidden);
        if !hidden && !self.tools.active && !self.chat.pending {
            ui.rect_rounded(
                Rect::new(left + 4.0, window.y * 0.5 - 22.0, 4.0, 44.0),
                accent,
                2.0,
            );
        }
        let mut can_send = true;
        if !hidden {
            if self.preview.font != ui.default_font() {
                self.preview.font = ui.default_font();
                self.chat.context.invalidate();
            }
            self.preview.moved = false;
            self.chat.context.resize(available, window.y, field.y);
        }
        if self.preview.revision != self.chat.context.revision {
            self.preview.revision = self.chat.context.revision;
            self.preview.source_page = 0;
        }
        if self.chat.attachment.is_some() && !self.chat.pending && !hidden {
            can_send = self.draw_attachment(ui, x, available, field.y);
        } else {
            let visible = ((field.y - 112.0) / STEP).max(0.0) as usize;
            if self.layout.width != available || self.layout.font != ui.default_font() {
                let mut layout = Layout {
                    width: available,
                    font: ui.default_font(),
                    ..Default::default()
                };
                if self.tools.active && self.tools.reviewing() {
                    layout.text(ui, &self.tools.text().unwrap_or_default());
                } else if let Some(menu) = &self.sessions.menu {
                    layout.text(ui, menu);
                } else {
                    let diagnostics = match &self.chat.library {
                        Some(super::library::Library::Tests(tests)) => tests.result.as_ref(),
                        _ => None,
                    };
                    if let Some(result) = diagnostics {
                        let centered = layout.diagnostic_scroll(ui, result.output(), visible);
                        // Navigation clears the layout. A width or font change only reflows it.
                        if self.layout.lines.is_empty() {
                            self.scroll = centered;
                        }
                    } else {
                        layout.build(ui, &self.chat);
                        if let Some(row) = layout.project.selected {
                            self.scroll = (row + 1).saturating_sub(visible);
                        }
                    }
                    if let Some(bookmarks) = self.bookmarks.as_ref().filter(|_| {
                        !self.tools.active
                            && self.chat.reading.is_none()
                            && self.chat.library.is_none()
                    }) {
                        if !layout.lines.is_empty() {
                            layout.lines.push(String::new());
                        }
                        layout.text(ui, bookmarks.summary());
                    }
                }
                self.layout = layout;
            }
            let added = self.layout.append_reply(ui, &self.chat.partial);
            if self.scroll > 0 {
                self.scroll = self.scroll.saturating_add(added);
            }
            let lines = &self.layout.lines;
            if self.tools.active && self.tools.reviewing() {
                self.tools.visible = available >= 280.0
                    && lines.len() <= visible
                    && lines
                        .iter()
                        .all(|line| ui.measure_text_styled(line, SIZE).x <= available);
            }
            if self.sessions.menu.is_some() {
                self.sessions.reviewed = available >= 280.0
                    && lines.len() <= visible
                    && lines
                        .iter()
                        .all(|line| ui.measure_text_styled(line, SIZE).x <= available);
            }
            self.layout.confirm_visible = self
                .chat
                .library
                .as_ref()
                .is_some_and(super::library::Library::confirming)
                && available >= 280.0
                && lines.len() <= visible
                && lines
                    .iter()
                    .all(|line| ui.measure_text_styled(line, SIZE).x <= available);
            let maximum = lines.len().saturating_sub(visible);
            self.scroll = self.scroll.min(maximum);
            let end = if self.chat.reading.is_some() || self.chat.library.is_some() {
                (self.scroll + visible).min(lines.len())
            } else {
                lines.len() - self.scroll
            };
            let start = end.saturating_sub(visible);
            if visible > 0 && lines.len() > visible && self.showing_transcript() {
                let range = format!(
                    "Rows {}-{} of {}    Wheel or PgUp/Dn",
                    start + 1,
                    end,
                    lines.len()
                );
                ui.label_styled(&range, Vec2::new(x, field.y - 35.0), ink, 14.0);
            }
            self.layout.project.visible_rows(start, end, x, available);
            for row in start..end {
                let index = row - start;
                let baseline = 80.0 + index as f32 * STEP;
                let mut left = x;
                if self.layout.code_lines.contains(&(start + index)) {
                    let top = baseline - SIZE;
                    ui.rect(
                        Rect::new(x, top, available, STEP),
                        theme.text_input.background_focused,
                    );
                    ui.rect(Rect::new(x, top, 2.0, STEP), accent);
                    left += PAD * 0.5;
                }
                self.layout.decorate(
                    ui,
                    row,
                    Vec2::new(left, baseline),
                    !self.chat.pending
                        && !self.tools.active
                        && !self.preview.busy()
                        && self.chat.attachment.is_none(),
                );
                ui.label_styled(
                    &self.layout.lines[row],
                    Vec2::new(left, baseline),
                    ink,
                    SIZE,
                );
            }
            if self.layout.lines.is_empty() && self.tools.active {
                ui.label_styled(
                    "Open a saved scene in Edit mode.",
                    Vec2::new(x, 84.0),
                    ink,
                    SIZE,
                );
            } else if self.layout.lines.is_empty() && !self.chat.claude {
                ui.label_styled("Ask about the project.", Vec2::new(x, 84.0), ink, SIZE);
                ui.label_styled(
                    "F7 previews state. F10 previews this window.",
                    Vec2::new(x, 110.0),
                    ink,
                    SIZE,
                );
            }
        }
        let more =
            self.chat.has_selection() && self.preview.source_page + 1 < self.preview.source_pages;
        self.preview.visible = can_send
            && !more
            && !self.chat.pending
            && !hidden
            && (self.chat.attachment.is_none() || self.chat.context.complete());
        let hint;
        let status = if let Some(library) = &self.chat.library {
            hint = if matches!(library, super::library::Library::Source(viewer) if viewer.explorer.is_some())
            {
                "Shift+click extend   F2 attach   F3 edit   Esc results".into()
            } else if matches!(library, super::library::Library::Source(_)) {
                "Left/Right file   Enter open   F2 attach   F3 edit".into()
            } else if matches!(library, super::library::Library::Find(_)) {
                "Type to find    F1-F4 open reply    Esc back".to_owned()
            } else if let super::library::Library::Project(browser) = library {
                if browser.confirming() && !self.layout.confirm_visible {
                    "Enlarge window to confirm".into()
                } else {
                    browser.controls().into()
                }
            } else if matches!(library, super::library::Library::Tests(tests) if tests.operation.choosing)
            {
                library.controls().join(" ")
            } else if matches!(library, super::library::Library::Tests(tests) if tests.previous()) {
                "Previous · may be stale   F4 next   Enter open   Esc back".into()
            } else if matches!(library, super::library::Library::Tests(_)) && library.busy() {
                library.controls().join(" ")
            } else if library.busy() {
                "Working…".to_owned()
            } else if library.confirming() && !self.layout.confirm_visible {
                "Enlarge window to confirm".to_owned()
            } else {
                library.controls().join("    ")
            };
            &hint
        } else if self.chat.pending {
            if cfg!(target_os = "macos") {
                "Working...    Cmd+. cancel"
            } else {
                "Working...    Ctrl+. cancel"
            }
        } else if self.tools.active && self.sessions.menu.is_none() {
            self.tools.status()
        } else if self.tools.reviewing() && self.sessions.menu.is_none() {
            "F4 review edit (clear attachments first)"
        } else if self.sessions.menu.is_some() {
            self.menu_status()
        } else if self.preview.busy() {
            "Preparing preview..."
        } else if !can_send {
            "Widen panel or window to review"
        } else if more {
            "PgDown to review remaining selection"
        } else if self.chat.attachment.is_some() && !self.chat.context.complete() {
            "PgUp to first page, then review each page"
        } else if let Some(position) = self.chat.position() {
            hint = format!(
                "{position}    {}",
                self.clipboard_notice
                    .or(self.chat.error)
                    .unwrap_or(if self.chat.code.is_some() {
                        "F1 next   F2 copy code"
                    } else {
                        "F1 code   F2 copy reply"
                    })
            );
            &hint
        } else if let Some(error) = self.chat.error {
            error
        } else if let Some(notice) = self.clipboard_notice {
            notice
        } else if self.chat.combined() {
            hint = if self.chat.approved() {
                format!(
                    "{}+Enter send {}",
                    if cfg!(target_os = "macos") {
                        "Cmd"
                    } else {
                        "Ctrl"
                    },
                    self.chat.names()
                )
            } else {
                format!(
                    "F1 next  F2 {}  {}",
                    if self.chat.active_reviewed() {
                        "Reviewed"
                    } else {
                        "Review"
                    },
                    self.chat.names()
                )
            };
            if ui.measure_text_styled(&hint, 15.).x > available {
                self.preview.visible = false;
                "Widen panel to review all items"
            } else {
                &hint
            }
        } else if self.chat.can_clear_staged() {
            if cfg!(target_os = "macos") {
                "Cmd+Enter send   F4 clear results, keep selection"
            } else {
                "Ctrl+Enter send   F4 clear results, keep selection"
            }
        } else if self.chat.attachment.is_some() {
            if cfg!(target_os = "macos") {
                "Cmd+Enter send   Cmd+I context"
            } else {
                "Ctrl+Enter send   Ctrl+I context"
            }
        } else if self.chat.recall_depth > 0 {
            hint = question_hint(self.chat.recall_depth, self.chat.questions.len());
            &hint
        } else if self.draft.text.is_empty() && !self.chat.questions.is_empty() {
            if cfg!(target_os = "macos") {
                "Up edit    Cmd+PgUp read    Cmd+F find    Cmd+J history"
            } else {
                "Up edit    Ctrl+PgUp read    Ctrl+F find    Ctrl+J history"
            }
        } else if cfg!(target_os = "macos") {
            "Enter send   Cmd+P project   Cmd+T tests   Cmd+I context"
        } else {
            "Enter send   Ctrl+P project   Ctrl+T tests   Ctrl+I context"
        };
        ui.label_styled(status, Vec2::new(x, field.y - 14.0), ink, 15.0);
        if hidden {
            ui.pop_clip_rect();
            ui.end_overlay();
            return;
        }
        ui.rect(field, theme.text_input.background_focused);
        ui.rect_border(field, accent, 2.0, 0.0);
        ui.push_clip_rect(field);
        self.composer
            .draw(ui, &self.draft, self.chat.pending, self.tools.active);
        ui.pop_clip_rect();
        ui.label_styled(
            if self.tools.active {
                "F4 return    PgUp/Dn scroll    F9 reset"
            } else if self.chat.has_selection() {
                "F7 remove selection    F9 reset"
            } else if self.chat.reading.is_some() {
                if cfg!(target_os = "macos") {
                    "Cmd+PgUp older    Cmd+PgDn newer / all"
                } else {
                    "Ctrl+PgUp older    Ctrl+PgDn newer / all"
                }
            } else if !self.chat.undo.is_empty() {
                if cfg!(target_os = "macos") {
                    "Cmd+U undo edit    Cmd+G Git    F9 reset"
                } else {
                    "Ctrl+U undo edit    Ctrl+G Git    F9 reset"
                }
            } else if self.tools.enabled() && self.chat.claude {
                "F4 scene tools    Text only    F9 reset"
            } else if self.tools.enabled() {
                "F4 scene tools    F7 state    F10 window    F9 reset"
            } else if self.chat.claude {
                "Text only    PgUp/Dn scroll    F9 reset"
            } else {
                "F7 state    F10 window    PgUp/Dn scroll    F9 reset"
            },
            Vec2::new(x, window.y - 16.0),
            ink,
            14.0,
        );
        ui.pop_clip_rect();
        ui.end_overlay();
    }
}

#[cfg(test)]
mod tests;
