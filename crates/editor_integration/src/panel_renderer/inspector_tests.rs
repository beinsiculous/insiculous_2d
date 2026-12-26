//! The inspector panel's play-session contracts: the add-component button
//! stays and opens nothing while Playing, the heading says live only while
//! the simulation runs, and a scroll offset survives Editing → Play →
//! Editing. The frame and click helpers here serve `color_editor_tests` too.

use super::inspector::{render_inspector, LIVE_MARKER};
use ecs::World;
use editor::{CommandHistory, EditorContext};
use glam::Vec2;
use ui::UIContext;

pub(super) const BOUNDS: common::Rect = common::Rect { x: 0.0, y: 0.0, width: 300.0, height: 600.0 };
pub(super) const WINDOW: Vec2 = Vec2::new(800.0, 600.0);

/// An entity with the components the inspector's rows are built from.
pub(super) fn world_with_selection(editor: &mut EditorContext) -> World {
    let mut world = World::new();
    let entity = world.create_entity();
    world.add_component(&entity, common::Transform2D::new(Vec2::ZERO)).ok();
    world.add_component(&entity, ecs::sprite_components::Sprite::new(0)).ok();
    world.add_component(&entity, physics::components::RigidBody::default()).ok();
    world.add_component(&entity, physics::components::Collider::default()).ok();
    world.add_component(&entity, ecs::ui_components::UiPanel::default()).ok();
    editor.selection.select(entity);
    world
}

/// One inspector frame with the given input state, recording into a
/// history of its own.
pub(super) fn inspector_frame(
    editor: &mut EditorContext,
    world: &mut World,
    input: &input::InputHandler,
) -> UIContext {
    let mut command_history = CommandHistory::new();
    let mut ui = UIContext::new();
    inspector_frame_on(&mut ui, editor, world, input, &mut command_history, |_| {});
    ui
}

/// One inspector frame on a context that persists across frames — a
/// click is a press frame and a release frame, and the widget it
/// activated is remembered in between. `prepare` runs before the frame
/// opens (a test arms a field's focus there).
pub(super) fn inspector_frame_on(
    ui: &mut UIContext,
    editor: &mut EditorContext,
    world: &mut World,
    input: &input::InputHandler,
    command_history: &mut CommandHistory,
    prepare: impl FnOnce(&mut UIContext),
) {
    frame_on(ui, editor, world, input, command_history, FrameShape::default(), prepare);
}

/// The window and panel one test frame runs at, and whether the panel
/// is the dock's narrow-mode overlay (which puts it in a Floating scope
/// of its own).
#[derive(Clone, Copy)]
pub(super) struct FrameShape {
    pub(super) window: Vec2,
    pub(super) bounds: common::Rect,
    pub(super) narrow: bool,
    /// A confirm dialog is up this frame.
    pub(super) dialog_up: bool,
}

impl Default for FrameShape {
    fn default() -> Self {
        Self { window: WINDOW, bounds: BOUNDS, narrow: false, dialog_up: false }
    }
}

/// A window short enough that a popup opened from the sprite's colour
/// row cannot fit below it and has to flip above, over the rows the
/// walk already drew.
pub(super) fn short_shape() -> FrameShape {
    FrameShape {
        window: Vec2::new(WINDOW.x, 360.0),
        bounds: common::Rect::new(BOUNDS.x, BOUNDS.y, BOUNDS.width, 360.0),
        ..FrameShape::default()
    }
}

/// One editor frame in the order `render_panels` runs it: the colour
/// editor's pass first, then the inspector panel.
pub(super) fn frame_on(
    ui: &mut UIContext,
    editor: &mut EditorContext,
    world: &mut World,
    input: &input::InputHandler,
    command_history: &mut CommandHistory,
    shape: FrameShape,
    prepare: impl FnOnce(&mut UIContext),
) {
    prepare(ui);
    ui.begin_frame(input, shape.window);
    super::color_editor::render_color_editor_pass(editor, ui, shape.dialog_up);
    if shape.narrow {
        ui.begin_overlay_in(ui::UiLayer::Floating, shape.bounds);
    }
    render_inspector(editor, ui, world, &|_| None, shape.bounds, command_history);
    if shape.narrow {
        ui.end_overlay();
    }
    ui.end_frame();
}

