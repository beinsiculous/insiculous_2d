//! The wrapper's own frame contracts: engine time is frozen outside Play,
//! the OS title is published once per change, and `render` derives the GPU
//! camera and the scene-view scissor from the editor dock.

use ecs::World;
use editor::PlayControlAction;
use glam::Vec2;

use super::test_support::editor_game;
use super::test_support::press_play;

#[test]
fn test_time_scale_is_frozen_while_not_playing() {
    let mut editor = editor_game();
    let mut world = World::new();

    // Editing: engine-side time stops dead.
    assert_eq!(editor.editor_time_scale(1.0), 0.0);
    assert_eq!(editor.editor_time_scale(1.0), 0.0);

    // Play hands the game back the value it was running at.
    press_play(&mut editor, &mut world);
    assert_eq!(editor.editor_time_scale(0.0), 1.0);
    // From then on the game owns it — a game that pauses itself stays paused.
    assert_eq!(editor.editor_time_scale(0.0), 0.0);
    assert_eq!(editor.editor_time_scale(0.5), 0.5);

    // Paused counts as not playing: frozen again, and the game's 0.5 is held.
    editor.handle_play_action(PlayControlAction::Pause, &mut world);
    assert_eq!(editor.editor_time_scale(0.5), 0.0);
    press_play(&mut editor, &mut world);
    assert_eq!(editor.editor_time_scale(0.0), 0.5);
}

#[test]
fn test_particles_and_animations_do_not_advance_while_editing() {
    use ecs::sprite_components::{AnimationClip, Sprite, SpriteAnimation};
    use engine_core::particles::{ParticleConfig, ParticleEmitter, ParticleManager, ParticleSystem};

    let mut editor = editor_game();
    let mut world = World::new();
    let mut particles = ParticleManager::with_capacity(64);

    let emitter_entity = world.create_entity();
    world.add_component(&emitter_entity, common::Transform2D::new(Vec2::ZERO)).ok();
    world
        .add_component(&emitter_entity, ParticleEmitter::new(30.0, ParticleConfig::default()))
        .ok();

    let animated = world.create_entity();
    world.add_component(&animated, Sprite::new(0)).ok();
    let mut animation = SpriteAnimation::new(common::SheetGrid::new(4, 1))
        .with_clip("walk", AnimationClip::new(vec![0, 1, 2], 10.0));
    assert!(animation.play("walk"));
    world.add_component(&animated, animation).ok();

    // One second of frames, exactly as the engine's frame tail runs them.
    let step_frames = |world: &mut World, particles: &mut ParticleManager, scale: f32| {
        for _ in 0..10 {
            let dt = 0.1 * scale;
            ParticleSystem::update(world, particles, dt);
            ecs::System::update(&mut ecs::SpriteAnimationSystem, world, dt);
        }
    };

    let editing_scale = editor.editor_time_scale(1.0);
    step_frames(&mut world, &mut particles, editing_scale);
    assert_eq!(particles.alive_count(), 0, "particles must not emit while editing");
    assert_eq!(
        world.get::<SpriteAnimation>(animated).map(|a| a.current_frame),
        Some(0),
        "animations must not advance while editing"
    );
    assert_eq!(
        world.get::<Sprite>(animated).map(|s| s.tex_region),
        Some([0.0, 0.0, 0.25, 1.0])
    );

    // Play: the same frames now move both.
    press_play(&mut editor, &mut world);
    let playing_scale = editor.editor_time_scale(1.0);
    step_frames(&mut world, &mut particles, playing_scale);
    assert!(particles.alive_count() > 0, "particles emit once Playing");
    assert_eq!(
        world.get::<SpriteAnimation>(animated).map(|a| a.current_frame),
        Some(1),
        "10 frame steps over a looping 3-frame clip land on frame 1"
    );
}

#[test]
fn test_pending_title_update_only_on_change() {
    // set_title is a window-system round-trip — the editor must publish the
    // title once per change, not once per frame.
    let mut editor = editor_game();

    let first = editor.pending_title_update();
    assert_eq!(first.as_deref(), Some("Untitled - Insiculous Editor"));
    assert_eq!(editor.pending_title_update(), None, "unchanged title is not re-published");

    let mut world = World::new();
    let entity = world.spawn().id();
    editor.command_history.push_already_executed(
        Box::new(editor::commands::CreateEntityCommand::already_created(&world, entity)),
    );
    editor.sync_dirty_mirror();
    let dirty = editor.pending_title_update();
    assert_eq!(dirty.as_deref(), Some("Untitled* - Insiculous Editor"));
    assert_eq!(editor.pending_title_update(), None);
}

