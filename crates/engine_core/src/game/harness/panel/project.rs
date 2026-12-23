use super::super::library::Library;
use super::{Harness, Layout, SIZE, STEP};
use ui::UIContext;

#[derive(Default)]
pub(super) struct Rows {
    browser_id: Option<usize>,
    pub(super) selected: Option<usize>,
    targets: Vec<(std::ops::Range<usize>, usize)>,
    pub(super) visible: Vec<(ui::Rect, usize)>,
}

impl Rows {
    pub(super) fn visible_rows(&mut self, start: usize, end: usize, x: f32, width: f32) {
        for (range, index) in &self.targets {
            let first = range.start.max(start);
            let last = range.end.min(end);
            if first < last {
                self.visible.push((
                    ui::Rect::new(
                        x,
                        80.0 - SIZE + (first - start) as f32 * STEP,
                        width,
                        (last - first) as f32 * STEP,
                    ),
                    *index,
                ));
            }
        }
    }
}

impl Layout {
    fn row(&mut self, ui: &UIContext, text: &str, index: usize) {
        let start = self.lines.len();
        self.text(ui, text);
        self.project.targets.push((start..self.lines.len(), index));
    }

    pub(super) fn project_rows(&mut self, ui: &UIContext, library: &Library) -> bool {
        match library {
            Library::Project(browser) => {
                self.project.browser_id = Some(browser.id);
                self.text(ui, &browser.header());
                self.text(ui, &browser.prompt(true));
                for (index, label) in browser.rows() {
                    if index == browser.selected {
                        self.project.selected = Some(self.lines.len());
                    }
                    let prefix = if index == browser.selected { ">" } else { " " };
                    self.row(ui, &format!("{prefix} {label}"), index);
                }
            }
            Library::Source(viewer) => {
                self.text(ui, &viewer.title());
                self.lines.push(String::new());
                for (index, line) in viewer.body().lines().enumerate() {
                    if index < 2 {
                        self.text(ui, line);
                    } else {
                        self.row(ui, line, index - 2);
                    }
                }
            }
            _ => return false,
        }
        true
    }
}

impl Harness {
    pub(super) fn pick_project_row(&mut self) -> bool {
        let Some(pointer) = self.composer.pointer() else {
            return false;
        };
        let Some((_, index)) = self
            .layout
            .project
            .visible
            .iter()
            .find(|(area, _)| area.contains(pointer))
        else {
            return false;
        };
        match &mut self.chat.library {
            Some(Library::Project(browser))
                if self.layout.project.browser_id == Some(browser.id) =>
            {
                browser.selected = *index;
                browser.activate();
                self.scroll = 0;
            }
            Some(Library::Source(viewer)) => viewer.select_row(*index, self.modifiers.shift_key()),
            _ => return false,
        }
        self.layout = Layout::default();
        true
    }
}
