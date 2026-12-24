//! Dropdown geometry and rendering for menu bars and context menus.

use glam::Vec2;
use ui::{Rect, UIContext, WidgetState};
use crate::{icons::draw_chevron, theme::EditorTheme, layout::{PADDING, ROW_HEIGHT}};
use super::{Menu, MenuBar, MenuItem, DROPDOWN_WIDTH};

/// Space between the dropdown's edge and its rows.
const PANEL_INSET: f32 = 4.0;
/// The column at a row's left that holds the check mark, kept by unchecked rows too so
/// every label starts at one x.
pub(crate) const MARK_COLUMN: f32 = 24.0;
/// The least space between a label and the shortcut or chevron at the row's right.
const SHORTCUT_GAP: f32 = 24.0;
const CHEVRON_BOX: f32 = 8.0;

impl MenuBar {
    pub(super) fn render_open_dropdown(&mut self, ui: &mut UIContext, theme: &EditorTheme) -> Option<String> {
        let open_index = self.open_menu?;
        self.menus[open_index].dropdown_width = Self::measured_width(ui, &self.menus[open_index], theme);
        let mut levels = self.dropdown_levels(ui, theme);
        let mouse = ui.mouse_pos();
        let pressed = ui.mouse_just_pressed() || ui.mouse_right_just_pressed();
        if pressed && Self::should_close_on_press(mouse, levels[0].1, self.menus[open_index].bounds)
            && !levels.iter().skip(1).any(|(_, bounds)| bounds.contains(mouse))
        {
            self.close();
            if self.popup_panel.is_some() {
                let window = ui.window_size();
                ui.begin_overlay_in(ui::UiLayer::Modal, Rect::new(0.0, 0.0, window.x, window.y));
                ui.end_overlay();
            }
            return None;
        }

        // The topmost containing menu owns the hover. In a narrow window a child overlaps
        // its parent: walking the parent's covered rows would close that child immediately.
        // A press frame never opens a child here: a child laid over its parent would take
        // this same press on its first row, so a press on a submenu row opens it on release.
        if let Some(depth) = levels.iter().rposition(|(_, bounds)| ui.is_pointer_over(*bounds)) {
            let (menu, bounds) = &levels[depth];
            if let Some(index) = menu.items.iter().enumerate().find_map(|(index, item)| {
                (Self::dropdown_item_bounds(*bounds, index).contains(mouse)
                    && matches!(item, MenuItem::Submenu { .. }))
                    .then_some(index)
            }) {
                if self.submenu_path.get(depth) != Some(&index) && self.last_pointer != Some(mouse) && !pressed {
                    self.submenu_path.truncate(depth);
                    self.submenu_path.push(index);
                    self.keyboard_cursor = None;
                    levels = self.dropdown_levels(ui, theme);
                }
            } else if let Some(index) = menu.items.iter().enumerate().find_map(|(index, item)| {
                (Self::dropdown_item_bounds(*bounds, index).contains(mouse)
                    && matches!(item, MenuItem::Action { enabled: true, .. }))
                    .then_some(index)
            }) {
                // Keyboard navigation must work with a stationary pointer left over the
                // parent. Only a pointer move or press returns navigation to that menu.
                if self.last_pointer != Some(mouse) || pressed {
                    self.submenu_path.truncate(depth);
                    self.keyboard_cursor = Some(index);
                    levels.truncate(depth + 1);
                }
            }
        }
        self.last_pointer = Some(mouse);

        let mut clicked = None;
        for (depth, (menu, bounds)) in levels.iter().enumerate() {
            let covered = levels.iter().skip(depth + 1).any(|(_, child)| child.contains(mouse));
            ui.begin_overlay_in(ui::UiLayer::Modal, *bounds);
            ui.push_clip_rect(*bounds);
            ui.panel_styled(*bounds, theme.surface_2, theme.popup_border, 1.0);
            for (index, item) in menu.items.iter().enumerate() {
                let row = Self::dropdown_item_bounds(*bounds, index);
                if let Some(label) = Self::render_item(ui, menu, index, row, theme, !covered) {
                    self.submenu_path.truncate(depth);
                    self.record_dock_choice(&label);
                    clicked = Some(label);
                }
                if depth + 1 == levels.len() && self.keyboard_cursor == Some(index) {
                    ui.rect_border(row, theme.focus_ring, 2.0, 2.0);
                }
                if !covered && matches!(item, MenuItem::Submenu { .. })
                    && row.contains(mouse) && ui.mouse_just_released()
                {
                    self.submenu_path.truncate(depth);
                    self.submenu_path.push(index);
                    self.keyboard_cursor = None;
                }
            }
            ui.pop_clip_rect();
            ui.end_overlay();
        }
        if clicked.is_some() { self.close(); }
        clicked
    }

