//! One asset tile's interaction: the press that arms a drag of what the tile holds, the
//! click that selects it, the double-click that opens it, the right press that opens its
//! context menu, the hover border and the full-path tooltip.

use common::clock::Instant;
use glam::Vec2;

use editor::{AssetKind, DragDropState, DragPayload, EditorContext, EditorTheme, TileId, Tile};
use editor::fit_rect;
use super::{TILE_SIZE, TILE_LABEL_HEIGHT};

/// What one tile did this frame.
pub(super) struct TileInteraction {
    /// A press-and-release that did not turn into a drag.
    pub(super) clicked: bool,
    /// A left press landed on the tile this frame.
    pub(super) pressed: bool,
    /// A right press landed on the tile this frame.
    pub(super) right_pressed: bool,
}

/// What the grid's tiles did this frame, by tile index.
#[derive(Debug, Default)]
pub(super) struct TilePresses {
    pub(super) clicked: Option<TileId>,
    pressed: Option<TileId>,
    right_pressed: Option<TileId>,
}

impl TilePresses {
    pub(super) fn has_right_press(&self) -> bool { self.right_pressed.is_some() }
    pub(super) fn record(&mut self, identity: &TileId, tile: &TileInteraction) {
        if tile.clicked {
            self.clicked = Some(identity.clone());
        }
        if tile.pressed {
            self.pressed = Some(identity.clone());
        }
        if tile.right_pressed {
            self.right_pressed = Some(identity.clone());
        }
    }
}

/// Act on this frame's presses: a second left press on the same tile within the
/// double-click's bounds files its file's request, whatever the tile's kind; a right
/// press selects the tile, takes the keyboard and opens the context menu at the pointer.
/// A drag started since the last press forgets it.
pub(super) fn open_from_presses(editor: &mut EditorContext, presses: &TilePresses, mouse_pos: Vec2) {
    if editor.drag_drop.suppresses_click() {
        editor.asset_browser.last_press.forget();
    }
    if let Some(identity) = &presses.pressed {
        if let Some(request) = editor.asset_browser.press_tile(identity, Instant::now(), mouse_pos) {
            editor.open_requests.push(request);
        }
    }
    if let Some(identity) = &presses.right_pressed {
        super::select_tile(editor, identity);
        editor.asset_browser.holds_keyboard = true;
        open_tile_menu(editor, mouse_pos);
    }
}

/// Open the context menu over tile `index` with its corner at `anchor`; on the web its
/// items are disabled, since no program can be launched there.
pub(super) fn open_tile_menu(editor: &mut EditorContext, anchor: Vec2) {
    super::header::open_new_menu(editor, anchor, true);
}

/// Where a tile takes the pointer: its picture and the name under it, inside the grid.
pub(super) fn hit_rect(slot: common::Rect, grid: common::Rect) -> common::Rect {
    let top = slot.y.max(grid.y);
    let bottom = (slot.bottom() + TILE_LABEL_HEIGHT).min(grid.bottom());
    common::Rect::new(slot.x, top, slot.width, (bottom - top).max(0.0))
}