/// A full click at `point`: the press frame, then the release frame
/// the click fires on.
pub(super) fn click_at(
    ui: &mut UIContext,
    editor: &mut EditorContext,
    world: &mut World,
    input: &mut input::InputHandler,
    history: &mut CommandHistory,
    point: Vec2,
) {
    click_at_in(ui, editor, world, input, history, FrameShape::default(), point);
}

/// [`click_at`] at a given frame shape.
pub(super) fn click_at_in(
    ui: &mut UIContext,
    editor: &mut EditorContext,
    world: &mut World,
    input: &mut input::InputHandler,
    history: &mut CommandHistory,
    shape: FrameShape,
    point: Vec2,
) {
    input.update();
    input.mouse_mut().update_position(point.x, point.y);
    input.mouse_mut().handle_button_press(input::prelude::MouseButton::Left);
    frame_on(ui, editor, world, input, history, shape, |_| {});
    input.update();
    input.mouse_mut().handle_button_release(input::prelude::MouseButton::Left);
    frame_on(ui, editor, world, input, history, shape, |_| {});
}

/// The sprite colour row's swatch: the only rounded rect drawn at the
/// colour-preview size.
pub(super) fn swatch_center(ui: &UIContext) -> Vec2 {
    let size = editor::EditableFieldStyle::default().color_preview_size;
    let bounds = ui
        .draw_list()
        .commands()
        .iter()
        .find_map(|command| match command {
            ui::DrawCommand::Rect { bounds, corner_radius, .. }
                if (bounds.width - size).abs() < 0.01
                    && (bounds.height - size).abs() < 0.01
                    && *corner_radius > 0.0 =>
            {
                Some(*bounds)
            }
            _ => None,
        })
        .expect("the sprite's colour row draws a swatch");
    Vec2::new(bounds.x + bounds.width / 2.0, bounds.y + bounds.height / 2.0)
}

/// Every text this frame drew, with where it drew it.
pub(super) fn drawn_text(ui: &UIContext) -> Vec<(String, Vec2)> {
    ui.draw_list()
        .commands()
        .iter()
        .filter_map(|command| match command {
            ui::DrawCommand::TextPlaceholder { text, position, .. } => {
                Some((text.clone(), *position))
            }
            ui::DrawCommand::Text { data, .. } => Some((data.text.clone(), data.position)),
            _ => None,
        })
        .collect()
}

pub(super) fn position_of(ui: &UIContext, label: &str) -> Option<Vec2> {
    drawn_text(ui)
        .into_iter()
        .find(|(text, _)| text == label)
        .map(|(_, position)| position)
}

pub(crate) fn select_next_autoplay(
    editor: &mut EditorContext,
    world: &mut World,
    history: &mut CommandHistory,
) {
    let mut input = input::InputHandler::new();
    let mut ui = inspector_frame(editor, world, &input);
    let next = position_of(&ui, ">").expect("autoplay selector");
    click_at(&mut ui, editor, world, &mut input, history, next);
}

fn animation_in_inspector(editor: &mut EditorContext, sheet: Option<&str>) -> (World, ecs::EntityId) {
    let mut animation = ecs::SpriteAnimation::new(common::SheetGrid::new(4, 2))
        .with_clip("walk", ecs::sprite_components::AnimationClip::new(vec![0, 5], 10.0));
    animation.sheet = sheet.map(str::to_owned);
    let mut world = World::new();
    let entity = world.create_entity();
    world.add_component(&entity, animation).expect("animation component");
    editor.selection.select(entity);
    (world, entity)
}

