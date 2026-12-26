//! Accessibility reporting tests across Conductor, Inspector, Hierarchy, and Dock tabs.

use ecs::{Name, World, WorldHierarchyExt};
use glam::{Vec2, Vec4};
use input::prelude::{InputHandler, MouseButton};
use ui::{AccessibleRole, Rect, UIContext, WidgetId};

use crate::conductor::sidebar::{render_sidebar, SidebarContext};
use crate::conductor::transport::render_transport;
use crate::conductor::{ConductorFocus, ConductorState, SidebarSection};
use crate::song::SongDocument;
use crate::{
    DragDropState, EditableInspector, EditorTheme, FieldId, HierarchyPanel, Selection,
};

const NAPOLITAN: &[u8] = include_bytes!("../../music_midi/fixtures/dansenapolitaine.mid");

fn sample_song() -> SongDocument {
    SongDocument::from_smf(NAPOLITAN, crate::song::default_song_file()).expect("fixture reads")
}

#[test]
fn conductor_transport_reports_focused_control_name_role_disabled_and_readout() {
    let song = sample_song();
    let theme = EditorTheme::default();
    let input = InputHandler::new();
    let mut ui = UIContext::new();
    let mut state = ConductorState::default();
    state.follow(0, Some(&song));
    state.focus = ConductorFocus::Transport;
    state.transport_control = 1; // Play

    ui.begin_frame(&input, Vec2::new(1280.0, 720.0));
    render_transport(&mut ui, &theme, &mut state, Rect::new(0.0, 0.0, 900.0, 32.0), &song, true);
    let control = ui.focused_control().cloned().expect("transport Play reports focus");
    ui.end_frame();

    assert_eq!(control.panel, "Conductor");
    assert_eq!(control.name, "Play");
    assert_eq!(control.role, AccessibleRole::Button);
    assert!(control.disabled, "read-only play session disables transport Play");
    assert!(
        control.state.as_deref().is_some_and(|text| text.contains("Playhead")),
        "transport readout included in state: {:?}",
        control.state
    );
}

#[test]
fn conductor_sidebar_reports_unellipsized_button_and_live_textbox_buffer() {
    let song = sample_song();
    let theme = EditorTheme::default();
    let input = InputHandler::new();
    let mut ui = UIContext::new();
    let mut state = ConductorState::default();
    state.follow(0, Some(&song));
    state.focus = ConductorFocus::Sidebar;
    state.sidebar_section = SidebarSection::Song;
    state.sidebar_control = 0; // Path field

    let context = SidebarContext {
        song: Some(&song),
        read_only: false,
        enter_pressed: false,
        default_path: "music/untitled.mid",
        song_path: Some("music/long_song_title_for_screen_reader_check.mid"),
        preview_audible: false,
        sound_font_present: true,
    };

    // Focus the Path text field and verify live edit text is reported.
    let path_id = crate::conductor::sidebar::path_field_id();
    ui.focus_text_input(path_id, "music/edited.mid");
    ui.begin_frame(&input, Vec2::new(1280.0, 720.0));
    render_sidebar(
        &mut ui,
        &theme,
        &mut state,
        Rect::new(0.0, 32.0, 140.0, 300.0),
        None,
        &context,
    );
    let control = ui.focused_control().cloned().expect("focused path field reported");
    ui.end_frame();

    assert_eq!(control.panel, "Conductor");
    assert_eq!(control.name, "Path");
    assert_eq!(control.role, AccessibleRole::Textbox);
    assert_eq!(control.value.as_deref(), Some("music/edited.mid"));
    assert!(control.state.as_deref().is_some_and(|text| text.contains("editing")));
}