/// Press arms a drag (images, .rhai scripts, sounds, songs and SoundFonts); a plain click
/// selects the tile.
pub(super) fn tile_interaction(
    ui: &mut ui::UIContext,
    drag_drop: &mut DragDropState,
    theme: &EditorTheme,
    entry: &editor::AssetEntry,
    identity: &TileId,
    slot: common::Rect,
    mouse_pos: Vec2,
) -> TileInteraction {
    let slot_ui = ui::Rect::new(slot.x, slot.y, slot.width, slot.height);
    let result = ui.interact(ui::WidgetId::hashed(&format!("asset_file:{}", identity.path)), slot_ui, true);
    let hovered = ui.is_pointer_over(slot_ui);
    if hovered {
        ui.rect_border(slot_ui, theme.hover_fill, 1.5, 4.0);
    }
    // The label under the tile is the name alone, so resting on it is how the full
    // relative path is read.
    ui.tooltip(slot_ui, &entry.relative_path);

    if let Some(texture) = entry.sprite_texture() {
        if result.state == ui::WidgetState::Active && ui.mouse_just_pressed() {
            drag_drop.arm(
                DragPayload::Texture { texture, path: entry.relative_path.clone() },
                mouse_pos,
            );
        }
    } else if entry.kind == AssetKind::Script
        && std::path::Path::new(&entry.relative_path)
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("rhai"))
        && result.state == ui::WidgetState::Active
        && ui.mouse_just_pressed()
    {
        drag_drop.arm(
            DragPayload::Script { path: entry.relative_path.clone() },
            mouse_pos,
        );
    } else if entry.kind == AssetKind::Sound
        && result.state == ui::WidgetState::Active
        && ui.mouse_just_pressed()
    {
        drag_drop.arm(DragPayload::Sound { path: entry.relative_path.clone() }, mouse_pos);
    } else if matches!(entry.kind, AssetKind::Song | AssetKind::SoundFont)
        && result.state == ui::WidgetState::Active
        && ui.mouse_just_pressed()
    {
        let path = entry.relative_path.clone();
        let payload = match entry.kind {
            AssetKind::Song => DragPayload::Song { path },
            _ => DragPayload::SoundFont { path },
        };
        drag_drop.arm(payload, mouse_pos);
    }

    TileInteraction {
        clicked: result.clicked && !drag_drop.suppresses_click(),
        pressed: result.state == ui::WidgetState::Active && ui.mouse_just_pressed(),
        right_pressed: result.state == ui::WidgetState::Hovered && ui.mouse_right_just_pressed(),
    }
}

/// Space between a tile's edge and what it holds.
const TILE_INSET: f32 = 3.0;
const BADGE_HEIGHT: f32 = 16.0;

pub(super) fn render_tile(
    ui: &mut ui::UIContext,
    theme: &editor::EditorTheme,
    entry: &editor::AssetEntry,
    slot: common::Rect,
    selected: bool,
) {
    let slot_ui = ui::Rect::new(slot.x, slot.y, slot.width, slot.height);

    // Tile background + content
    let background = if selected { theme.selection_fill } else { theme.surface_2 };
    ui.rect_rounded(slot_ui, background, 4.0);
    match (entry.kind, entry.texture_handle) {
        (AssetKind::Image | AssetKind::Aseprite, Some(handle)) => {
            let (width, height) = entry.image_size.unwrap_or((1, 1));
            let img = fit_rect(width, height, art_bounds(entry, slot));
            ui.image_region(
                ui::Rect::new(img.x, img.y, img.width, img.height),
                handle,
                ui::Color::WHITE,
                entry.first_cell.unwrap_or([0.0, 0.0, 1.0, 1.0]),
            );
        }
        (AssetKind::Image | AssetKind::Aseprite, None) => {
            let color = if entry.load_failed { theme.error_red } else { theme.text_muted };
            ui.label_in_bounds_styled(
                if entry.load_failed { "!" } else { "…" },
                slot_ui,
                ui::TextAlign::Center,
                color,
                theme.fonts.heading,
                0.0,
            );
        }
        (AssetKind::Scene, _) => {
            // Simple scene glyph: a page outline with a fold tick
            let page = ui::Rect::new(slot.x + 20.0, slot.y + 12.0, slot.width - 40.0, slot.height - 24.0);
            ui.rect_border(page, theme.text_secondary, 1.5, 2.0);
            ui.rect(
                ui::Rect::new(page.x + page.width - 12.0, page.y, 12.0, 2.0),
                theme.text_secondary,
            );
        }
        (_, _) => {
            let extension = std::path::Path::new(&entry.name)
                .extension()
                .and_then(|ext| ext.to_str())
                .unwrap_or("")
                .to_ascii_uppercase();
            ui.label_in_bounds_styled(
                &extension,
                slot_ui,
                ui::TextAlign::Center,
                theme.text_secondary,
                theme.fonts.heading,
                0.0,
            );
        }
    }

    if entry.has_sidecar && entry.kind == AssetKind::Image {
        let badge = ui::Rect::new(slot.right() - 39.0, slot.y + TILE_INSET, 36.0, BADGE_HEIGHT);
        ui.rect_rounded(badge, theme.surface_4, 2.0);
        ui.label_in_bounds_styled("sheet", badge, ui::TextAlign::Center, theme.text_primary, theme.fonts.small, 0.0);
    }
    if entry.kind == AssetKind::Companion {
        let badge = ui::Rect::new(slot.right() - 47.0, slot.y + TILE_INSET, 44.0, BADGE_HEIGHT);
        ui.rect_rounded(badge, theme.surface_4, 2.0);
        ui.label_in_bounds_styled("orphan", badge, ui::TextAlign::Center, theme.text_primary, theme.fonts.small, 0.0);
    }

    draw_tile_label(ui, theme, &entry.name, slot);
}