/// Run `Game::render` against a headless render context and return the
/// camera and scissor it wrote.
pub(super) fn render_with<G: engine_core::Game>(editor_game: &mut super::EditorGame<G>, window_size: Vec2)
    -> (common::Camera, Option<common::Rect>) {
    let world = World::new();
    let mut sprites = renderer::sprite::SpriteBatcher::new();
    let mut camera = common::Camera::default();
    let glyph_textures = std::collections::HashMap::new();
    let mut viewport_scissor = None;
    let mut ctx = engine_core::contexts::RenderContext {
        world: &world,
        sprites: &mut sprites,
        camera: &mut camera,
        window_size,
        ui_commands: &[],
        glyph_textures: &glyph_textures,
        viewport_scissor: &mut viewport_scissor,
    };
    engine_core::Game::render(editor_game, &mut ctx);
    (camera, viewport_scissor)
}

#[test]
fn test_render_derives_the_gpu_camera_and_scissor_from_the_dock() {
    // The viewport is the single source of truth for the view: the GPU
    // camera must come from it every frame so sprites land where the
    // overlay (gizmo/picking/grid) expects them, and the game-world passes
    // are bounded to the scene panel.
    let mut editor_game = editor_game();
    let window_size = Vec2::new(1600.0, 900.0);
    editor_game.editor.update_layout(window_size);
    editor_game.editor.viewport.set_camera_position(Vec2::new(120.0, -40.0));
    editor_game.editor.viewport.set_camera_zoom(2.0);

    let (camera, scissor) = render_with(&mut editor_game, window_size);

    let expected = editor_game.editor.viewport.to_window_render_camera(window_size, 1.0);
    assert_eq!(camera, expected);
    assert_eq!(camera.zoom, 2.0);
    assert_eq!(camera.viewport_size, window_size);
    let viewport = editor_game.editor.scene_view_bounds().expect("scene view visible by default");
    assert!(viewport.width > 0.0 && viewport.height > 0.0);
    assert_eq!(scissor, Some(viewport), "the scissor is the DOCK's viewport");

    // The game world stops at the toolbar strip: the scissor starts where the
    // strip ends, or sprites would paint over the play controls.
    let strip = editor_game.editor.toolbar_strip_bounds().expect("the strip exists with the panel");
    assert_eq!(viewport.y, strip.bottom());
    assert_eq!(strip.height, editor::layout::TOOLBAR_STRIP_HEIGHT);
    assert!(!viewport.contains(strip.center()), "the scissor must not reach into the strip");
}

#[test]
fn test_render_writes_zero_scissor_when_scene_panel_hidden() {
    // A hidden/collapsed scene panel means NO game world should draw —
    // a zero-size scissor, never None (which would mean full-window).
    let mut editor_game = editor_game();
    editor_game.editor.dock_area.set_panel_visible(editor::PanelId::SCENE_VIEW, false);

    let (_, scissor) = render_with(&mut editor_game, Vec2::new(1600.0, 900.0));

    let rect = scissor.expect("editor always writes a scissor");
    assert_eq!((rect.width, rect.height), (0.0, 0.0));
}

