//! Inspector panel: editable component fields with undo-recorded writeback,
//! remove buttons, and the add-component popup. One renderer serves both
//! states — while a play session runs it draws the same rows read-only.

use std::hash::{DefaultHasher, Hash, Hasher};

use glam::Vec2;

use ecs::World;
use editor::{
    edit_all_components, layout, CommandHistory, EditorContext, InspectorFrame,
};
use ui::{UIContext, WidgetId};

use super::add_component_popup;

/// Appended to the inspector heading's detail line while a play session
/// runs: the values on screen are the simulation's, not the scene's.
pub(super) const LIVE_MARKER: &str = " \u{b7} live";

/// A selection change must not let a pending Tab land on the new entity's
/// equivalent widget, even when the layout gives both fields the same id.
pub(crate) fn inspector_field_region(entity: ecs::EntityId) -> WidgetId {
    let mut hasher = DefaultHasher::new();
    ("Inspector fields", entity).hash(&mut hasher);
    WidgetId::new(hasher.finish())
}

/// Inspector — component inspection for the selected entity.
///
/// During Editing/Paused the fields write back live; during Playing the
/// same rows draw read-only, so the panel measures — and scrolls —
/// identically either way.
pub(super) fn render_inspector(
    editor: &mut EditorContext,
    ui: &mut UIContext,
    world: &mut World,
    texture_path: &dyn Fn(u32) -> Option<String>,
    bounds: common::Rect,
    command_history: &mut CommandHistory,
) {
    let line_height = layout::LINE_HEIGHT;
    let padding = layout::PADDING;
    let content_x = bounds.x + padding;

    // A different entity starts at the top with no traversal from the old selection.
    let selected = editor.selection.primary();
    if editor.inspector_scroll_entity != selected {
        if let Some(previous) = editor.inspector_scroll_entity {
            ui.leave_field_region(inspector_field_region(previous));
        }
        editor.inspector_scroll = Default::default();
        editor.inspector_scroll_entity = selected;
        editor.inspector_state.close_color_editor();
        ui.cancel_active_scrubs();
    }

    let entity_id = match selected {
        Some(id) => id,
        None => {
            editor::draw_empty_state(
                ui,
                &editor.theme,
                bounds,
                "No selection",
                "Click an entity in the scene or in the Hierarchy to edit its components.",
            );
            return;
        }
    };

    // Panel scroll: offset the whole walk; content height is
    // measured at the end (partial rows bleed one row past the panel edge;
    // clipping today is cull-only).
    // While the add-component popup is open the wheel is NOT ours: the
    // window-anchored popup would detach from its scrolling button.
    let wheel = if editor.is_add_component_popup_open() {
        0.0
    } else {
        ui.scroll_delta()
    };
    let offset = editor.inspector_scroll.begin_frame(
        bounds,
        ui.mouse_pos(),
        wheel,
        bounds.height,
    );
    let top = bounds.y + padding - offset;
    let mut y = top;

    // The name leads, the id follows underneath. Both are drawn in a rect
    // of their own line height rather than at a bare position: UI text y is
    // the BASELINE, so a heading placed at the content top loses its
    // ascenders off the panel edge.
    let display_name = editor::entity_display_name(world, entity_id);
    let (heading, mut detail) = editor
        .selection
        .inspector_heading(&display_name)
        .unwrap_or_else(|| (display_name.clone(), format!("Entity {}", entity_id.value())));
    // The rows look the same in both states, so the heading is where the
    // panel says which one it is in.
    if editor.is_playing() {
        detail.push_str(LIVE_MARKER);
    }
    let heading_size = editor.theme.fonts.heading;
    let heading_rect = common::Rect::new(content_x, y, bounds.width - 2.0 * padding, heading_size);
    match editor.fonts.bold {
        Some(bold) => ui.label_in_bounds_with_font(
            &heading,
            heading_rect,
            ui::TextAlign::Left,
            editor.theme.text_primary,
            bold,
            heading_size,
        ),
        None => ui.label_in_bounds_styled(
            &heading,
            heading_rect,
            ui::TextAlign::Left,
            editor.theme.text_primary,
            heading_size,
            0.0,
        ),
    }
    y += heading_size + editor::layout::GAP;
    let detail_size = editor.theme.fonts.small;
    ui.label_in_bounds_styled(
        &detail,
        common::Rect::new(content_x, y, bounds.width - 2.0 * padding, detail_size),
        ui::TextAlign::Left,
        editor.theme.text_muted,
        detail_size,
        0.0,
    );
    y += line_height;

    let content_width = bounds.width - 2.0 * padding;
    let final_y = render_inspector_rows(
        editor,
        ui,
        world,
        texture_path,
        entity_id,
        InspectorLayout {
            x: content_x,
            width: content_width,
            y,
            bounds,
            scroll_offset: offset,
        },
        command_history,
    );
    editor
        .inspector_scroll
        .end_frame(final_y - top + padding, bounds.height);
}