#[test]
fn test_animation_inspector_grid_and_autoplay_are_undoable_and_survive_reload() {
    use input::prelude::KeyCode;

    let mut editor = EditorContext::new();
    let (mut world, entity) = animation_in_inspector(&mut editor, None);
    let original_grid = common::SheetGrid::from_cell_size(41, 20, 10, 10);
    world.get_mut::<ecs::SpriteAnimation>(entity).expect("animation").grid = original_grid;
    let mut ui = UIContext::new();
    let mut input = input::InputHandler::new();
    let mut history = CommandHistory::new();
    input.keyboard_mut().handle_key_press(KeyCode::Enter);
    inspector_frame_on(&mut ui, &mut editor, &mut world, &input, &mut history, |ui| {
        ui.focus_text_input(editor::FieldId::new(0, 1, 0), "5");
    });
    let animation = world.get::<ecs::SpriteAnimation>(entity).expect("animation");
    assert_eq!(animation.grid, common::SheetGrid::new(5, 2));

    input.keyboard_mut().handle_key_release(KeyCode::Enter);
    let next = position_of(&ui, ">").expect("autoplay selector");
    click_at(&mut ui, &mut editor, &mut world, &mut input, &mut history, next);
    let animation = world.get::<ecs::SpriteAnimation>(entity).expect("animation");
    assert!(animation.playing);
    assert_eq!(animation.current_clip.as_deref(), Some("walk"));

    let serialized = engine_core::test_support::save_to_ron(&world);
    let (reloaded, scene) = engine_core::test_support::load_ron(&serialized);
    let loaded = reloaded.get::<ecs::SpriteAnimation>(scene.entities[0]).expect("saved animation");
    assert_eq!(loaded.grid, common::SheetGrid::new(5, 2));
    assert!(loaded.playing);
    assert_eq!(loaded.current_clip.as_deref(), Some("walk"));

    assert!(history.undo(&mut world));
    assert!(!world.get::<ecs::SpriteAnimation>(entity).expect("animation").playing);
    assert!(history.undo(&mut world));
    assert_eq!(world.get::<ecs::SpriteAnimation>(entity).expect("animation").grid, original_grid);
}

#[test]
fn test_animation_inspector_rejects_invalid_and_sidecar_owned_grid_edits() {
    use input::prelude::KeyCode;

    for (sheet, columns, expected_warning) in [
        (None, "0", Some("positive whole number")),
        (None, "2", Some("cell 5")),
        (None, "16777217", Some("texture limit")),
        (Some("tile.png"), "9", None),
    ] {
        let mut editor = EditorContext::new();
        let (mut world, entity) = animation_in_inspector(&mut editor, sheet);
        let mut ui = UIContext::new();
        let mut input = input::InputHandler::new();
        let mut history = CommandHistory::new();
        input.keyboard_mut().handle_key_press(KeyCode::Enter);
        inspector_frame_on(&mut ui, &mut editor, &mut world, &input, &mut history, |ui| {
            ui.focus_text_input(editor::FieldId::new(0, 1, 0), columns);
        });
        let animation = world.get::<ecs::SpriteAnimation>(entity).expect("animation");
        assert_eq!(animation.grid, common::SheetGrid::new(4, 2));
        assert!(!history.is_dirty());
        if let Some(warning) = expected_warning {
            assert!(editor.status_bar.message().is_some_and(|message| message.contains(warning)));
            let redraw = inspector_frame(&mut editor, &mut world, &input::InputHandler::new());
            assert!(position_of(&redraw, "4").is_some());
        } else {
            assert!(position_of(&ui, "tile.sheet.ron").is_some(), "{:?}", drawn_text(&ui));
        }
    }
}

#[test]
fn test_animation_inspector_undo_and_redo_keep_the_reloaded_sheet() {
    use ecs::sprite_components::AnimationClip;

    let mut editor = EditorContext::new();
    let (mut world, entity) = animation_in_inspector(&mut editor, Some("sprites/deion.png"));
    let mut history = CommandHistory::new();
    select_next_autoplay(&mut editor, &mut world, &mut history);
    assert_eq!(world.get::<ecs::SpriteAnimation>(entity).expect("animation").autoplay_clip(), Some("walk"));

    let grid = common::SheetGrid::new(6, 2);
    let clips = vec![("walk".into(), AnimationClip::new(vec![9], 5.0))];
    let animation = world.get_mut::<ecs::SpriteAnimation>(entity).expect("animation");
    animation.grid = grid;
    animation.clips = clips.clone();

    assert!(history.undo(&mut world));
    let animation = world.get::<ecs::SpriteAnimation>(entity).expect("animation");
    assert_eq!((animation.grid, &animation.clips), (grid, &clips));
    assert_eq!(animation.autoplay_clip(), None);

    assert!(history.redo(&mut world));
    let animation = world.get::<ecs::SpriteAnimation>(entity).expect("animation");
    assert_eq!((animation.grid, &animation.clips), (grid, &clips));
    assert_eq!(animation.autoplay_clip(), Some("walk"));
}

