//! Group headers, tab overflow, narrow tabs and group resize handles.

use glam::Vec2;
use ui::{Rect, UIContext, WidgetState};
use crate::{icons::draw_chevron, theme::EditorTheme, menu::{Menu, MenuBar, MenuItem}};
use super::{DockArea, DockPosition, PanelId, TabGroup, DRAG_DWELL_FRAMES, HEADER_HEIGHT};

const CHEVRON_SIZE: f32 = 16.0;
/// The narrowest a tab shrinks to under pressure; past it the strip overflows into `»`.
pub(super) const MIN_TAB_WIDTH: f32 = 48.0;
/// The widest a tab grows: sized by its title, never to fill the strip, or the content
/// under a two-tab strip reads as belonging to whichever tab it happens to sit below.
pub(super) const MAX_TAB_WIDTH: f32 = 4.0 * MIN_TAB_WIDTH;
const TAB_LABEL_INSET: f32 = crate::layout::PADDING;
const ACTIVE_TAB_RULE_HEIGHT: f32 = 2.0;
const HEADER_SEPARATOR_HEIGHT: f32 = 1.0;

fn draw_header_title(ui: &mut UIContext, theme: &EditorTheme, title: &str, bounds: Rect, inset: f32, color: ui::Color) {
    let text_bounds = Rect { height: bounds.height - HEADER_SEPARATOR_HEIGHT, ..bounds };
    let available_width = (bounds.width - 2.0 * inset).max(0.0);
    let label = crate::ellipsize(title, available_width, |text| ui.measure_text_styled(text, theme.fonts.body).x);
    ui.push_clip_rect(text_bounds);
    ui.label_in_bounds_styled(&label, text_bounds, ui::TextAlign::Left, color, theme.fonts.body, inset);
    ui.pop_clip_rect();
}

/// Shrink every tab in proportion to its slack above the minimum until the row fits;
/// a row whose tabs are all at the minimum is left for the overflow button.
fn fit_tab_widths(mut widths: Vec<f32>, available: f32) -> Vec<f32> {
    let excess = widths.iter().sum::<f32>() - available;
    let slack: f32 = widths.iter().map(|width| width - MIN_TAB_WIDTH).sum();
    if excess > 0.0 && slack > 0.0 {
        let share = excess / slack;
        for width in &mut widths {
            *width = if share >= 1.0 { MIN_TAB_WIDTH } else { *width - (*width - MIN_TAB_WIDTH) * share };
        }
    }
    widths
}

/// Compute a panel's new size from a resize drag, clamped to
/// `[min_size, half the dock bounds]` so a panel can never swallow the
/// scene view.
pub(crate) fn resized_size(
    position: DockPosition,
    mouse: Vec2,
    panel_bounds: Rect,
    min_size: f32,
    dock_bounds: Rect,
) -> f32 {
    let raw = match position {
        DockPosition::Left => mouse.x - panel_bounds.x,
        DockPosition::Right => panel_bounds.x + panel_bounds.width - mouse.x,
        DockPosition::Top => mouse.y - panel_bounds.y,
        DockPosition::Bottom => panel_bounds.y + panel_bounds.height - mouse.y,
        _ => return min_size,
    };
    let max = match position {
        DockPosition::Left | DockPosition::Right => dock_bounds.width * 0.5,
        _ => dock_bounds.height * 0.5,
    };
    raw.clamp(min_size, max.max(min_size))
}

/// The one collapse button, reserved independently of the group's tabs.
pub(super) fn chevron_bounds(group: &TabGroup) -> Rect {
    let padding = (HEADER_HEIGHT - CHEVRON_SIZE) / 2.0;
    let vertical = group.bounds.width <= HEADER_HEIGHT && DockArea::is_side(group.position);
    let x = if vertical { group.bounds.x + padding } else { group.bounds.right() - CHEVRON_SIZE - padding };
    Rect::new(x, group.bounds.y + padding, CHEVRON_SIZE, CHEVRON_SIZE)
}