#[test]
fn inspector_reports_component_prefixed_spinbutton_and_invalid_state() {
    let theme = EditorTheme::default();
    let style = theme.editable_field_style();
    let input = InputHandler::new();
    let mut ui = UIContext::new();

    // First field of component 0 is Position (Vec2): subfield 0 is X, subfield 1 is Y.
    let x_id = WidgetId::from(FieldId::new(0, 0, 0));
    ui.focus_text_input(x_id, "not_a_number");

    ui.begin_frame(&input, Vec2::new(800.0, 600.0));
    let mut inspector = EditableInspector::new(&mut ui, &style, 10.0, 10.0).with_width(280.0);
    inspector.header("Transform");
    let _ = inspector.vec2("Position", Vec2::new(10.0, 20.0), -100.0..=100.0);
    // Subsequent unfocused components must NOT rewrite Transform's focused field prefix.
    inspector = inspector.with_component_index(1);
    inspector.header("Sprite");
    let _ = inspector.color("Color", Vec4::new(1.0, 1.0, 1.0, 1.0));
    inspector = inspector.with_component_index(2);
    inspector.header("Collider");
    let _ = inspector.f32("Radius", 16.0, 1.0..=100.0);
    let control = ui.focused_control().cloned().expect("focused Position X reported");
    ui.end_frame();

    assert_eq!(control.panel, "Inspector");
    assert_eq!(control.name, "Transform · Position X");
    assert_eq!(control.role, AccessibleRole::Spinbutton);
    assert_eq!(control.value.as_deref(), Some("not_a_number"));
    assert!(control.invalid, "unparseable float buffer flags invalid");

    // Color channel R reports with component prefix as well.
    let mut ui = UIContext::new();
    let r_id = WidgetId::from(FieldId::new(0, 0, 0));
    ui.focus_text_input(r_id, "0.75");
    ui.begin_frame(&input, Vec2::new(800.0, 600.0));
    let mut inspector = EditableInspector::new(&mut ui, &style, 10.0, 10.0).with_width(280.0);
    inspector.header("Sprite");
    let _ = inspector.color("Color", Vec4::new(0.5, 0.5, 0.5, 1.0));
    let color_control = ui.focused_control().cloned().expect("focused Color R reported");
    ui.end_frame();

    assert_eq!(color_control.name, "Sprite · Color R");
    assert_eq!(color_control.role, AccessibleRole::Spinbutton);
    assert_eq!(color_control.value.as_deref(), Some("0.75"));
    assert!(!color_control.invalid);
}

#[test]
fn hierarchy_reports_treeitem_only_when_holding_keyboard_and_textbox_on_rename() {
    let mut world = World::new();
    let parent = world.create_entity();
    world.add_component(&parent, Name::new("Hero")).ok();
    let child = world.create_entity();
    world.add_component(&child, Name::new("Shield")).ok();
    world.set_parent(child, parent).ok();

    let mut selection = Selection::new();
    selection.select(parent);
    let mut panel = HierarchyPanel::new();
    let mut drag_drop = DragDropState::new();
    let theme = EditorTheme::default();
    let input = InputHandler::new();
    let bounds = Rect::new(0.0, 0.0, 240.0, 300.0);

    // Without keyboard ownership, persistent selection must NOT claim focus.
    let mut ui = UIContext::new();
    ui.begin_frame(&input, Vec2::new(800.0, 600.0));
    panel.render(&mut ui, &world, &mut selection, bounds, &theme, &mut drag_drop);
    assert_eq!(ui.focused_control(), None, "unfocused hierarchy does not impersonate focus");
    ui.end_frame();

    // With keyboard ownership, primary row reports TreeItem with expanded state.
    panel.holds_keyboard = true;
    ui.begin_frame(&input, Vec2::new(800.0, 600.0));
    panel.render(&mut ui, &world, &mut selection, bounds, &theme, &mut drag_drop);
    let tree_item = ui.focused_control().cloned().expect("focused hierarchy row reported");
    ui.end_frame();

    assert_eq!(tree_item.panel, "Hierarchy");
    assert_eq!(tree_item.name, "Hero");
    assert_eq!(tree_item.role, AccessibleRole::TreeItem);
    assert_eq!(tree_item.expanded, Some(true));
    assert_eq!(tree_item.selected, Some(true));

    // Left collapses parent, Right expands, Down steps to child.
    assert!(panel.collapse_or_parent(&world, &mut selection));
    assert!(!panel.is_expanded(parent));
    assert!(panel.expand_or_first_child(&world, &mut selection));
    assert!(panel.is_expanded(parent));
    assert!(panel.step_selection(&mut selection, true));
    assert_eq!(selection.primary(), Some(child));

    // F2 inline rename reports Textbox with live buffer.
    panel.begin_rename(child);
    ui.focus_text_input(HierarchyPanel::rename_widget_id(child).as_str(), "Buckler");
    ui.begin_frame(&input, Vec2::new(800.0, 600.0));
    panel.render(&mut ui, &world, &mut selection, bounds, &theme, &mut drag_drop);
    let rename = ui.focused_control().cloned().expect("rename field reported");
    ui.end_frame();

    assert_eq!(rename.panel, "Hierarchy");
    assert_eq!(rename.name, "Rename Shield");
    assert_eq!(rename.role, AccessibleRole::Textbox);
    assert_eq!(rename.value.as_deref(), Some("Buckler"));
}