    pub(super) fn dropdown_levels(&self, ui: &UIContext, theme: &EditorTheme) -> Vec<(Menu, Rect)> {
        let Some(open_index) = self.open_menu else { return Vec::new(); };
        let root = self.menus[open_index].clone();
        let root_bounds = inside_window(Self::dropdown_bounds(&root, root.bounds), ui.window_size());
        let mut levels = vec![(root, root_bounds)];
        for &index in &self.submenu_path {
            let Some((parent, bounds)) = levels.last() else { break; };
            let Some(MenuItem::Submenu { items, .. }) = parent.items.get(index) else { break; };
            let mut child = Menu::new(format!("{}/{}", parent.title, index)).with_items(items.clone());
            child.dropdown_width = Self::measured_width(ui, &child, theme);
            let row = Self::dropdown_item_bounds(*bounds, index);
            let child_bounds = submenu_bounds(*bounds, row, &child, ui.window_size());
            levels.push((child, child_bounds));
        }
        levels
    }

    /// Compute the dropdown bounds for a menu anchored below its title — or below any
    /// rect: the context menu anchors at a point.
    pub(crate) fn dropdown_bounds(menu: &Menu, anchor: Rect) -> Rect {
        let dropdown_height = menu.items.len() as f32 * ROW_HEIGHT + 8.0;
        Rect::new(
            anchor.x,
            anchor.y + anchor.height,
            menu.dropdown_width,
            dropdown_height,
        )
    }

    /// The width at which every item's label clears its shortcut or submenu chevron: the
    /// mark column, the label, a gap and the trailing text, inside the panel's own inset.
    pub(crate) fn measured_width(ui: &UIContext, menu: &Menu, theme: &EditorTheme) -> f32 {
        menu.items
            .iter()
            .filter_map(|item| {
                let trailing = match item {
                    MenuItem::Action { shortcut: Some(shortcut), .. } => {
                        SHORTCUT_GAP + ui.measure_text_styled(shortcut, theme.fonts.small).x
                    }
                    MenuItem::Submenu { .. } => SHORTCUT_GAP + CHEVRON_BOX,
                    _ => 0.0,
                };
                let label_width = ui.measure_text_styled(item.label()?, theme.fonts.body).x;
                Some(MARK_COLUMN + label_width + trailing + PADDING + 2.0 * PANEL_INSET)
            })
            .fold(DROPDOWN_WIDTH, f32::max)
    }

    /// Whether a mouse press at `mouse` should close the open dropdown.
    ///
    /// Presses inside the dropdown are item interactions; presses on the open
    /// menu's own title must NOT close here because the title's click fires on
    /// mouse *release* — closing on press would make the release re-toggle the
    /// menu open (close/reopen flicker). Pressing a different title closes
    /// here, then that title's release opens its menu.
    pub(super) fn should_close_on_press(mouse: Vec2, dropdown: Rect, title: Rect) -> bool {
        !dropdown.contains(mouse) && !title.contains(mouse)
    }

    /// The row a dropdown draws item `index` in; a separator takes a row too.
    pub(crate) fn dropdown_item_bounds(dropdown_bounds: Rect, index: usize) -> Rect {
        Rect::new(
            dropdown_bounds.x + PANEL_INSET,
            dropdown_bounds.y + 4.0 + index as f32 * ROW_HEIGHT,
            dropdown_bounds.width - 2.0 * PANEL_INSET,
            ROW_HEIGHT,
        )
    }