/// Draw a tile's name under it, on a second line when one is too narrow.
fn draw_tile_label(ui: &mut ui::UIContext, theme: &EditorTheme, name: &str, slot: common::Rect) {
    let lines = tile_label_lines(name, |text| ui.measure_text_styled(text, theme.fonts.small).x);
    let line_height = TILE_LABEL_HEIGHT / 2.0;
    for (index, line) in lines.iter().enumerate() {
        let bounds = ui::Rect::new(slot.x, slot.y + TILE_SIZE + index as f32 * line_height, TILE_SIZE, line_height);
        ui.label_in_bounds_styled(line, bounds, ui::TextAlign::Center, theme.text_secondary, theme.fonts.small, 0.0);
    }
}

/// A name as the one or two lines it takes under a tile. It breaks after a word where the
/// rest then fits, else where the tile ends, and keeps some of the stem beside a file's
/// extension; only a name past two lines is truncated.
fn tile_label_lines(name: &str, measure: impl Fn(&str) -> f32) -> Vec<String> {
    if measure(name) <= TILE_SIZE {
        return vec![name.to_string()];
    }
    let fitting = |(index, _): &(usize, char)| *index > 0 && measure(&name[..*index]) <= TILE_SIZE;
    let breaks: Vec<usize> = name.char_indices().filter(fitting).map(|(index, _)| index).collect();
    let extension_start = name.rfind('.').filter(|dot| *dot > 0).unwrap_or(name.len());
    // Only where the rest then fits: a folder's dot starts no extension, and keeping to its
    // left would cut a name that two lines hold whole.
    let whole_breaks: Vec<usize> = breaks.iter().rev().copied()
        .filter(|index| *index < extension_start && measure(&name[*index..]) <= TILE_SIZE)
        .collect();
    let after_a_word = whole_breaks.iter().find(|index| name[..**index].ends_with(['_', '-', ' ', '.']));
    let Some(split) = after_a_word.or(whole_breaks.first()).or(breaks.last()).copied() else {
        return vec![tile_label(name, measure)];
    };
    vec![name[..split].to_string(), tile_label(&name[split..], measure)]
}

/// Where a tile draws its picture: the whole tile, less a strip along the top when a badge
/// stands there, so the badge never hides the art it describes.
fn art_bounds(entry: &editor::AssetEntry, slot: common::Rect) -> common::Rect {
    let top = if entry.has_sidecar && entry.kind == AssetKind::Image { BADGE_HEIGHT + 2.0 * TILE_INSET } else { TILE_INSET };
    common::Rect::new(slot.x + TILE_INSET, slot.y + top, slot.width - 2.0 * TILE_INSET, slot.height - top - TILE_INSET)
}