/// Build inspector extras: texture display path resolved up front and the
/// drag-drop coordinator handed to the inspector.
fn build_inspector_extras<'a>(
    editor: &'a mut EditorContext,
    world: &World,
    entity_id: ecs::EntityId,
    texture_path: &dyn Fn(u32) -> Option<String>,
) -> editor::InspectorExtras<'a> {
    let texture_display = world
        .get::<ecs::sprite_components::Sprite>(entity_id)
        .and_then(|sprite| texture_path(sprite.texture_handle));
    editor::InspectorExtras {
        drag_drop: &mut editor.drag_drop,
        inspector_state: &mut editor.inspector_state,
        texture_display,
        animation_sidecar_display: world
            .get::<ecs::SpriteAnimation>(entity_id)
            .and_then(|animation| animation.sheet.as_deref())
            .filter(|sheet| !common::asset_path::is_aseprite_path(std::path::Path::new(sheet)))
            .map(|sheet| engine_core::sheet_file::sidecar_path_for(sheet).display().to_string()),
        animation_driven_by_state_machine: world.get::<ecs::ClipStateMachine>(entity_id).is_some(),
        warnings: Vec::new(),
        scroll_target: editor.inspector_scroll_request,
        scroll_target_y: None,
        can_open_source: cfg!(not(target_arch = "wasm32")),
        open_source: None,
        edit_binding_label: editor.external_tools.tool_name(editor::external_tools::FileType::Midi).edit_item(),
        song_choices: editor.edit_binding.song_choices.clone(),
        chosen_song: editor.edit_binding.chosen_song.clone(),
        edit_binding: None,
        script_catalog: &editor.script_catalog,
        script_picker_open: editor.script_picker_open,
        named_entities: if editor.script_picker_open {
            editor::named_entities_by_name(world)
        } else {
            std::collections::BTreeMap::new()
        },
    }
}

/// Seal undo merge on commit, check for name ambiguity, and publish warnings.
fn warn_after_edit(
    editor: &mut EditorContext,
    world: &World,
    command_history: &mut CommandHistory,
    entity_id: ecs::EntityId,
    name_before: Option<String>,
    committed: bool,
    mut warnings: Vec<String>,
) {
    // Gesture boundary: an edit committed this frame (typed commit or scrub
    // release) seals the top undo entry, so the NEXT gesture on the same
    // field becomes its own undo step instead of merging forever.
    if committed {
        command_history.break_merge();
    }

    let name_after = world
        .get::<ecs::Name>(entity_id)
        .map(|name| name.as_str().to_string());
    if let Some(new_name) = name_after.filter(|after| Some(after) != name_before.as_ref()) {
        warnings.extend(super::name_ambiguity_warning(world, &new_name));
    }
    // Soft-range warnings: typed values beyond a field's usual range
    // are accepted by design. Every warning raised this frame — name
    // ambiguity included — lands in ONE transient status message, so none
    // overwrites another.
    if !warnings.is_empty() {
        editor.status_bar.show_message(format!("Warning: {}", warnings.join(" · ")));
    }
}

/// Where the editable walk starts: the content column, its width, and the
/// first row's y after the heading.
struct InspectorLayout {
    x: f32,
    width: f32,
    y: f32,
    bounds: common::Rect,
    scroll_offset: f32,
}