#[test]
fn test_animation_inspector_leaves_playback_to_the_state_machine() {
    let mut editor = EditorContext::new();
    let (mut world, entity) = animation_in_inspector(&mut editor, None);
    world.add_component(&entity, ecs::ClipStateMachine::single("walk")).expect("state machine");
    ecs::System::update(&mut ecs::ClipStateMachineSystem, &mut world, 0.0);
    let ui = inspector_frame(&mut editor, &mut world, &input::InputHandler::new());
    assert!(position_of(&ui, "State machine").is_some(), "{:?}", drawn_text(&ui));
    assert!(position_of(&ui, ">").is_none(), "the Inspector offers no autoplay cycle");
    assert!(position_of(&ui, "Columns").is_some(), "inline grid remains visible");
}

#[test]
fn test_animation_inspector_cycles_unique_clip_names_in_order() {
    use ecs::sprite_components::AnimationClip;

    let mut editor = EditorContext::new();
    let (mut world, entity) = animation_in_inspector(&mut editor, None);
    let animation = world.get_mut::<ecs::SpriteAnimation>(entity).expect("animation");
    animation.clips.push(("walk".into(), AnimationClip::new(vec![1], 8.0)));
    animation.clips.push(("idle".into(), AnimationClip::new(vec![0], 10.0)));

    let mut input = input::InputHandler::new();
    let mut ui = inspector_frame(&mut editor, &mut world, &input);
    let mut history = CommandHistory::new();
    let next = position_of(&ui, ">").expect("autoplay selector");
    for expected in [Some("walk"), Some("idle"), None] {
        click_at(&mut ui, &mut editor, &mut world, &mut input, &mut history, next);
        assert_eq!(world.get::<ecs::SpriteAnimation>(entity).expect("animation").autoplay_clip(), expected);
    }
}

#[test]
fn test_add_component_keeps_its_row_while_playing_and_a_click_opens_nothing() {
    // The button holds its place so the section is the same height in
    // both states, but it is dead: a component added mid-simulation
    // would mutate the live world outside the history.
    let mut editor = EditorContext::new();
    let mut world = world_with_selection(&mut editor);
    let input = input::InputHandler::new();

    let editing = inspector_frame(&mut editor, &mut world, &input);
    let editing_button = position_of(&editing, "+ Add Component")
        .expect("editing inspector offers + Add Component");

    editor.set_play_state(editor::EditorPlayState::Playing);
    let playing = inspector_frame(&mut editor, &mut world, &input);
    assert_eq!(
        position_of(&playing, "+ Add Component"),
        Some(editing_button),
        "the button stays, in the same place"
    );

    let mut ui = UIContext::new();
    let mut history = CommandHistory::new();
    let mut input = input::InputHandler::new();
    click_at(&mut ui, &mut editor, &mut world, &mut input, &mut history, editing_button);

    assert!(
        !editor.is_add_component_popup_open(),
        "clicking the disabled button while Playing must open nothing"
    );
}

#[test]
fn test_the_heading_says_live_only_while_the_simulation_runs() {
    let mut editor = EditorContext::new();
    let mut world = world_with_selection(&mut editor);
    let input = input::InputHandler::new();

    let carries_marker = |ui: &UIContext| {
        drawn_text(ui).iter().any(|(text, _)| text.ends_with(LIVE_MARKER))
    };

    let editing = inspector_frame(&mut editor, &mut world, &input);
    assert!(!carries_marker(&editing), "an editing heading carries no marker");

    editor.set_play_state(editor::EditorPlayState::Playing);
    let playing = inspector_frame(&mut editor, &mut world, &input);
    assert!(carries_marker(&playing), "the detail line says the values are live");

    editor.set_play_state(editor::EditorPlayState::Paused);
    let paused = inspector_frame(&mut editor, &mut world, &input);
    assert!(!carries_marker(&paused), "a paused session is editable again");
}