    /// Render one flat dropdown for the context-menu caller, inside its existing scope.
    pub(crate) fn render_dropdown_static(ui: &mut UIContext, menu: &Menu, dropdown_bounds: Rect, theme: &EditorTheme) -> Option<String> {
        ui.panel_styled(dropdown_bounds, theme.surface_2, theme.popup_border, 1.0);
        for index in 0..menu.items.len() {
            let bounds = Self::dropdown_item_bounds(dropdown_bounds, index);
            if let Some(label) = Self::render_item(ui, menu, index, bounds, theme, true) {
                return Some(label);
            }
        }
        None
    }

    fn render_item(ui: &mut UIContext, menu: &Menu, index: usize, bounds: Rect, theme: &EditorTheme, interactive: bool) -> Option<String> {
        match &menu.items[index] {
            MenuItem::Action { label, shortcut, enabled, checked } => {
                let id = format!("menu_item_{}_{}", menu.title, index);
                let clicked = menu_row(ui, theme, id.as_str(), bounds, *enabled && interactive);
                draw_label(ui, theme, label, bounds, *checked, *enabled);
                if let Some(shortcut) = shortcut {
                    ui.label_in_bounds_styled(shortcut, bounds, ui::TextAlign::Right, theme.shortcut_hint, theme.fonts.small, PADDING);
                }
                if clicked { return Some(label.clone()); }
            }
            MenuItem::Separator => {
                let middle = bounds.center().y;
                ui.line(Vec2::new(bounds.x + 4.0, middle), Vec2::new(bounds.right() - 4.0, middle), theme.menu_separator, 1.0);
            }
            MenuItem::Submenu { label, checked, .. } => {
                let id = format!("menu_submenu_{}_{}", menu.title, index);
                menu_row(ui, theme, id.as_str(), bounds, interactive);
                draw_label(ui, theme, label, bounds, *checked, true);
                let chevron = Rect::new(bounds.right() - PADDING - CHEVRON_BOX, bounds.y, CHEVRON_BOX, bounds.height);
                draw_chevron(ui, chevron, true, theme.text_secondary);
            }
        }
        None
    }
}

/// One menu row's hit area and hover fill: flat until the pointer is on it, so the menu
/// reads as a list rather than a stack of buttons. Returns true on a click.
pub(crate) fn menu_row(ui: &mut UIContext, theme: &EditorTheme, id: impl Into<ui::WidgetId>, row: Rect, enabled: bool) -> bool {
    let result = ui.interact(id, row, enabled);
    if matches!(result.state, WidgetState::Hovered | WidgetState::Active) {
        ui.rect_rounded(row, theme.menu_open_highlight, 2.0);
    }
    result.clicked
}

/// The mark of a checked row, in the column every row keeps free for it.
pub(crate) fn draw_check(ui: &mut UIContext, theme: &EditorTheme, row: Rect) {
    let left = Vec2::new(row.x + PADDING, row.center().y);
    ui.line(left, left + Vec2::new(3.0, 3.0), theme.text_primary, 2.0);
    ui.line(left + Vec2::new(3.0, 3.0), left + Vec2::new(8.0, -4.0), theme.text_primary, 2.0);
}

fn draw_label(ui: &mut UIContext, theme: &EditorTheme, label: &str, row: Rect, checked: bool, enabled: bool) {
    if checked { draw_check(ui, theme, row); }
    let color = if enabled { theme.text_primary } else { theme.text_muted };
    let bounds = Rect::new(row.x + MARK_COLUMN, row.y, (row.width - MARK_COLUMN).max(0.0), row.height);
    ui.label_in_bounds_styled(label, bounds, ui::TextAlign::Left, color, theme.fonts.body, 0.0);
}

fn inside_window(bounds: Rect, window: Vec2) -> Rect {
    let width = bounds.width.min(window.x).max(0.0);
    let height = bounds.height.min(window.y).max(0.0);
    Rect::new(bounds.x.clamp(0.0, (window.x - width).max(0.0)),
        bounds.y.clamp(0.0, (window.y - height).max(0.0)), width, height)
}

fn submenu_bounds(parent: Rect, row: Rect, child: &Menu, window: Vec2) -> Rect {
    let width = child.dropdown_width.min(window.x);
    let x = if parent.right() + width <= window.x {
        parent.right()
    } else if parent.x >= width {
        parent.x - width
    } else {
        window.x - width
    };
    inside_window(Rect::new(x, row.y - 4.0, width, child.items.len() as f32 * ROW_HEIGHT + 8.0), window)
}