/// The inspector's one component walk. Writes back live while Editing or
/// Paused; while Playing every row draws read-only. Returns the next Y
/// (for scroll content measurement).
fn render_inspector_rows(
    editor: &mut EditorContext,
    ui: &mut UIContext,
    world: &mut World,
    texture_path: &dyn Fn(u32) -> Option<String>,
    entity_id: ecs::EntityId,
    layout: InspectorLayout,
    command_history: &mut CommandHistory,
) -> f32 {
    let line_height = layout::LINE_HEIGHT;
    let inspect_style = editor.theme.inspector_style();
    // Numeric inputs render in the crate-shipped monospace face.
    let field_style = editor.theme.editable_field_style().with_numeric_font(editor.fonts.mono);

    let playing = editor.is_playing();
    let mut extras = build_inspector_extras(editor, world, entity_id, texture_path);

    // A Name edit landing this frame must trigger the same ambiguity
    // warning as a hierarchy F2 rename — snapshot before,
    // compare after.
    let name_before = world
        .get::<ecs::Name>(entity_id)
        .map(|name| name.as_str().to_string());

    // Every per-component block (field editors, undo-recorded writeback,
    // remove buttons, read-only fallbacks) is generated from the editor's
    // component registry — adding a component to the registry is all it
    // takes to appear here.
    let commit_mark = ui.edit_commits().len();
    let ((next_y, component_index), pending_field) = ui.with_field_viewport(
        inspector_field_region(entity_id),
        layout.bounds,
        |ui| {
            let mut frame = InspectorFrame {
                ui,
                inspect_style: &inspect_style,
                field_style: &field_style,
                x: layout.x,
                width: layout.width,
                section_gap: line_height * 0.5,
                read_only: playing,
            };
            edit_all_components(&mut frame, world, entity_id, command_history, layout.y, &mut extras)
        },
    );
    let target_y = extras.scroll_target_y;
    let open_request = extras.open_source.take();
    let chosen_song = extras.chosen_song.take();
    let edit_binding = extras.edit_binding.take();
    let warnings = std::mem::take(&mut extras.warnings);
    let script_picker_open = extras.script_picker_open;
    drop(extras);
    editor.script_picker_open = script_picker_open;

    if playing {
        let _ = editor.inspector_state.take_component_menu();
        if editor.inspector_state.take_component_action().is_some() {
            editor
                .status_bar
                .show_error("Pause or stop Play before changing components");
        }
    } else {
        if let Some(request) = editor.inspector_state.take_component_menu() {
            editor.context_menu.open_for_component(
                request.anchor,
                request.entity,
                &request.component,
                request.can_reset,
                editor.inspector_state.copied_component_name(),
            );
        }
        if let Some(action) = editor.inspector_state.take_component_action() {
            match editor::apply_component_menu_action(
                &action,
                world,
                command_history,
                &mut editor.inspector_state,
                texture_path,
            ) {
                editor::ComponentActionOutcome::Notice(message) => {
                    editor.status_bar.show_message(message);
                }
                editor::ComponentActionOutcome::Error(error) => {
                    editor.status_bar.show_error(error);
                }
            }
        }
    }

    let row_committed = ui.take_edit_commits_since(commit_mark);
    let mut color_editor_committed = false;
    // Consume every channel's commit, even when another channel already committed.
    for channel in 0..=4 {
        color_editor_committed |= ui.take_edit_commit_for(editor::color_editor_channel_id(channel));
    }

    if let Some(target_y) = target_y {
        let target_offset =
            target_y + layout.scroll_offset - (layout.bounds.y + layout::PADDING);
        editor.inspector_scroll.scroll_to(target_offset);
    }
    if let Some(field) = pending_field {
        let delta = if field.y < layout.bounds.y {
            field.y - layout.bounds.y
        } else {
            (field.bottom() - layout.bounds.bottom()).max(0.0)
        };
        if delta != 0.0 {
            editor.inspector_scroll.scroll_to(layout.scroll_offset + delta);
        }
    }
    editor.inspector_scroll_request = None;
    if let Some(open_request) = open_request {
        editor.open_requests.push(open_request);
    }
    // The host resolves the song and the track after the panels, where its rule's state is.
    editor.edit_binding.chosen_song = chosen_song;
    if edit_binding.is_some() {
        editor.edit_binding.requested = edit_binding;
    }

    warn_after_edit(
        editor,
        world,
        command_history,
        entity_id,
        name_before,
        row_committed || color_editor_committed,
        warnings,
    );

    add_component_popup::render_add_component_section(
        editor,
        ui,
        world,
        command_history,
        entity_id,
        add_component_popup::AddComponentSection {
            origin: Vec2::new(layout.x, next_y),
            component_index,
            enabled: !playing,
        },
    )
}
