use super::super::{
    attachment::Kind,
    clipboard,
    directory::{Directory, Tool},
    snapshot::Scope,
};
use super::{wrap, Harness, Layout, SIZE};
use glam::Vec2;
use ui::{Rect, UIContext};
use winit::keyboard::{KeyCode, PhysicalKey};

#[derive(Default)]
pub(in crate::game::harness) struct Navigator {
    pub menu: Option<Directory>,
    pub ready: bool,
    pub barrier: bool,
    button: Option<Rect>,
    hits: Vec<(Rect, usize)>,
}
impl Navigator {
    pub fn invalidate(&mut self) {
        self.ready = false;
        self.hits.clear();
        self.button = None;
    }
}
impl Harness {
    pub(super) fn panel_heading(&self, available: f32) -> &'static str {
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
        }
    }

    pub(super) fn available_tools(&self) -> bool {
        self.open
            && !self.chat.pending
            && self.chat.library.is_none()
            && self.sessions.menu.is_none()
            && !self.tools.active
            && !self.preview.busy()
            && self.chat.next_recovery.is_none()
    }
    fn open_directory(&mut self) {
        if !self.available_tools() {
            return;
        }
        self.clipboard.cancel();
        self.composer.cancel();
        self.preview.visible = false;
        self.layout.invalidate_hits();
        self.navigator.invalidate();
        self.navigator.menu = Some(Directory::new(&self.chat, self.chat.project.clone(), true));
    }
    fn directory_reason(&self, tool: Tool) -> Option<&'static str> {
        if self.chat.claude && matches!(tool, Tool::State | Tool::Window) {
            return Some("Engine previews require Codex.");
        }
        if tool == Tool::Sessions {
            if !self.modifiers.is_empty() {
                return Some("Release modifier keys to open Sessions.");
            }
            if !self.chat.can_switch(&self.sessions.other) {
                return Some("Finish both conversations and remove attachments first.");
            }
        }
        if tool == Tool::Scene && !self.tools.enabled() {
            return Some("Scene adapter unavailable.");
        }
        if tool == Tool::History && self.chat.project.is_none() {
            return Some("No project bound.");
        }
        tool.blocked(&self.chat)
    }
    fn activate_tool(&mut self) {
        let Some(menu) = &self.navigator.menu else {
            return;
        };
        let tool = menu.selected();
        if !self.navigator.ready || self.directory_reason(tool).is_some() {
            return;
        }
        let current = menu.current(&self.chat, &self.chat.project);
        self.navigator = Navigator {
            barrier: true,
            ..Default::default()
        };
        if !current || !self.available_tools() {
            return;
        }
        let root = if tool == Tool::Files {
            self.chat.project.clone()
        } else {
            self.sessions.test_path()
        };
        match tool {
            Tool::Context => {
                self.chat.manifest(self.draft.text.len());
                self.scroll = 0;
            }
            Tool::State => self.toggle(Kind::State),
            Tool::Window => self.toggle(Kind::Screenshot),
            Tool::Sessions => {
                self.session_key(PhysicalKey::Code(KeyCode::F5), false);
            }
            Tool::Scene => self.switch_tools(),
            _ => {
                let scope = Scope {
                    app: "engine",
                    project: self.chat.project.clone(),
                };
                tool.open_library(
                    &mut self.chat,
                    &mut self.sessions.other,
                    root,
                    scope,
                    self.draft.text.len(),
                    self.scroll,
                );
                self.scroll = 0;
            }
        }
        self.layout = Layout::default();
    }
    pub(in crate::game::harness) fn directory_key(
        &mut self,
        key: PhysicalKey,
        repeat: bool,
    ) -> bool {
        use KeyCode::*;
        if self.navigator.barrier {
            return true;
        }
        let shortcut = key == PhysicalKey::Code(KeyK) && self.modifiers == clipboard::COMMAND;
        let Some(menu) = &mut self.navigator.menu else {
            if shortcut && self.available_tools() {
                if !repeat {
                    self.open_directory();
                }
                return true;
            }
            return false;
        };
        if !repeat && (shortcut || matches!(key, PhysicalKey::Code(Escape | F8))) {
            self.navigator = Navigator {
                barrier: true,
                ..Default::default()
            };
            if key == PhysicalKey::Code(F8) {
                self.navigator.barrier = false;
                self.press_chat_key(key, None, false);
            }
        } else if self.modifiers.is_empty() {
            let delta = match key {
                PhysicalKey::Code(ArrowUp) => -1,
                PhysicalKey::Code(ArrowDown) => 1,
                PhysicalKey::Code(Home) => isize::MIN,
                PhysicalKey::Code(End) => isize::MAX,
                PhysicalKey::Code(Enter | NumpadEnter) if !repeat => {
                    self.activate_tool();
                    return true;
                }
                _ => return true,
            };
            menu.step(delta);
            self.navigator.invalidate();
        }
        true
    }
    pub(in crate::game::harness) fn directory_click(&mut self) -> bool {
        if self.navigator.barrier {
            return true;
        }
        let Some(pointer) = self.composer.pointer() else {
            return self.navigator.menu.is_some();
        };
        let hit = |rect: Rect| rect.contains(pointer);
        if self.navigator.button.is_some_and(hit) {
            if self.navigator.menu.is_some() {
                self.activate_tool();
            } else {
                self.open_directory();
            }
            return true;
        }
        if let Some(menu) = &mut self.navigator.menu {
            if let Some((_, index)) = self.navigator.hits.iter().find(|(rect, _)| hit(*rect)) {
                menu.index = *index;
                self.navigator.invalidate();
            }
            return true;
        }
        false
    }
    pub(super) fn draw_directory(
        &mut self,
        ui: &mut UIContext,
        x: f32,
        width: f32,
        height: f32,
    ) -> bool {
        self.navigator.invalidate();
        let theme = ui.theme().clone();
        let ink = theme.text.color;
        let accent = theme.text_input.focus_ring;
        let muted = theme.text.muted_color;
        let hint_size = theme.text.small_font_size;
        let Some(menu) = &self.navigator.menu else {
            if self.available_tools() && width >= 286. {
                let rect = Rect::new(x + width - 136., 14., 136., 26.);
                ui.rect_rounded(rect, theme.button.background, theme.button.corner_radius);
                ui.rect_border(rect, theme.button.border, 1., theme.button.corner_radius);
                let label = if cfg!(target_os = "macos") {
                    "Open tools   Cmd+K"
                } else {
                    "Open tools   Ctrl+K"
                };
                ui.label_in_bounds_styled(label, rect, ui::TextAlign::Center, theme.button.text_color, hint_size, 0.);
                self.navigator.button = Some(rect);
            }
            return false;
        };
        ui.label_styled("Development tools", Vec2::new(x, 32.), ink, theme.text.heading_font_size);
        ui.label_styled("Esc back", Vec2::new(x + width - 68., 31.), muted, hint_size);
        if width < 280. || height < 290. {
            ui.label_styled(
                "Enlarge window or Esc to return",
                Vec2::new(x, 69.),
                muted,
                hint_size,
            );
            return true;
        }
        ui.label_styled(&menu.heading(&self.chat), Vec2::new(x, 60.), muted, hint_size);
        let root = menu.source();
        let mut tail = &root[root
            .char_indices()
            .rev()
            .nth(120)
            .map_or(0, |(index, _)| index)..];
        while ui.measure_text_styled(tail, hint_size).x > width - 80. && !tail.is_empty() {
            let mut characters = tail.chars();
            characters.next();
            tail = characters.as_str();
        }
        let prefix = if tail == root { "" } else { "…" };
        ui.label_styled(
            &format!("Source  {prefix}{tail}"),
            Vec2::new(x, 82.),
            muted,
            hint_size,
        );
        let mut top = 96.;
        for index in menu.rows(((height - 238.) / 31.) as usize) {
            let selected = index == menu.index;
            let rect = Rect::new(x, top, width, 30.);
            if selected {
                ui.rect_rounded(rect, theme.text_input.background_focused, 4.);
                ui.rect_border(rect, accent, 1., 4.);
            }
            let marker = if selected { ">" } else { " " };
            let label = menu.entries[index].label(true);
            let (name, shortcut) = label.rsplit_once("    ").unwrap_or((&label, ""));
            ui.label_styled(
                &format!("{marker}   {name}"),
                Vec2::new(x + 5., top + 21.),
                ink,
                SIZE,
            );
            ui.label_styled(shortcut, Vec2::new(x + width - 78., top + 21.), muted, hint_size);
            self.navigator.hits.push((rect, index));
            top += 31.;
        }
        let tool = menu.selected();
        let reason = self.directory_reason(tool);
        let description = reason.unwrap_or_else(|| tool.help());
        let lines = wrap(ui, description, width);
        let complete = lines.len() <= 4;
        for line in lines.iter().take(4) {
            ui.label_styled(line, Vec2::new(x, top + 20.), ink, SIZE);
            top += 20.;
        }
        ui.label_styled(
            &format!("{} / {}    Up, Down", menu.index + 1, menu.entries.len()),
            Vec2::new(x, height - 23.),
            muted,
            hint_size,
        );
        if complete && reason.is_none() {
            let rect = Rect::new(x + width - 128., height - 47., 128., 34.);
            ui.rect_border(rect, accent, 1., 4.);
            ui.label_styled(
                "Open   Enter",
                Vec2::new(x + width - 109., height - 24.),
                ink,
                SIZE,
            );
            self.navigator.button = Some(rect);
        }
        self.navigator.ready = complete && self.captured.is_empty();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn context_keeps_the_reader_and_unavailable_sessions_keep_the_menu() {
        let mut panel = Harness::default();
        panel.bind_project("assets");
        panel.open = true;
        panel.chat.reading = Some(0);
        panel.chat.code = Some(1);
        panel.open_directory();
        let menu = panel.navigator.menu.as_mut().unwrap();
        menu.index = menu
            .entries
            .iter()
            .position(|tool| *tool == Tool::Sessions)
            .unwrap();
        panel.navigator.ready = true;
        panel.modifiers = clipboard::COMMAND;
        panel.activate_tool();
        assert!(panel.navigator.menu.is_some());
        panel.modifiers = Default::default();
        panel.sessions.other.pending = true;
        panel.activate_tool();
        assert!(panel.navigator.menu.is_some());
        panel.sessions.other.pending = false;
        let menu = panel.navigator.menu.as_mut().unwrap();
        menu.index = menu
            .entries
            .iter()
            .position(|tool| *tool == Tool::Context)
            .unwrap();
        panel.activate_tool();
        assert!(panel.chat.library.is_some());
        assert_eq!((panel.chat.reading, panel.chat.code), (Some(0), Some(1)));
    }
    /// `ready` lets Enter open the tool once its description was shown whole, so a line
    /// wrapped at one size and drawn at another would claim more than the reader saw.
    #[test]
    fn a_tools_description_fits_the_panel_under_the_default_theme() {
        let mut panel = Harness::default();
        panel.bind_project("assets");
        panel.open = true;
        panel.open_directory();
        let mut ui = UIContext::new();
        ui.load_font(include_bytes!("../../../../../editor/assets/fonts/DejaVuSans.ttf")).expect("the shipped face");
        let width = 508.;
        let count = panel.navigator.menu.as_ref().expect("the directory is open").entries.len();
        for index in 0..count {
            panel.navigator.menu.as_mut().expect("the directory is open").index = index;
            ui.begin_frame(&input::InputHandler::new(), Vec2::new(1280., 800.));
            assert!(panel.draw_directory(&mut ui, 0., width, 800.));
            ui.end_frame();
            for command in ui.draw_list().commands() {
                if let ui::DrawCommand::Text { data, .. } = command {
                    let right = data.position.x + ui.measure_text_styled(&data.text, data.font_size).x;
                    assert!(right <= width + 1., "{:?} ends at {right}", data.text);
                }
            }
        }
    }
}