impl DockArea {
    /// Draw each visible group's header and return only active, expanded content rectangles.
    pub fn render(&mut self, ui: &mut UIContext, theme: &EditorTheme) -> Vec<(PanelId, Rect)> {
        self.follow_tab_press(ui);
        self.render_tab_overflow(ui, theme);
        // A tab clicked this frame is revealed once every group's chrome has drawn, so no
        // group draws from a layout the click already changed.
        let mut clicked_tab = None;
        for index in 0..self.groups.len() {
            if !self.group_visible(index) { continue; }
            let group = self.groups[index].clone();
            let overlay = self.narrow_overlay == Some(index);
            let narrow_tab = self.narrow && Self::is_side(group.position) && !overlay;
            if narrow_tab {
                self.render_narrow_tab(ui, theme, index);
                continue;
            }
            if overlay { ui.begin_overlay_in(ui::UiLayer::Floating, group.bounds); }
            ui.panel_styled(group.bounds, theme.surface_1, theme.border_subtle, 1.0);
            let vertical_strip = group.collapsed && Self::is_side(group.position) && !overlay;
            if !vertical_strip { clicked_tab = self.render_tabs(ui, theme, index).or(clicked_tab); }
            if vertical_strip && self.focused_tab.is_some_and(|id| group.panels.contains(&id)) {
                ui.rect_border(group.bounds, theme.focus_ring, 2.0, 2.0);
            }
            let chevron = chevron_bounds(&group);
            let result = ui.interact(format!("group_collapse_{}", group.panels[0].0).as_str(), chevron, true);
            if result.state == WidgetState::Hovered { ui.rect_rounded(chevron, theme.menu_open_highlight, 3.0); }
            let collapsed = !overlay && (group.collapsed || self.budget_collapsed.contains(&index));
            draw_chevron(ui, chevron, collapsed, theme.text_secondary);
            ui.tooltip(chevron, if collapsed { "Expand" } else { "Collapse" });
            // The collapsed strip has no tabs to right-press, so the strip itself opens the
            // active tab's menu; registered after the chevron, which keeps first claim.
            if vertical_strip { self.request_tab_menu_on_right_press(ui, index, group.bounds); }
            if overlay { ui.end_overlay(); }
            if result.clicked { self.toggle_panel_collapsed(group.active); }
        }
        if let Some(scene) = self.get_panel(PanelId::SCENE_VIEW) {
            let header = Rect::new(scene.bounds.x, scene.bounds.y, scene.bounds.width, HEADER_HEIGHT);
            ui.rect(header, theme.chrome);
            draw_header_title(ui, theme, &scene.title, header, crate::layout::PADDING, theme.text_primary);
        }
        if let Some(id) = clicked_tab { ui.clear_text_focus(); self.reveal(id); }
        self.finish_tab_press_frame(ui, theme);
        self.panels.iter().filter(|panel| panel.content.width > 0.0 && panel.content.height > 0.0)
            .map(|panel| (panel.id, panel.content)).collect()
    }

    /// Compatibility hook: callers own each content clip scope.
    pub fn end_panel_content(&self, _ui: &mut UIContext, _panel_count: usize) {}

    /// Tab rectangles and the optional overflow button, all in UI points.
    pub fn tab_bounds(&self, id: PanelId) -> Option<Rect> {
        let index = self.group_of(id)?;
        if !self.has_tab_strip(index) { return Some(self.groups[index].bounds); }
        let (tabs, overflow) = self.tab_layout(index);
        tabs.into_iter().find_map(|(tab, bounds)| (tab == id).then_some(bounds)).or(overflow)
    }

    /// The tab under `point`: a strip's tab, or a narrow or collapsed side group's one
    /// vertical tab, which stands for its active panel. An open overlay floats above the
    /// strips it covers, so under it only the overlay's own tabs count.
    pub fn tab_at(&self, point: Vec2) -> Option<PanelId> {
        let covered_by_overlay = self.narrow_overlay.filter(|index| self.groups[*index].bounds.contains(point));
        (0..self.groups.len()).filter(|index| self.group_visible(*index)).find_map(|index| {
            if covered_by_overlay.is_some_and(|overlay| overlay != index) { return None; }
            if !self.has_tab_strip(index) {
                let group = &self.groups[index];
                return group.bounds.contains(point).then_some(group.active);
            }
            self.tab_layout(index).0.into_iter().find_map(|(id, bounds)| bounds.contains(point).then_some(id))
        })
    }