#[test]
fn dock_focused_tab_reports_tab_role_and_selected_state() {
    let mut editor = crate::EditorContext::new();
    editor.update_layout(Vec2::new(1000.0, 600.0));
    editor.dock_area.cycle_tab_focus();

    let focused_id = editor.dock_area.focused_tab().expect("a tab is focused");
    let expected_title = editor
        .dock_area
        .get_panel(focused_id)
        .expect("panel exists")
        .title
        .clone();
    let theme = EditorTheme::default();
    let mut ui = UIContext::new();
    let input = InputHandler::new();

    ui.begin_frame(&input, Vec2::new(1000.0, 600.0));
    editor.dock_area.render(&mut ui, &theme);
    let control = ui.focused_control().cloned().expect("focused dock tab reported");
    ui.end_frame();

    assert_eq!(control.panel, "Dock");
    assert_eq!(control.name, expected_title);
    assert_eq!(control.role, AccessibleRole::Tab);
    assert_eq!(control.selected, Some(true));
}

#[test]
fn inspector_checkbox_toggle_queues_polite_status_announcement() {
    let theme = EditorTheme::default();
    let style = theme.editable_field_style();
    let mut ui = UIContext::new();
    let mut input = InputHandler::new();

    // Determine the checkbox hit position by computing its row layout.
    let row = crate::row_layout::field_row(Vec2::new(10.0 + style.indent, 10.0), 10.0, 260.0, &style);
    let center = Vec2::new(
        row.control_x + style.checkbox_size * 0.5,
        row.pos.y + style.row_height * 0.5,
    );

    // Press
    input.mouse_mut().update_position(center.x, center.y);
    input.mouse_mut().handle_button_press(MouseButton::Left);
    ui.begin_frame(&input, Vec2::new(800.0, 600.0));
    let mut inspector = EditableInspector::new(&mut ui, &style, 10.0, 10.0).with_width(260.0);
    let _ = inspector.bool("Visible", false);
    ui.end_frame();
    input.update();

    // Release (click commits toggle)
    input.mouse_mut().handle_button_release(MouseButton::Left);
    ui.begin_frame(&input, Vec2::new(800.0, 600.0));
    let mut inspector = EditableInspector::new(&mut ui, &style, 10.0, 10.0).with_width(260.0);
    let _ = inspector.bool("Visible", false);
    let announcements = ui.status_announcements().to_vec();
    ui.end_frame();

    assert_eq!(announcements.len(), 1);
    assert!(announcements[0].text.contains("Visible checked"));
    assert!(!announcements[0].is_error);
}

#[test]
fn hierarchy_keyboard_navigation_reveals_rows_across_both_viewport_boundaries() {
    let mut world = World::new();
    let mut entities = Vec::new();
    for index in 0..12 {
        let entity = world.create_entity();
        world.add_component(&entity, Name::new(format!("Item {index}"))).ok();
        entities.push(entity);
    }

    let mut selection = Selection::new();
    selection.select(entities[0]);
    let mut panel = HierarchyPanel::new();
    panel.holds_keyboard = true;
    let mut drag_drop = DragDropState::new();
    let theme = EditorTheme::default();
    let input = InputHandler::new();
    // Viewport fits only ~3 rows at a time.
    let bounds = Rect::new(0.0, 0.0, 240.0, 64.0);

    let mut ui = UIContext::new();
    ui.begin_frame(&input, Vec2::new(800.0, 600.0));
    panel.render(&mut ui, &world, &mut selection, bounds, &theme, &mut drag_drop);
    ui.end_frame();

    // Step down past the bottom edge all the way to the last item.
    for index in 1..entities.len() {
        assert!(panel.step_selection(&mut selection, true));
        ui.begin_frame(&input, Vec2::new(800.0, 600.0));
        panel.render(&mut ui, &world, &mut selection, bounds, &theme, &mut drag_drop);
        let control = ui
            .focused_control()
            .cloned()
            .unwrap_or_else(|| panic!("row {index} must be scrolled into view and reported"));
        ui.end_frame();
        assert_eq!(control.name, format!("Item {index}"));
        assert_eq!(control.role, AccessibleRole::TreeItem);
    }
    assert!(panel.scroll.offset() > 0.0, "panel scrolled down to reveal bottom rows");

    // Step back up past the top edge all the way to the first item.
    for index in (0..entities.len() - 1).rev() {
        assert!(panel.step_selection(&mut selection, false));
        ui.begin_frame(&input, Vec2::new(800.0, 600.0));
        panel.render(&mut ui, &world, &mut selection, bounds, &theme, &mut drag_drop);
        let control = ui
            .focused_control()
            .cloned()
            .unwrap_or_else(|| panic!("row {index} must scroll back into view at the top"));
        ui.end_frame();
        assert_eq!(control.name, format!("Item {index}"));
        assert_eq!(control.role, AccessibleRole::TreeItem);
    }
    assert_eq!(panel.scroll.offset(), 0.0, "panel scrolled back to top");
}