#[test]
fn test_a_scroll_offset_near_the_maximum_survives_editing_to_play_and_back() {
    // The rows are the same height in both states, so nothing shortens
    // the content and clamps the offset away underneath the user.
    let mut editor = EditorContext::new();
    let mut world = world_with_selection(&mut editor);
    let input = input::InputHandler::new();

    inspector_frame(&mut editor, &mut world, &input);
    let content_height = editor.inspector_scroll.offset();
    assert_eq!(content_height, 0.0, "the panel opens at the top");
    editor.inspector_scroll.scroll_to(f32::MAX);
    inspector_frame(&mut editor, &mut world, &input);
    let at_maximum = editor.inspector_scroll.offset();
    assert!(at_maximum > 0.0, "the fixture is taller than the panel");

    editor.set_play_state(editor::EditorPlayState::Playing);
    inspector_frame(&mut editor, &mut world, &input);
    assert_eq!(editor.inspector_scroll.offset(), at_maximum, "Play kept the offset");

    editor.set_play_state(editor::EditorPlayState::Editing);
    inspector_frame(&mut editor, &mut world, &input);
    assert_eq!(editor.inspector_scroll.offset(), at_maximum, "Stop kept the offset");
}

#[test]
fn test_inspector_first_row_glyph_tops_stay_inside_content_bounds_at_100_and_200_percent() {
    let bounds = common::Rect::new(0.0, 24.0, 300.0, 600.0);
    let input = input::InputHandler::new();

    for scale in [1.0_f32, 2.0_f32] {
        for has_selection in [false, true] {
            let mut editor = EditorContext::new();
            let mut world = if has_selection { world_with_selection(&mut editor) } else { World::new() };
            let mut ui = UIContext::new();
            let regular = ui.load_font(editor::fonts::EDITOR_FONT_REGULAR).expect("regular loads");
            let bold = ui.load_font(editor::fonts::EDITOR_FONT_BOLD).expect("bold loads");
            ui.set_default_font(regular);
            editor.fonts = editor::fonts::EditorFonts { regular: Some(regular), bold: Some(bold), mono: None };
            ui.set_pixels_per_point(scale);
            ui.begin_frame(&input, WINDOW);
            let mut command_history = CommandHistory::new();
            render_inspector(&mut editor, &mut ui, &mut world, &|_| None, bounds, &mut command_history);
            ui.end_frame();

            let first_text = ui.draw_list().commands().iter().find_map(|command| match command {
                ui::DrawCommand::Text { data, .. } => Some(data),
                _ => None,
            }).expect("first inspector text command");
            assert!(!first_text.glyphs.is_empty());
            for glyph in &first_text.glyphs {
                assert!(first_text.position.y + glyph.y >= bounds.y * scale, "glyph top clipped at {scale}");
            }
        }
    }
}

/// A jaw of two arms: one is bent, a third is added and taken away, all undone a step at a time,
/// and the shape that stands is the one a saved scene brings back.
#[test]
fn test_a_compounds_arm_is_edited_undone_and_reloaded() {
    use input::prelude::KeyCode;
    use physics::components::{Collider, ColliderShape};

    let arm = |x: f32| ColliderShape::capsule(Vec2::ZERO, Vec2::new(x, 20.0), 4.0);
    let jaw = |far_ends: &[f32]| ColliderShape::compound(far_ends.iter().copied().map(arm).collect());
    let mut editor = EditorContext::new();
    let mut world = World::new();
    let entity = world.create_entity();
    world.add_component(&entity, Collider::new(jaw(&[-30.0, 30.0]))).expect("a fresh entity");
    editor.selection.select(entity);
    let shape = |world: &World| world.get::<Collider>(entity).expect("the collider").shape.clone();
    let mut ui = UIContext::new();
    let mut input = input::InputHandler::new();
    let mut history = CommandHistory::new();

    input.keyboard_mut().handle_key_press(KeyCode::Enter);
    inspector_frame_on(&mut ui, &mut editor, &mut world, &input, &mut history, |ui| {
        // The second part's far end, by its place in the list.
        ui.focus_text_input(editor::FieldId::new(2_000, 2, 0), "45");
    });
    input.keyboard_mut().handle_key_release(KeyCode::Enter);
    assert_eq!(shape(&world), jaw(&[-30.0, 45.0]));

    let (reloaded, scene) = engine_core::test_support::load_ron(&engine_core::test_support::save_to_ron(&world));
    let loaded = reloaded.get::<Collider>(scene.entities[0]).expect("the saved collider");
    assert_eq!(loaded.shape, jaw(&[-30.0, 45.0]));

    for _ in 0..2 {
        inspector_frame_on(&mut ui, &mut editor, &mut world, &input, &mut history, |_| {});
        let add = position_of(&ui, "+ Add Part").expect("the add button");
        click_at(&mut ui, &mut editor, &mut world, &mut input, &mut history, add);
    }
    let parts = |world: &World| match shape(world) {
        ColliderShape::Compound(parts) => parts.len(),
        _ => 0,
    };
    assert_eq!(parts(&world), 4);
    assert!(history.undo(&mut world));
    assert_eq!(parts(&world), 3, "each click is a step of its own");
    assert!(history.undo(&mut world) && history.undo(&mut world));
    assert_eq!(shape(&world), jaw(&[-30.0, 30.0]));
    assert!(history.redo(&mut world));
    assert_eq!(shape(&world), jaw(&[-30.0, 45.0]));
}