    /// The tab a dragged payload has rested on for [`DRAG_DWELL_FRAMES`], answered on that
    /// frame alone; called once a frame while a drag is live, with `end_drag` when it is not.
    pub fn tab_rested_on(&mut self, point: Vec2) -> Option<PanelId> {
        let hovered = self.tab_at(point);
        self.drag_dwell = match (hovered, self.drag_dwell) {
            (Some(id), Some((last, frames))) if last == id => Some((id, frames + 1)),
            (Some(id), _) => Some((id, 1)),
            (None, _) => None,
        };
        self.drag_dwell.filter(|(_, frames)| *frames == DRAG_DWELL_FRAMES).map(|(id, _)| id)
    }

    /// Forget the rest a drag had built up, so the next drag starts from nothing.
    pub fn end_drag(&mut self) { self.drag_dwell = None; }

    /// A tab's width before any pressure: its measured title between the label insets, in
    /// whole points so that taking the insets off again never leaves less than the title,
    /// never narrower than the minimum nor wider than four of them. A title the strips
    /// have not measured yet (a layout call before the first draw) counts as two minimums.
    fn natural_tab_width(&self, id: PanelId) -> f32 {
        let measured = self.title_widths.iter().find(|(tab, _)| *tab == id)
            .map_or(2.0 * MIN_TAB_WIDTH, |(_, width)| width.ceil() + 2.0 * TAB_LABEL_INSET);
        measured.clamp(MIN_TAB_WIDTH, MAX_TAB_WIDTH)
    }

    pub(super) fn tab_layout(&self, index: usize) -> (Vec<(PanelId, Rect)>, Option<Rect>) {
        let group = &self.groups[index];
        let visible = self.visible_tabs(index);
        if visible.is_empty() { return (Vec::new(), None); }
        let width = (group.bounds.width - HEADER_HEIGHT).max(0.0);
        let overflow = visible.len() as f32 * MIN_TAB_WIDTH > width;
        let count = if overflow { ((width - HEADER_HEIGHT).max(0.0) / MIN_TAB_WIDTH).floor() as usize }
            else { visible.len() }.min(visible.len());
        let cursor = self.focused_tab.filter(|id| visible.contains(id)).unwrap_or(group.active);
        let cursor_index = visible.iter().position(|id| *id == cursor).unwrap_or(0);
        let start = if cursor_index >= count { cursor_index + 1 - count } else { 0 };
        let shown: Vec<PanelId> = visible.into_iter().skip(start).take(count).collect();
        let room = width - if overflow { HEADER_HEIGHT } else { 0.0 };
        let widths = fit_tab_widths(shown.iter().map(|id| self.natural_tab_width(*id)).collect(), room);
        let mut x = group.bounds.x;
        let tabs = shown.into_iter().zip(widths).map(|(id, tab_width)| {
            let bounds = Rect::new(x, group.bounds.y, tab_width, HEADER_HEIGHT);
            x += tab_width;
            (id, bounds)
        }).collect();
        let button = overflow.then(|| Rect::new(group.bounds.x + width - HEADER_HEIGHT, group.bounds.y, HEADER_HEIGHT, HEADER_HEIGHT));
        (tabs, button)
    }

    fn measure_titles(&mut self, ui: &UIContext, theme: &EditorTheme, index: usize) {
        for id in self.visible_tabs(index) {
            let Some(measured) = self.get_panel(id).map(|panel| ui.measure_text_styled(&panel.title, theme.fonts.body).x) else { continue; };
            match self.title_widths.iter_mut().find(|(tab, _)| *tab == id) {
                Some(entry) => entry.1 = measured,
                None => self.title_widths.push((id, measured)),
            }
        }
    }

    /// A right press on `bounds` asks the host for the active tab's action menu.
    fn request_tab_menu_on_right_press(&mut self, ui: &mut UIContext, index: usize, bounds: Rect) {
        let id = self.groups[index].active;
        let result = ui.interact(format!("group_tab_menu_{}", self.groups[index].panels[0].0).as_str(), bounds, true);
        if ui.mouse_right_just_pressed() && matches!(result.state, WidgetState::Hovered | WidgetState::Active) {
            self.focused_tab = Some(id);
            self.context_request = Some((id, Vec2::new(bounds.x, bounds.y + HEADER_HEIGHT)));
        }
    }

