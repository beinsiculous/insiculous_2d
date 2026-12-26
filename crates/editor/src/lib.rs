//! Visual scene editor for the insiculous_2d game engine.
//!
//! This crate provides a visual editor for building game worlds, editing
//! entity properties, and managing scene hierarchies. The editor is built
//! on top of the existing immediate-mode UI system and integrates with
//! the engine's ECS, rendering, and asset systems.
//!
//! # Features
//! - Dockable panel system (Scene view, Inspector, Hierarchy, Asset browser)
//! - Entity selection and manipulation (Select, Move, Rotate, Scale)
//! - Visual transform gizmos with grid snapping
//! - Scene saving/loading with editor state preservation
//! - Component property editing with automatic UI generation
//!
//! # Example
//! ```
//! use editor::EditorContext;
//! use ecs::World;
//!
//! // EditorContext holds all editor state: selection, tools, play state,
//! // theme, and panels. The `editor_integration` crate wires it to a
//! // running game via `run_game_with_editor()`.
//! let mut editor = EditorContext::new();
//! let mut world = World::new();
//! let entity = world.create_entity();
//!
//! editor.selection.select(entity);
//! assert_eq!(editor.selection.primary(), Some(entity));
//! assert!(editor.is_editing()); // starts in Editing play state
//! ```

mod asset_browser;
pub mod archetype;
pub use archetype::Archetype;
pub mod command_api;
mod behavior_editor;
mod confirm_dialog;
mod prompt_dialog;
pub use prompt_dialog::{PromptDialog, PromptOutcome};
mod script_editor;
mod collider_overlay;
pub mod color_editor_popup;
pub mod color_hex;
mod double_click;
mod drag_drop;
pub mod commands;
pub mod conductor;
pub mod console;
mod component_editors;
mod component_header;
mod composite_rows;
mod context;
pub mod context_menu;
mod dock;
mod editable_inspector;
mod field_style;
mod field_widgets;
mod row_layout;
mod read_only_rows;
pub mod fonts;
mod editor_input;
mod gizmo;
mod gizmo_math;
mod clipboard;
mod grid;
mod empty_state;
mod entity_names;
mod hierarchy;
pub mod icons;
mod inspector;
mod inspector_state;
mod inspector_toggles;
mod menu;
pub mod physical_floors;
mod picking;
mod play_controls;
mod play_state;
mod scroll;
mod selection;
mod selection_outline;
pub mod settings_panel;
pub mod song;
mod sound_field;
pub mod status_bar;
pub mod stored_component;
mod text_field;
mod texture_field;
pub mod toolbar_strip;
mod ui_component_editors;
pub mod theme;
pub mod typography;
mod toolbar;
mod viewport;
mod viewport_input;
pub mod editor_preferences;
pub mod external_tools;
pub mod game_frame_overlay;
pub mod layout;
pub mod overflow_menu;
pub mod view_toggles;
pub mod world_lines;
pub mod world_snapshot;

#[cfg(test)]
mod accessibility_tests;
#[cfg(test)]
mod test_support;