/// One line of a tile's name: truncated with an ellipsis to
/// the tile's own width according to the caller's measurement.
pub(super) fn tile_label(name: &str, measure: impl Fn(&str) -> f32) -> String {
    editor::ellipsize(name, TILE_SIZE, measure)
}

pub(super) fn render_folder(ui: &mut ui::UIContext, theme: &EditorTheme, tile: &Tile, slot: common::Rect, selected: bool) {
    ui.rect_rounded(slot, if selected { theme.selection_fill } else { theme.surface_2 }, 4.0);
    let icon = if tile.name == ".." { editor::icons::Icon::Up } else { editor::icons::Icon::Folder };
    editor::icons::draw_icon(ui, icon, slot.shrink(16.0), theme.text_secondary, 2.0);
    draw_tile_label(ui, theme, &tile.name, slot);
}

pub(super) fn folder_interaction(ui: &mut ui::UIContext, theme: &EditorTheme, tile: &Tile, slot: common::Rect) -> TileInteraction {
    let result = ui.interact(ui::WidgetId::hashed(&format!("asset_folder:{}", tile.id.path)), slot, true);
    if result.state == ui::WidgetState::Hovered { ui.rect_border(slot, theme.hover_fill, 1.5, 4.0); }
    ui.tooltip(slot, if tile.name == ".." { "Parent folder" } else { &tile.id.path });
    TileInteraction {
        clicked: result.clicked,
        pressed: result.state == ui::WidgetState::Active && ui.mouse_just_pressed(),
        right_pressed: result.state == ui::WidgetState::Hovered && ui.mouse_right_just_pressed(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use editor::AssetEntry;
    use input::prelude::MouseButton;

    const SLOT: common::Rect = common::Rect::new(40.0, 40.0, 72.0, 72.0);

    #[test]
    fn a_long_name_takes_a_second_line_and_only_a_longer_one_is_cut() {
        let measure = |text: &str| text.chars().count() as f32 * 6.0; // twelve to a line
        assert_eq!(tile_label_lines("hero.png", measure), ["hero.png"]);
        assert_eq!(tile_label_lines("wood_texture.png", measure), ["wood_", "texture.png"]);
        assert_eq!(tile_label_lines("hero_idle.png", measure), ["hero_", "idle.png"], "never a lone extension");
        assert_eq!(tile_label_lines("background12.png", measure), ["background1", "2.png"]);
        assert_eq!(tile_label_lines("abcdefghijk.png", measure), ["abcdefghij", "k.png"]);
        assert_eq!(tile_label_lines("hero.idle.png", measure), ["hero.", "idle.png"]);
        assert_eq!(tile_label_lines("v1.environment_assets", measure), ["v1.environme", "nt_assets"], "a dotted folder, whole");
        assert_eq!(tile_label_lines("backgroundsunset", measure), ["backgroundsu", "nset"]);
        assert_eq!(tile_label_lines("a_very_long_background_name.png", measure), ["a_very_long_", "background_…"]);
    }

    #[test]
    fn the_master_thumbnail_uses_the_first_cells_region_and_aspect_ratio() {
        let mut ui = ui::UIContext::new();
        let first_cell = [0.0, 0.0, 0.25, 0.5];
        let entry = AssetEntry {
            name: "hero.aseprite".into(),
            relative_path: "sprites/hero.aseprite".into(),
            kind: AssetKind::Aseprite,
            texture_handle: Some(7),
            load_failed: false,
            has_sidecar: false,
            image_size: Some((32, 16)),
            first_cell: Some(first_cell),
        };
        render_tile(&mut ui, &EditorTheme::default(), &entry, SLOT, false);
        let draws = ui.draw_list().commands();
        assert!(draws.iter().any(|command| {
            matches!(command, ui::DrawCommand::Image { texture_id: 7, texture_region, bounds, .. }
                if *texture_region == first_cell && bounds.width == 2.0 * bounds.height)
        }));
    }

    #[test]
    fn a_tile_takes_the_pointer_on_its_name_and_never_over_the_header() {
        let grid = common::Rect::new(0.0, 60.0, 400.0, 200.0);
        let whole = hit_rect(common::Rect::new(40.0, 70.0, 72.0, 72.0), grid);
        assert!(whole.contains(Vec2::new(76.0, 70.0 + 72.0 + TILE_LABEL_HEIGHT - 1.0)), "the name's second line");
        let scrolled = hit_rect(common::Rect::new(40.0, 20.0, 72.0, 72.0), grid);
        assert!(!scrolled.contains(Vec2::new(76.0, 50.0)), "the part under the header");
        assert!(scrolled.contains(Vec2::new(76.0, 80.0)));
        let gone = hit_rect(common::Rect::new(40.0, -100.0, 72.0, 72.0), grid);
        assert_eq!(gone.height, 0.0);
    }

    fn editor_with_a_song_tile() -> EditorContext {
        let mut editor = EditorContext::new();
        editor.asset_browser.current_folder = "music".into();
        editor.asset_browser.apply_scan(editor::AssetScan { files: vec![AssetEntry {
            name: "theme.mid".to_string(),
            relative_path: "music/theme.mid".to_string(),
            kind: AssetKind::Song,
            texture_handle: None,
            load_failed: false,
            has_sidecar: false, image_size: None, first_cell: None,
        }], folders: vec![editor::AssetFolder { name: "music".into(), relative_path: "music".into() }] });
        editor
    }

    /// One frame of the grid's one tile, its presses acted on as the panel does.
    fn tile_frame(editor: &mut EditorContext, ui: &mut ui::UIContext, input: &input::InputHandler) -> TileInteraction {
        let pointer = input.mouse().position();
        let pointer = Vec2::new(pointer.x, pointer.y);
        ui.begin_frame_dt(input, Vec2::new(800.0, 600.0), 0.016);
        editor.drag_drop.begin_frame(pointer, ui.mouse_down(), ui.mouse_just_released());
        let entry = editor.asset_browser.entries[0].clone();
        let tile = tile_interaction(ui, &mut editor.drag_drop, &editor.theme, &entry, &editor::TileId::file(&entry.relative_path), SLOT, pointer);
        let mut presses = TilePresses::default();
        presses.record(&editor::TileId::file(&entry.relative_path), &tile);
        open_from_presses(editor, &presses, pointer);
        ui.end_frame();
        tile
    }

    fn click(editor: &mut EditorContext, ui: &mut ui::UIContext, input: &mut input::InputHandler, button: MouseButton) {
        input.update();
        input.mouse_mut().update_position(SLOT.center().x, SLOT.center().y);
        input.mouse_mut().handle_button_press(button);
        tile_frame(editor, ui, input);
        input.update();
        input.mouse_mut().handle_button_release(button);
        tile_frame(editor, ui, input);
    }

    #[test]
    fn test_a_press_and_release_clicks_a_tile_and_a_press_that_moves_drags_it_and_never_clicks() {
        for travel in [0.0, 20.0] {
            let mut editor = editor_with_a_song_tile();
            let (mut ui, mut input) = (ui::UIContext::new(), input::InputHandler::new());
            input.mouse_mut().update_position(SLOT.center().x, SLOT.center().y);
            input.mouse_mut().handle_button_press(MouseButton::Left);
            let pressed = tile_frame(&mut editor, &mut ui, &input);
            assert!(pressed.pressed && !pressed.clicked, "a press alone is no click");

            // The pointer stays on the tile, so only the travel tells a drag from a click.
            input.update();
            input.mouse_mut().update_position(SLOT.center().x + travel, SLOT.center().y);
            assert!(!tile_frame(&mut editor, &mut ui, &input).clicked);
            let dragged = editor.drag_drop.dragging_payload().cloned();

            input.update();
            input.mouse_mut().handle_button_release(MouseButton::Left);
            let released = tile_frame(&mut editor, &mut ui, &input);
            if travel == 0.0 {
                assert!(released.clicked && dragged.is_none());
            } else {
                assert!(!released.clicked, "a drag's release is not a click");
                assert_eq!(dragged, Some(DragPayload::Song { path: "music/theme.mid".to_string() }));
            }
        }
    }

    #[test]
    fn test_a_double_click_on_a_tile_files_one_request_for_its_path_whatever_its_kind() {
        let mut editor = editor_with_a_song_tile();
        let (mut ui, mut input) = (ui::UIContext::new(), input::InputHandler::new());
        click(&mut editor, &mut ui, &mut input, MouseButton::Left);
        assert!(editor.open_requests.is_empty(), "one click selects and opens nothing");
        click(&mut editor, &mut ui, &mut input, MouseButton::Left);
        assert_eq!(editor.open_requests, vec![editor::open_file_request("music/theme.mid")]);
    }

    #[test]
    fn test_a_right_press_on_a_tile_selects_it_takes_the_keyboard_and_opens_the_menu_there() {
        let mut editor = editor_with_a_song_tile();
        let (mut ui, mut input) = (ui::UIContext::new(), input::InputHandler::new());
        click(&mut editor, &mut ui, &mut input, MouseButton::Right);

        assert_eq!(editor.asset_browser.selected, Some(editor::TileId::file("music/theme.mid")));
        assert!(editor.asset_browser.holds_keyboard);
        assert_eq!(editor.context_menu.labels(), vec!["New Folder…", "New Scene…", "New Script…", "New Sheet sidecar", "New Song sidecar", "Rename…", "Delete…", "Open with the system default", "Open containing folder"]);
        let bounds = editor.context_menu.bounds(&ui, &editor.theme).map(|bounds| (bounds.x, bounds.y));
        assert_eq!(bounds, Some((SLOT.center().x, SLOT.center().y)), "the menu opens at the press");
        assert!(editor.open_requests.is_empty() && editor.drag_drop.dragging_payload().is_none(), "a right press arms no drag");
    }
}

#[cfg(test)]
mod folder_tests {
    use super::*;

    #[test]
    fn a_folder_double_press_enters_without_opening_a_file_or_arming_a_drag() {
        let mut editor = EditorContext::new();
        editor.asset_browser.apply_scan(editor::AssetScan { files: vec![], folders: vec![editor::AssetFolder { name: "sprites".into(), relative_path: "sprites".into() }] });
        let identity = editor::TileId::folder("sprites");
        let tile = editor.asset_browser.visible_tiles()[0].clone();
        let mut ui = ui::UIContext::new();
        let mut input = input::InputHandler::new();
        let slot = common::Rect::new(40.0, 40.0, 72.0, 72.0);
        input.mouse_mut().update_position(60.0, 60.0);
        for _ in 0..2 {
            input.update();
            input.mouse_mut().handle_button_press(input::prelude::MouseButton::Left);
            ui.begin_frame(&input, Vec2::new(800.0, 600.0));
            let interaction = folder_interaction(&mut ui, &editor.theme, &tile, slot);
            let mut presses = TilePresses::default();
            presses.record(&identity, &interaction);
            open_from_presses(&mut editor, &presses, Vec2::new(60.0, 60.0));
            ui.end_frame();
            input.update();
            input.mouse_mut().handle_button_release(input::prelude::MouseButton::Left);
            ui.begin_frame(&input, Vec2::new(800.0, 600.0));
            folder_interaction(&mut ui, &editor.theme, &tile, slot);
            ui.end_frame();
        }
        assert_eq!(editor.asset_browser.current_folder, "sprites");
        assert!(editor.open_requests.is_empty());
        assert!(editor.drag_drop.dragging_payload().is_none());
        // The release's click names the folder just entered, which the new grid does not show.
        super::super::select_tile(&mut editor, &identity);
        assert_eq!(editor.asset_browser.selected, None, "a tile outside the grid is never selected");
    }
}
