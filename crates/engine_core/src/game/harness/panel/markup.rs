use super::super::{
    library::Library,
    markdown::{self, Line, Reference},
};
use super::{wrap, Harness, Layout, SIZE, STEP};
use glam::Vec2;
use ui::UIContext;
use winit::event::ElementState;

#[derive(Default)]
pub(super) struct Markup {
    headings: std::collections::HashSet<usize>,
    quotes: std::collections::HashSet<usize>,
    links: Vec<(std::ops::Range<usize>, Reference)>,
    pub(super) visible: Vec<(Vec2, f32, Reference)>,
}

impl Layout {
    pub(super) fn prose(&mut self, ui: &UIContext, text: &str) {
        for line in text.lines() {
            let start = self.lines.len();
            match markdown::style(line) {
                Line::Heading(title) => {
                    self.text(ui, title);
                    self.markup.headings.extend(start..self.lines.len());
                }
                Line::Quote(body) => {
                    self.text(ui, &format!("   {body}"));
                    self.markup.quotes.extend(start..self.lines.len());
                }
                Line::Bullet(item) => self.text(ui, &format!("•  {item}")),
                Line::Plain("") => self.lines.push(String::new()),
                Line::Plain(body) => self.text(ui, body),
            }
        }
    }

    pub(super) fn references(&mut self, ui: &UIContext, answer: &str) {
        for target in markdown::references(answer) {
            let start = self.lines.len();
            let modifier = if cfg!(target_os = "macos") {
                "Cmd"
            } else {
                "Ctrl"
            };
            self.lines.extend(wrap(
                ui,
                &format!("Open  {target}    [{modifier}+L]"),
                self.width,
            ));
            self.markup.links.push((start..self.lines.len(), target));
        }
    }

    pub(super) fn decorate(
        &mut self,
        ui: &mut UIContext,
        index: usize,
        position: Vec2,
        enabled: bool,
    ) {
        let theme = ui.theme().clone();
        let accent = theme.text_input.focus_ring;
        let top = position.y - SIZE;
        if self.markup.headings.contains(&index) {
            ui.rect(
                ui::Rect::new(position.x, top, self.width, STEP),
                theme.text_input.background_focused,
            );
            ui.rect(ui::Rect::new(position.x, top, self.width, 2.0), accent);
        }
        if self.markup.quotes.contains(&index) {
            ui.rect(ui::Rect::new(position.x, top, 3.0, STEP), accent);
        }
        if enabled {
            if let Some((_, target)) = self
                .markup
                .links
                .iter()
                .find(|(range, _)| range.contains(&index))
            {
                let width = ui
                    .measure_text_styled(&self.lines[index], SIZE)
                    .x
                    .min(self.width);
                self.markup
                    .visible
                    .push((Vec2::new(position.x, top), width, target.clone()));
                ui.rect(
                    ui::Rect::new(position.x, position.y + 3.0, width, 1.0),
                    accent,
                );
            }
        }
    }
}

impl Harness {
    pub(in crate::game::harness) fn mouse_button(&mut self, state: ElementState) -> bool {
        if state == ElementState::Released {
            self.composer.cancel();
            return false;
        }
        if self.directory_click() {
            return true;
        }
        if self.pick_project_row() {
            return true;
        }
        self.clipboard.cancel();
        self.clipboard_notice = None;
        if self.chat.library.is_none()
            && self.sessions.menu.is_none()
            && !self.tools.active
            && !self.chat.pending
        {
            if !self.preview.busy() && self.chat.attachment.is_none() {
                if let Some(pointer) = self.composer.pointer() {
                    let hit = self
                        .layout
                        .markup
                        .visible
                        .iter()
                        .find(|(origin, width, _)| {
                            let local = pointer - *origin;
                            local.x >= 0.0 && local.x < *width && (0.0..STEP).contains(&local.y)
                        });
                    if let Some((_, _, target)) = hit {
                        self.composer.cancel();
                        self.chat
                            .sources(self.chat.project.clone(), Some(target), self.scroll);
                        if matches!(self.chat.library, Some(Library::Source(_))) {
                            self.layout = Layout::default();
                            self.scroll = 0;
                        }
                        return true;
                    }
                }
            }
            if self
                .composer
                .press(&mut self.draft, self.modifiers.shift_key())
            {
                self.chat.recall_depth = 0;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scroll_before_redraw_invalidates_old_source_hits() {
        let mut panel = Harness::default();
        let ui = UIContext::new();
        panel.layout.width = 400.0;
        panel.chat.record("q".into(), "a.rs:1 b.rs:2");
        panel.layout.build(&ui, &panel.chat);
        let position = Vec2::new(50.0, 100.0);
        let first = panel.layout.markup.links[0].0.start;
        let mut ui = ui;
        panel.layout.decorate(&mut ui, first, position, true);
        assert_eq!(panel.layout.markup.visible.len(), 1);
        panel.scroll_by(1);
        assert!(panel.layout.markup.visible.is_empty());
        panel.mouse_button(ElementState::Pressed);
        assert!(panel.chat.library.is_none());
    }
}