// Re-export main types
pub use asset_browser::{
    fit_rect, open_file_request, open_folder_request, scan_assets, AssetBrowserState, AssetEntry, AssetKind, TileStep, Tile, TileId, TileKind, AssetScan, AssetFolder,
    kind_root, validate_name, validate_rename, validate_folder, route_new_file, asset_family, companion_path, companion_on_disk,
};
pub use behavior_editor::edit_behavior;
pub use confirm_dialog::{ConfirmChoice, ConfirmDialog};
pub use drag_drop::{DragDropState, DragPayload, SpriteTexture, DRAG_THRESHOLD};
pub use song::{Gesture, SongDocument, SongEdit, SongEditError};
pub use sound_field::edit_sound_field;
pub use texture_field::{edit_texture_field, InspectorExtras};
pub use collider_overlay::{
    collider_outline_segments, render_collider_overlay, ColliderOverlayColors,
};
pub use commands::{CommandHistory, EditorCommand};
pub use component_editors::{
    apply_component_edit, edit_collider, edit_rigid_body, edit_sprite,
    edit_transform2d, ComponentEdit, EditBindingState,
};
pub use context::{EditorContext, SongMirror};
pub use editor_preferences::{EditorPreferences, GroupPrefs, PanelPrefs};
pub use dock::{panel_id_for_menu_label, DockAction, DockArea, DockPanel, DockPosition, PanelId, TabGroup, DRAG_DWELL_FRAMES};
pub use editable_inspector::{
    component_header, cycle_step, edit_bool, edit_color, edit_f32, edit_f32_opts, edit_vec2,
    wrap_degrees, EditableFieldStyle, EditableInspector, EditResult, FieldEdit, FieldId,
    ColorRowFrame, InspectorFrame, InspectorToggles, WidgetSlot,
};
pub use component_header::{header_actions_zone, header_button_rect, supports_component_ops};
pub use color_editor_popup::{
    color_editor_bounds, color_editor_channel_bounds, color_editor_channel_id, render_color_editor,
};
pub use field_widgets::CycleRow;
pub use inspector_state::{ColorEditorTarget, ComponentMenuRequest, InspectorState};
pub use row_layout::{
    color_block_height, ellipsize, field_row, pair_slots, remove_button_x, scrub_step, PairSlot,
    RowLayout,
};
pub use text_field::{display_string, display_u32, edit_string};
pub use ui_component_editors::{edit_ui_button, edit_ui_label, edit_ui_panel};
pub use editor_input::{
    EditorAction, EditorBinding, EditorInputMapping, EditorInputState, Modifiers,
};
pub use entity_names::entity_display_name;
pub use gizmo::{Corner, Gizmo, GizmoHandle, GizmoInteraction, GizmoMode, GizmoPalette};
pub use hierarchy::{
    normalized_rename, open_from_script_rows, HierarchyClick, HierarchyPanel, HierarchyResponse, NameResolution,
    ScriptRowButton, ScriptRowPress, SelectionRowFills, PRIMARY_ACCENT_WIDTH,
};
pub use clipboard::{
    capture_entity_tree, patch_clipboard_tree, spawn_entity_tree, uncaptured_component_names,
    ClipboardEntity,
    DeleteTreeCommand, SpawnTreeCommand,
};
pub use grid::{render_grid_overlay, GridColors, GridConfig, GridLineKind, GridRenderer, GridSegment};
pub use inspector::{component_value, inspect_component, InspectorStyle};
pub use menu::{action_for_menu_label, open_project_item, Menu, MenuBar, MenuItem, EXTERNAL_TOOLS_LABEL, OPEN_PROJECT_PREFIX};
pub use picking::{EntityPicker, PickResult, PickableEntity, AABB};
pub use play_controls::{PlayControlAction, PlayControls};
pub use play_state::EditorPlayState;
pub use scroll::ScrollState;
pub use selection::Selection;
pub use empty_state::draw_empty_state;
pub use selection_outline::{
    hover_entity_at, outline_segments, render_selection_outline, SelectionOutlineColors,
};
pub use status_bar::{StatusBar, StatusBarStats, STATUS_BAR_HEIGHT};
pub use stored_component::{
    apply_component_menu_action, available_components, capture_all_components,
    categorized_components, component_ref_by_name, default_stored_component,
    edit_all_components, registered_component_type_ids, restore_components,
    validate_component_write, ComponentActionOutcome, ComponentCategory, ComponentKind,
    ComponentRef, StoredComponent,
};
pub use script_editor::{
    instantiate_script_ref, named_entities_by_name, NamedEntityLookup, ScriptCatalogEntry,
};
pub use theme::EditorTheme;
pub use toolbar::{EditorTool, Toolbar};
pub use viewport::SceneViewport;
pub use viewport_input::{ViewportInputConfig, ViewportInputHandler, ViewportInputResult};
pub use view_toggles::{render_group, ViewGroupAction, ViewToggle, ViewToggles, VIEW_GROUP_WIDTH};
pub use game_frame_overlay::{game_frame_rect, render_game_frame_overlay};
pub use overflow_menu::{render_overflow_menu, OverflowPick};
pub use world_lines::{draw_world_line, draw_world_segments};
