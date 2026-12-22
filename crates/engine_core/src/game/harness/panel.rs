use super::Harness;
use glam::Vec2;
use ui::{Rect, UIContext, UiLayer};

const SIZE: f32 = 16.0;
const STEP: f32 = 23.0;
pub(super) const PAD: f32 = 16.0;

#[derive(Default)]
pub(super) struct Layout {
    width: f32,
    lines: Vec<String>,
    fractional_lines: f64,
    streamed_bytes: usize,
}

impl Layout {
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
        self.poll_paste();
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
        ui.label_styled("Harness", Vec2::new(x, 34.0), ink, 22.0);
        ui.label_styled(
            if self.tools.active {
                "Scene tools    /    F4 return"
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
        let hidden = self.sessions.menu.is_some() || (self.tools.active && self.tools.reviewing());
        let field = self.composer.field(ui, &self.draft, x, available, hidden);
        if !hidden && !self.tools.active && !self.chat.pending {
            ui.rect_rounded(
                Rect::new(left + 4.0, window.y * 0.5 - 22.0, 4.0, 44.0),
                accent,
                2.0,
            );
        }
        let mut can_send = true;
        if let Some(attachment) = self.chat.attachment.as_ref().filter(|_| !self.chat.pending) {
            let screenshot = attachment.png_hex.is_some();
            let label = if screenshot {
                "Window attached    /    F10 to remove"
            } else {
                "State attached    /    F7 to remove"
            };
            ui.label_styled(label, Vec2::new(x, 80.0), ink, SIZE);
            let mut top = 110.0;
            for line in wrap(ui, &attachment.summary, available) {
                can_send &= ui.measure_text_styled(&line, SIZE).x <= available;
                ui.label_styled(&line, Vec2::new(x, top), ink, SIZE);
                top += STEP;
            }
            can_send &= top < field.y - 40.0;
            if let Some((texture, ratio)) = self.preview.texture {
                let height = (field.y - top - 42.0).min(available / ratio);
                can_send &= height >= 64.0;
                if height > 0.0 {
                    ui.image(
                        Rect::new(x, top, height * ratio, height),
                        texture.id,
                        ui::Color::WHITE,
                    );
                }
            }
        } else {
            let visible = ((field.y - 112.0) / STEP).max(0.0) as usize;
            if self.layout.width != available {
                let text = if self.tools.active && self.tools.reviewing() {
                    self.tools.text().unwrap_or_default()
                } else if let Some(menu) = &self.sessions.menu {
                    menu.clone()
                } else {
                    let mut text = self
                        .chat
                        .transcript
                        .iter()
                        .cloned()
                        .collect::<Vec<_>>()
                        .join("\n\n");
                    if let Some(bookmarks) = self.bookmarks.as_ref().filter(|_| !self.tools.active)
                    {
                        if !text.is_empty() {
                            text.push_str("\n\n");
                        }
                        text.push_str(bookmarks.summary());
                    }
                    text
                };
                self.layout.lines = wrap(ui, &text.replace('\t', "    "), available);
                self.layout.width = available;
                self.layout.streamed_bytes = 0;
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
            self.scroll = self.scroll.min(lines.len().saturating_sub(visible));
            let end = lines.len() - self.scroll;
            let start = end.saturating_sub(visible);
            if visible > 0 && lines.len() > visible && self.showing_transcript() {
                let range = format!(
                    "Lines {}-{} of {}    Wheel or PgUp/Dn",
                    start + 1,
                    end,
                    lines.len()
                );
                ui.label_styled(&range, Vec2::new(x, field.y - 35.0), ink, 14.0);
            }
            for (index, line) in lines[start..end].iter().enumerate() {
                ui.label_styled(line, Vec2::new(x, 80.0 + index as f32 * STEP), ink, SIZE);
            }
            if lines.is_empty() && self.tools.active {
                ui.label_styled(
                    "Open a saved scene in Edit mode.",
                    Vec2::new(x, 84.0),
                    ink,
                    SIZE,
                );
            } else if lines.is_empty() && !self.chat.claude {
                ui.label_styled("Ask about the project.", Vec2::new(x, 84.0), ink, SIZE);
                ui.label_styled(
                    "F7 previews state. F10 previews this window.",
                    Vec2::new(x, 110.0),
                    ink,
                    SIZE,
                );
            }
        }
        self.preview.visible = can_send && !self.chat.pending;
        let hint;
        let status = if self.chat.pending {
            if cfg!(target_os = "macos") {
                "Working...    Cmd+. cancel"
            } else {
                "Working...    Ctrl+. cancel"
            }
        } else if self.tools.active {
            self.tools.status()
        } else if self.tools.reviewing() && self.sessions.menu.is_none() {
            "F4 review edit (clear attachments first)"
        } else if self.sessions.menu.is_some() {
            self.menu_status()
        } else if self.preview.busy() {
            "Preparing preview..."
        } else if !can_send {
            "Enlarge window to review before sending"
        } else if let Some(error) = self.chat.error {
            error
        } else if let Some(notice) = self.clipboard_notice {
            notice
        } else if self.chat.recall_depth > 0 {
            hint = question_hint(self.chat.recall_depth, self.chat.questions.len());
            &hint
        } else if self.draft.text.is_empty() && !self.chat.questions.is_empty() {
            "Up to edit last question"
        } else if cfg!(target_os = "macos") {
            "Enter send    Shift+Enter newline    Cmd+V paste"
        } else {
            "Enter send    Shift+Enter newline    Ctrl+V paste"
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

#[test]
fn history_hints_show_only_available_moves_and_warn_before_returning_to_blank() {
    assert_eq!(
        question_hint(1, 1),
        "Question 1 of 1   Down blank / Enter send"
    );
    assert_eq!(
        question_hint(1, 4),
        "Question 4 of 4   Up older / Down blank / Enter send"
    );
    assert_eq!(
        question_hint(2, 4),
        "Question 3 of 4   Up older / Down newer / Enter send"
    );
    assert_eq!(
        question_hint(4, 4),
        "Question 1 of 4   Down newer / Enter send"
    );
}

#[test]
fn incremental_rows_match_full_wrapping_across_unicode_tabs_and_newlines() {
    let ui = UIContext::new();
    let mut layout = Layout {
        width: 72.0,
        ..Default::default()
    };
    let mut partial = String::new();
    for chunk in [
        "one",
        " two",
        "\n",
        "\n",
        "♬",
        "\tlonger line",
        " here",
        "\nend",
    ] {
        partial.push_str(chunk);
        layout.append_reply(&ui, &partial);
        assert_eq!(
            layout.lines,
            wrap(
                &ui,
                &format!("Assistant (in progress)\n{}", partial.replace('\t', "    ")),
                layout.width
            )
        );
        assert_eq!(layout.append_reply(&ui, &partial), 0);
    }
}