#[test]
fn test_component_reset_and_menu_actions_work_while_paused_and_refuse_while_playing() {
    let mut editor = EditorContext::new();
    let mut world = World::new();
    let entity = world.create_entity();
    world
        .add_component(&entity, common::Transform2D::new(Vec2::new(0.0, -25.0)))
        .expect("transform component");
    editor.selection.select(entity);

    let mut ui = UIContext::new();
    let mut input = input::InputHandler::new();
    let mut history = CommandHistory::new();

    // Playing: header action buttons are omitted and queued actions are refused.
    editor.set_play_state(editor::EditorPlayState::Playing);
    inspector_frame_on(&mut ui, &mut editor, &mut world, &input, &mut history, |_| {});
    assert!(
        position_of(&ui, "\u{21ba}").is_none(),
        "reset button must not render while Playing"
    );
    editor
        .inspector_state
        .queue_component_action(editor::context_menu::ComponentMenuAction {
            entity,
            component: "Transform2D".to_string(),
            kind: editor::context_menu::ComponentMenuKind::Reset,
        });
    inspector_frame_on(&mut ui, &mut editor, &mut world, &input, &mut history, |_| {});
    assert_eq!(
        world.get::<common::Transform2D>(entity).map(|transform| transform.position),
        Some(Vec2::new(0.0, -25.0))
    );
    assert!(!history.can_undo());
    assert!(editor.status_bar.is_showing_error());
    assert_eq!(
        editor.status_bar.message(),
        Some("Pause or stop Play before changing components")
    );

    // Paused: both the header reset button and context-menu action succeed on the session stack.
    editor.set_play_state(editor::EditorPlayState::Paused);
    history.begin_session();
    inspector_frame_on(&mut ui, &mut editor, &mut world, &input, &mut history, |_| {});
    let reset_button = position_of(&ui, "\u{21ba}").expect("reset button draws while Paused");
    click_at(&mut ui, &mut editor, &mut world, &mut input, &mut history, reset_button);
    assert_eq!(
        world.get::<common::Transform2D>(entity).map(|transform| transform.position),
        Some(Vec2::ZERO)
    );
    assert!(history.undo(&mut world));
    assert_eq!(
        world.get::<common::Transform2D>(entity).map(|transform| transform.position),
        Some(Vec2::new(0.0, -25.0))
    );

    editor
        .inspector_state
        .queue_component_action(editor::context_menu::ComponentMenuAction {
            entity,
            component: "Transform2D".to_string(),
            kind: editor::context_menu::ComponentMenuKind::Reset,
        });
    inspector_frame_on(&mut ui, &mut editor, &mut world, &input, &mut history, |_| {});
    assert_eq!(
        world.get::<common::Transform2D>(entity).map(|transform| transform.position),
        Some(Vec2::ZERO)
    );
    assert_eq!(history.session_entry_count(), 1);
    let dropped = history.rebase_session_entries(&mut world, |target| {
        target
            .get_mut::<common::Transform2D>(entity)
            .expect("authored transform")
            .position = Vec2::new(88.0, 12.0);
    });
    assert_eq!(dropped, 0);
    assert_eq!(
        world.get::<common::Transform2D>(entity).map(|transform| transform.position),
        Some(Vec2::ZERO)
    );
}