    /// Draw a group's strip and answer the tab clicked this frame, which the caller reveals
    /// once every group has drawn.
    fn render_tabs(&mut self, ui: &mut UIContext, theme: &EditorTheme, index: usize) -> Option<PanelId> {
        self.measure_titles(ui, theme, index);
        let (tabs, overflow) = self.tab_layout(index);
        let strip = Rect { height: HEADER_HEIGHT, ..self.groups[index].bounds };
        ui.rect(strip, theme.chrome);
        let mut clicked = None;
        for (id, bounds) in tabs {
            let Some(panel) = self.get_panel(id) else { continue; };
            let active = self.groups[index].active == id;
            let result = ui.interact(format!("dock_tab_{}", id.0).as_str(), bounds, true);
            let background = if result.state == WidgetState::Hovered { theme.menu_open_highlight }
                else if active { theme.surface_1 } else { theme.chrome };
            ui.rect(bounds, background);
            // The active tab wears the body's tone and joins the content under a rule along
            // its top; the others stay in the strip's tone over the bottom separator.
            if active {
                ui.rect(Rect::new(bounds.x, bounds.y, bounds.width, ACTIVE_TAB_RULE_HEIGHT), theme.text_muted);
            } else {
                ui.rect(
                    Rect::new(bounds.x, bounds.bottom() - HEADER_SEPARATOR_HEIGHT, bounds.width, HEADER_SEPARATOR_HEIGHT),
                    theme.border_subtle,
                );
            }
            let title_color = if active { theme.text_primary } else { theme.text_secondary };
            draw_header_title(ui, theme, &panel.title, bounds, TAB_LABEL_INSET, title_color);
            ui.tooltip(bounds, if panel.hint.is_empty() { &panel.title } else { panel.hint });
            if self.focused_tab == Some(id) {
                ui.rect_border(bounds, theme.focus_ring, 2.0, 2.0);
                ui.set_focused_control(
                    ui::FocusedControl::new("Dock", &panel.title, ui::AccessibleRole::Tab).with_selected(active),
                );
            }
            if ui.mouse_right_just_pressed() && matches!(result.state, WidgetState::Hovered | WidgetState::Active) {
                self.focused_tab = Some(id);
                self.context_request = Some((id, Vec2::new(bounds.x, bounds.bottom())));
            }
            self.note_tab_press(ui, id, result);
            // A click reveals, not merely selects: on a collapsed or budget-collapsed group a
            // bare activation moved the highlight behind a strip and opened nothing. A press
            // that became a drag is latched, and its release is never a click.
            if result.clicked && !self.tab_press_latched(id) { clicked = Some(id); }
        }
        if let Some(button) = overflow {
            if ui.button_styled(format!("dock_overflow_{index}").as_str(), "»", button, true) {
                self.overflow_group = (self.overflow_group != Some(index)).then_some(index);
            }
            ui.tooltip(button, "More tabs");
        }
        clicked
    }

    fn render_tab_overflow(&mut self, ui: &mut UIContext, theme: &EditorTheme) {
        let Some(index) = self.overflow_group.filter(|index| *index < self.groups.len()) else { return; };
        let (tabs, button) = self.tab_layout(index);
        let Some(button) = button else { self.overflow_group = None; return; };
        let hidden: Vec<PanelId> = self.visible_tabs(index).into_iter().filter(|id| !tabs.iter().any(|(tab, _)| tab == id)).collect();
        let menu = Menu::new("dock_overflow").with_items(hidden.iter().filter_map(|id| self.get_panel(*id))
            .map(|panel| MenuItem::action(&panel.title)).collect());
        let bounds = crate::overflow_menu::overflow_menu_bounds(button,
            menu.items.len() as f32 * crate::layout::ROW_HEIGHT + 8.0, ui.window_size(), 24.0);
        if (ui.mouse_just_pressed() || ui.mouse_right_just_pressed()) && !bounds.contains(ui.mouse_pos()) && !button.contains(ui.mouse_pos()) {
            self.overflow_group = None;
            return;
        }
        ui.begin_overlay_in(ui::UiLayer::Modal, bounds);
        let picked = MenuBar::render_dropdown_static(ui, &menu, bounds, theme);
        ui.end_overlay();
        if let Some(label) = picked {
            if let Some(id) = hidden.into_iter().find(|id| self.get_panel(*id).is_some_and(|panel| panel.title == label)) {
                self.reveal(id);
            }
            self.overflow_group = None;
        }
    }