#[test]
fn test_preferences_start_from_defaults_when_the_slot_is_absent_or_corrupt() -> std::io::Result<()> {
    let dir = tempfile::tempdir()?;
    let mut editor = editor_game();

    // First run: no slot at all. Whatever the session held is replaced by defaults.
    editor.editor.set_camera_zoom(2.5);
    editor.load_preferences_from(&dir.path().join("absent.json"));
    assert_eq!(editor.editor.camera_zoom(), 1.0, "an absent slot is a first run");

    // A corrupt slot never blocks startup and leaks no partial values.
    let corrupt = dir.path().join("corrupt.json");
    std::fs::write(&corrupt, r#"{"camera_position": [100.0, 200.0], "camera_zo"#)?;
    editor.editor.set_camera_zoom(2.5);
    editor.load_preferences_from(&corrupt);
    assert_eq!(editor.editor.camera_zoom(), 1.0);
    assert_eq!(editor.editor.camera_offset(), Vec2::ZERO, "no partial values leak from a corrupt file");
    Ok(())
}

#[test]
fn test_register_scripts_forwards_to_inner_game() {
    struct CustomGame;
    impl engine_core::Game for CustomGame {
        fn update(&mut self, _ctx: &mut engine_core::contexts::GameContext) {}
        fn register_scripts(&mut self, registry: &mut engine_core::scripting::ScriptRegistry) {
            registry.register(engine_core::scripting::ScriptDescriptor {
                id: "custom::behavior",
                display_name: "Custom Behavior",
                category: "Test",
                params: &[],
                make: || Box::new(engine_core::scripting::builtin::rotate::RotateBehavior),
            });
        }
    }

    let mut editor = super::EditorGame::new(CustomGame);
    let mut registry = engine_core::scripting::ScriptRegistry::new();
    engine_core::Game::register_scripts(&mut editor, &mut registry);
    assert!(registry.get("custom::behavior").is_some(), "register_scripts must forward to inner game");
}

#[test]
fn test_lie_detector_fires_once_at_frame_60_and_stays_silent_when_runner_ran() {
    let mut editor = editor_game();
    let mut world = World::new();
    let entity = world.create_entity();
    world.add_component(&entity, ecs::script::Scripts(vec![ecs::script::ScriptRef::new("patrol")])).unwrap();

    press_play(&mut editor, &mut world);

    let idle_scripts = engine_core::scripting::ScriptRunner::new();
    // Advance 59 frames: no lie detector error yet
    for _ in 0..59 {
        editor.track_script_status(&world, &idle_scripts);
    }
    assert_ne!(
        editor.editor.status_bar.message(),
        Some("scripts attached but the game never ran the script runner")
    );

    // Frame 60: lie detector fires!
    editor.track_script_status(&world, &idle_scripts);
    assert_eq!(
        editor.editor.status_bar.message(),
        Some("scripts attached but the game never ran the script runner")
    );

    // Test case 2: when runner ran, lie detector stays silent
    let mut editor2 = editor_game();
    let mut active_scripts = engine_core::scripting::ScriptRunner::new();
    let input = input::InputHandler::new();
    let players = input::InputSettings::default_two_player();
    editor2.handle_play_action(PlayControlAction::Play, &mut world);
    for _ in 0..60 {
        active_scripts.early_update(&mut world, &input, &players, 0.016, None);
        active_scripts.update(&mut world, &input, &players, 0.016, &[], None);
        editor2.track_script_status(&world, &active_scripts);
    }
    assert_ne!(
        editor2.editor.status_bar.message(),
        Some("scripts attached but the game never ran the script runner"),
        "lie detector must stay silent when runner ran"
    );
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ProbeFrame {
    action1_just_activated: bool,
    action1_active: bool,
    move_up_active: bool,
    ui_mouse_just_pressed: bool,
    right_just_pressed: bool,
}

#[derive(Default)]
struct ActionProbeGame {
    frames: Vec<ProbeFrame>,
    widget_bounds: Option<ui::Rect>,
    widget_clicks: usize,
}

impl engine_core::Game for ActionProbeGame {
    fn update(&mut self, ctx: &mut engine_core::contexts::GameContext) {
        if self.widget_bounds.is_some_and(|bounds| ctx.ui.button("game_widget", "Hold", bounds)) {
            self.widget_clicks += 1;
        }
        self.frames.push(ProbeFrame {
            action1_just_activated: ctx.players.just_activated(
                input::PlayerId::P1,
                input::GameAction::Action1,
                ctx.input,
            ),
            action1_active: ctx.players.is_active(
                input::PlayerId::P1,
                input::GameAction::Action1,
                ctx.input,
            ),
            move_up_active: ctx.players.is_active(
                input::PlayerId::P1,
                input::GameAction::MoveUp,
                ctx.input,
            ),
            ui_mouse_just_pressed: ctx.ui.mouse_just_pressed(),
            right_just_pressed: ctx
                .input
                .is_mouse_button_just_pressed(input::prelude::MouseButton::Right),
        });
    }
}

fn playing_probe_harness() -> engine_core::test_support::GameHarness<super::EditorGame<ActionProbeGame>> {
    static PROBE_SLOT_COUNTER: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    let slot_id = PROBE_SLOT_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut editor = super::EditorGame::new(ActionProbeGame::default());
    editor.prefs_slot = std::env::temp_dir()
        .join(format!("insiculous_probe_prefs_{}_{slot_id}.json", std::process::id()));

    let mut harness = engine_core::test_support::GameHarness::new(
        editor,
        engine_core::GameConfig { width: 1600, height: 1000, ..Default::default() },
    );
    harness.step(1.0 / 60.0, &[]);
    harness.context(|editor, context| super::test_support::press_play(editor, context.world));
    harness.step(1.0 / 60.0, &[]);
    harness.game_mut().inner.frames.clear();
    harness
}

fn stop_button_center(editor: &super::EditorGame<ActionProbeGame>) -> Vec2 {
    let controls = &editor.editor.play_controls;
    let chrome = controls.chrome_bounds(editor::EditorPlayState::Playing);
    Vec2::new(
        controls.position.x + controls.content_width(editor::EditorPlayState::Playing) * 0.5,
        chrome.y + chrome.height * 0.5,
    ) * editor.resolved_ui_scale
}

#[test]
fn test_toolbar_stop_press_while_playing_never_reaches_game_action_and_release_stops() {
    use input::{InputEvent, prelude::{KeyCode, MouseButton}};

    let mut harness = playing_probe_harness();
    let stop_pos = stop_button_center(harness.game());

    harness.step(
        1.0 / 60.0,
        &[
            InputEvent::MouseMoved(stop_pos.x, stop_pos.y),
            InputEvent::MouseButtonPressed(MouseButton::Left),
            InputEvent::KeyPressed(KeyCode::KeyW),
        ],
    );
    assert_eq!(
        harness.game().inner.frames.last().copied(),
        Some(ProbeFrame {
            action1_just_activated: false,
            action1_active: false,
            move_up_active: true,
            ui_mouse_just_pressed: false,
            right_just_pressed: false,
        }),
        "toolbar press must mask both Action1 and UIContext mouse state, while keyboard MoveUp still reaches the game"
    );

    harness.step(
        1.0 / 60.0,
        &[
            InputEvent::MouseButtonReleased(MouseButton::Left),
            InputEvent::KeyReleased(KeyCode::KeyW),
        ],
    );
    assert!(
        harness.game().editor.is_editing(),
        "releasing on Stop returns the editor to Editing"
    );
    assert!(
        harness
            .game()
            .inner
            .frames
            .iter()
            .all(|frame| !frame.action1_just_activated && !frame.ui_mouse_just_pressed),
        "neither Action1 nor UIContext mouse press may fire during the toolbar Stop click"
    );
}

#[test]
fn test_chrome_mouse_gesture_stays_masked_when_dragged_into_scene_view_until_release() {
    use input::{InputEvent, prelude::MouseButton};

    let mut harness = playing_probe_harness();
    let stop_pos = stop_button_center(harness.game());
    let scene_center = harness
        .game()
        .editor
        .scene_view_bounds()
        .expect("scene view bounds exist")
        .center()
        * harness.game().resolved_ui_scale;

    harness.step(
        1.0 / 60.0,
        &[
            InputEvent::MouseMoved(stop_pos.x, stop_pos.y),
            InputEvent::MouseButtonPressed(MouseButton::Left),
        ],
    );
    assert!(!harness.game().inner.frames.last().unwrap().action1_active);

    // Dragging the held button from chrome into the scene view remains masked.
    harness.step(1.0 / 60.0, &[InputEvent::MouseMoved(scene_center.x, scene_center.y)]);
    assert!(!harness.game().inner.frames.last().unwrap().action1_active);

    // Releasing inside the scene view completes the chrome gesture without leaking Action1.
    harness.step(1.0 / 60.0, &[InputEvent::MouseButtonReleased(MouseButton::Left)]);
    assert!(!harness.game().inner.frames.last().unwrap().action1_active);

    // A fresh press inside the scene view reaches the game normally.
    harness.step(1.0 / 60.0, &[InputEvent::MouseButtonPressed(MouseButton::Left)]);
    let fresh = harness.game().inner.frames.last().copied().unwrap();
    assert!(fresh.action1_just_activated && fresh.action1_active && fresh.ui_mouse_just_pressed);
}

#[test]
fn test_active_game_widget_does_not_mask_second_mouse_button_press() {
    use input::{InputEvent, prelude::MouseButton};

    let mut harness = playing_probe_harness();
    let scene_bounds = harness
        .game()
        .editor
        .scene_view_bounds()
        .expect("scene view bounds exist");
    let center = scene_bounds.center() * harness.game().resolved_ui_scale;
    harness.game_mut().inner.widget_bounds = Some(ui::Rect::new(
        center.x - 40.0,
        center.y - 15.0,
        80.0,
        30.0,
    ));

    // Hold Left on the game's immediate-mode widget inside the scene view so `ui.wants_mouse()` is true.
    harness.step(
        1.0 / 60.0,
        &[
            InputEvent::MouseMoved(center.x, center.y),
            InputEvent::MouseButtonPressed(MouseButton::Left),
        ],
    );
    assert!(harness.game().inner.frames.last().unwrap().action1_active);

    // Pressing a second mouse button while the game widget is active must not be masked as chrome.
    harness.step(1.0 / 60.0, &[InputEvent::MouseButtonPressed(MouseButton::Right)]);
    let second_button = harness.game().inner.frames.last().copied().unwrap();
    assert!(
        second_button.right_just_pressed && second_button.action1_active,
        "a game-owned active widget must not mask subsequent mouse buttons"
    );
}

#[test]
fn test_display_scale_change_cancels_editor_pan_without_canceling_the_games_click() {
    use input::{InputEvent, prelude::MouseButton};

    let mut harness = playing_probe_harness();
    let point = harness.game().editor.scene_view_bounds().expect("scene view").center();
    harness.game_mut().inner.widget_bounds = Some(ui::Rect::new(
        point.x - 40.0, point.y - 15.0, 80.0, 30.0,
    ));
    let frame_seconds = 1.0 / 60.0;
    harness.step(frame_seconds, &[
        InputEvent::MouseMoved(point.x, point.y),
        InputEvent::MouseButtonPressed(MouseButton::Middle),
    ]);
    assert!(harness.game().editor.viewport_input.is_panning());
    harness.step(frame_seconds, &[InputEvent::MouseButtonPressed(MouseButton::Left)]);
    assert!(harness.game().inner.frames.last().unwrap().action1_active);

    harness.set_display_scale(1.05);
    harness.step(frame_seconds, &[]);
    assert!(!harness.game().editor.viewport_input.is_panning());
    assert!(harness.game().inner.frames.last().unwrap().action1_active);

    harness.step(frame_seconds, &[InputEvent::MouseButtonReleased(MouseButton::Left)]);
    assert_eq!(harness.game().inner.widget_clicks, 1);
    assert!(!harness.game().editor.viewport_input.is_panning());
}

#[test]
fn test_chrome_press_held_across_play_transition_stays_masked_until_release() {
    use input::{InputEvent, prelude::MouseButton};

    static TRANSITION_SLOT_COUNTER: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    let slot_id = TRANSITION_SLOT_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut editor = super::EditorGame::new(ActionProbeGame::default());
    editor.prefs_slot = std::env::temp_dir()
        .join(format!("insiculous_transition_prefs_{}_{slot_id}.json", std::process::id()));

    let mut harness = engine_core::test_support::GameHarness::new(
        editor,
        engine_core::GameConfig { width: 1600, height: 1000, ..Default::default() },
    );
    harness.step(1.0 / 60.0, &[]);

    // Press and hold Left on chrome (outside the scene view) while Editing.
    let chrome_point = Vec2::new(12.0, 12.0) * harness.game().resolved_ui_scale;
    let scene_center = harness
        .game()
        .editor
        .scene_view_bounds()
        .expect("scene view bounds exist")
        .center()
        * harness.game().resolved_ui_scale;
    harness.step(
        1.0 / 60.0,
        &[
            InputEvent::MouseMoved(chrome_point.x, chrome_point.y),
            InputEvent::MouseButtonPressed(MouseButton::Left),
        ],
    );

    // Transition to Playing while Left remains held.
    harness.context(|editor, context| super::test_support::press_play(editor, context.world));
    harness.step(1.0 / 60.0, &[]);
    let held_frame = harness.game().inner.frames.last().copied().unwrap();
    assert!(
        !held_frame.action1_active && !held_frame.ui_mouse_just_pressed,
        "a chrome press held across Play must remain masked"
    );

    // Release over the scene view, then confirm a fresh press reaches the game.
    harness.step(
        1.0 / 60.0,
        &[
            InputEvent::MouseMoved(scene_center.x, scene_center.y),
            InputEvent::MouseButtonReleased(MouseButton::Left),
        ],
    );
    assert!(!harness.game().inner.frames.last().unwrap().action1_active);

    harness.step(1.0 / 60.0, &[InputEvent::MouseButtonPressed(MouseButton::Left)]);
    let fresh = harness.game().inner.frames.last().copied().unwrap();
    assert!(fresh.action1_just_activated && fresh.action1_active);
}