    fn render_narrow_tab(&mut self, ui: &mut UIContext, theme: &EditorTheme, index: usize) {
        let group = &self.groups[index];
        let bounds = group.bounds;
        let id = group.active;
        ui.begin_overlay_in(ui::UiLayer::PanelChrome, bounds);
        ui.panel_styled(bounds, theme.chrome, theme.border_subtle, 1.0);
        let result = ui.interact(format!("group_narrow_{}", group.panels[0].0).as_str(), bounds, true);
        if let Some(panel) = self.get_panel(id) {
            if let Some(initial) = panel.title.chars().next() {
                ui.label_centered_styled(&initial.to_string(), Vec2::new(bounds.center().x, bounds.y + HEADER_HEIGHT), theme.text_secondary, theme.fonts.body);
            }
            ui.tooltip(bounds, &panel.title);
        }
        let padding = (bounds.width - CHEVRON_SIZE) / 2.0;
        let chevron = Rect::new(bounds.x + padding, bounds.bottom() - padding - CHEVRON_SIZE, CHEVRON_SIZE, CHEVRON_SIZE);
        draw_chevron(ui, chevron, true, theme.text_secondary);
        if let Some(tab) = self.focused_tab.filter(|tab| group.panels.contains(tab)) {
            ui.rect_border(bounds, theme.focus_ring, 2.0, 2.0);
            if let Some(panel) = self.get_panel(tab) {
                ui.set_focused_control(
                    ui::FocusedControl::new("Dock", &panel.title, ui::AccessibleRole::Tab).with_selected(tab == id),
                );
            }
        }
        if ui.mouse_right_just_pressed() && matches!(result.state, WidgetState::Hovered | WidgetState::Active) {
            self.focused_tab = Some(id);
            self.context_request = Some((id, Vec2::new(bounds.x, bounds.y + HEADER_HEIGHT)));
        }
        ui.end_overlay();
        if result.clicked { self.open_narrow_overlay(id); }
    }

    /// Resize a group's edge, clamped to its largest member's minimum.
    pub fn handle_resize(&mut self, ui: &mut UIContext, theme: &EditorTheme) {
        for index in 0..self.groups.len() {
            if !self.group_visible(index) || self.groups[index].collapsed || self.overlay_eligible(index) { continue; }
            let group = &self.groups[index];
            let bounds = self.resize_handle_bounds(group);
            let result = ui.interact(format!("resize_group_{}", group.panels[0].0).as_str(), bounds, true);
            if result.state == WidgetState::Hovered || result.dragging {
                ui.rect(bounds, theme.control_border);
                ui.request_cursor(if Self::is_side(group.position) { ui::CursorIcon::ColResize } else { ui::CursorIcon::RowResize });
            }
            if result.dragging {
                self.groups[index].size = resized_size(group.position, ui.mouse_pos(), group.bounds, group.min_size, self.bounds);
                self.layout();
            }
        }
    }

    pub(super) fn resize_handle_bounds(&self, group: &TabGroup) -> Rect {
        let bounds = group.bounds;
        let handle = self.resize_handle_size;
        match group.position {
            DockPosition::Left => Rect::new(bounds.right() - handle, bounds.y, handle * 2.0, bounds.height),
            DockPosition::Right => Rect::new(bounds.x - handle, bounds.y, handle * 2.0, bounds.height),
            DockPosition::Top => Rect::new(bounds.x, bounds.bottom() - handle, bounds.width, handle * 2.0),
            DockPosition::Bottom => Rect::new(bounds.x, bounds.y - handle, bounds.width, handle * 2.0),
            DockPosition::Center => Rect::default(),
        }
    }
}
