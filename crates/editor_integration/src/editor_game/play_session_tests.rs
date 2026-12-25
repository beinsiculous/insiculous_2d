//! The play session: Play captures ONE snapshot, Stop restores the authored
//! world, and everything that would corrupt that contract is refused or
//! reported — saves and scene replacement mid-simulation, uncapturable
//! components, a stale propagation baseline, and the resources the session
//! toggles (`UiElementsHidden`, `GridBackdropReset`).

use ecs::World;
use editor::PlayControlAction;
use engine_core::test_support::test_texture_path;
use glam::Vec2;

use super::test_support::{dirty_editor, editor_game, position, spawn_at};
use super::test_support::press_play;

#[test]
fn a_new_play_session_is_signaled_once_after_each_snapshot_and_never_on_resume() {
    use engine_core::prelude::{Game, GameConfig, GameContext};
    use engine_core::test_support::GameHarness;

    #[derive(Default)]
    struct Sessions(Vec<bool>);
    impl Game for Sessions {
        fn update(&mut self, ctx: &mut GameContext) {
            self.0.push(ctx.play_started());
        }
    }

    const FRAME: f32 = 1. / 60.;
    let mut editor = super::EditorGame::new(Sessions::default());
    editor.prefs_slot = editor_game().prefs_slot;
    let mut run = GameHarness::new(editor, GameConfig::default());
    run.step(FRAME, &[]);
    for _ in 0..2 {
        run.context(|editor, ctx| press_play(editor, ctx.world));
        run.steps(2, FRAME);
        run.context(|editor, ctx| editor.handle_play_action(PlayControlAction::Pause, ctx.world));
        run.step(FRAME, &[]);
        run.context(|editor, ctx| press_play(editor, ctx.world));
        run.step(FRAME, &[]);
        run.context(|editor, ctx| assert!(editor.handle_play_action(PlayControlAction::Stop, ctx.world)));
        run.step(FRAME, &[]);
    }
    assert_eq!(run.game().inner.0, [true, false, false, true, false, false]);
}

/// A script drag armed before Play must not survive the transition: the
/// asset browser refuses to arm one while Playing and the viewport refuses
/// drops, so a drag straddling the Play keypress was the one path onto a
/// PLAYING world. A drop while Paused is a paused edit like any inspector
/// edit — accepted, and offered to the Keep/Discard dialog at Stop like
/// every other paused edit, the standing rule this test does not touch.
#[test]
fn test_play_cancels_an_in_flight_asset_drag() {
    let mut editor = editor_game();
    let mut world = World::new();
    editor
        .editor
        .drag_drop
        .arm(editor::DragPayload::Script { path: "scripts/mover.rhai".into() }, Vec2::ZERO);
    editor.editor.drag_drop.begin_frame(Vec2::new(20.0, 20.0), true, false);
    assert!(editor.editor.drag_drop.dragging_payload().is_some(), "the drag is in flight before Play");

    press_play(&mut editor, &mut world);
    editor.editor.drag_drop.begin_frame(Vec2::new(30.0, 30.0), false, true);
    assert!(editor.editor.drag_drop.dragging_payload().is_none(), "Play cancels the drag");
    assert!(
        editor
            .editor
            .drag_drop
            .take_drop_in(common::Rect::new(0.0, 0.0, 1000.0, 1000.0))
            .is_none(),
        "no drop is consumable after Play"
    );
}

#[test]
fn test_play_pause_resume_stop_cycle_captures_one_snapshot() {
    let mut editor = editor_game();
    let mut world = World::new();
    spawn_at(&mut world, Vec2::ZERO);

    press_play(&mut editor, &mut world);
    assert!(editor.editor.is_playing());
    assert!(editor.world_snapshot.is_some(), "Play captures the snapshot");

    editor.handle_play_action(PlayControlAction::Pause, &mut world);
    assert!(editor.editor.is_paused());

    press_play(&mut editor, &mut world);
    assert!(editor.editor.is_playing());

    let stopped = editor.handle_play_action(PlayControlAction::Stop, &mut world);
    assert!(stopped, "Stop reports the restore so the game hears on_play_stopped");
    assert!(editor.editor.is_editing());
    assert!(editor.world_snapshot.is_none(), "the snapshot is consumed by Stop");
}

#[test]
fn test_stop_restores_the_authored_world_and_resume_never_recaptures() {
    let mut editor = editor_game();
    let mut world = World::new();
    let entity = spawn_at(&mut world, Vec2::new(10.0, 20.0));

    press_play(&mut editor, &mut world);

    // Mutate mid-simulation, pause, resume, mutate again, stop.
    if let Some(t) = world.get_mut::<common::Transform2D>(entity) {
        t.position = Vec2::new(500.0, 500.0);
    }
    editor.handle_play_action(PlayControlAction::Pause, &mut world);
    press_play(&mut editor, &mut world); // resume
    if let Some(t) = world.get_mut::<common::Transform2D>(entity) {
        t.position = Vec2::new(999.0, 999.0);
    }
    editor.handle_play_action(PlayControlAction::Stop, &mut world);

    // A resume that re-captured would restore the paused mid-simulation
    // state; Stop must return to the ORIGINAL authored state.
    assert_eq!(position(&world, entity), Vec2::new(10.0, 20.0));
}

#[test]
fn test_stop_resets_the_transform_propagation_baseline() {
    // The editor owns no hierarchy system: the frame tail's consumes the
    // marker (the ecs crate pins what it does), so Stop's half is filing it.
    let mut editor = editor_game();
    let mut world = World::new();
    let entity = spawn_at(&mut world, Vec2::new(10.0, 20.0));

    press_play(&mut editor, &mut world);
    assert!(
        !world.has_resource::<ecs::TransformHierarchyReset>(),
        "Play keeps the world, so it keeps the baselines"
    );
    if let Some(transform) = world.get_mut::<common::Transform2D>(entity) {
        transform.position = Vec2::new(999.0, 999.0);
    }
    editor.handle_play_action(PlayControlAction::Stop, &mut world);

    assert!(
        world.has_resource::<ecs::TransformHierarchyReset>(),
        "the restore wholesale-replaced the world, so Stop files the reset"
    );
}

#[test]
fn test_save_is_refused_mid_session_and_allowed_after_stop() -> std::io::Result<()> {
    // The Ctrl+S path is unreachable while Playing but ran while Paused —
    // the paused world is equally mid-simulation and must not overwrite the
    // authored scene.
    let dir = tempfile::tempdir()?;
    for (label, pause) in [("Playing", false), ("Paused", true)] {
        let mut world = World::new();
        let mut editor = dirty_editor(&mut world);
        press_play(&mut editor, &mut world);
        if pause {
            editor.handle_play_action(PlayControlAction::Pause, &mut world);
        }
        let path = dir.path().join(format!("refused_{label}.ron"));

        let err = editor
            .save_scene_with(&mut world, &test_texture_path, path.clone())
            .expect_err("saving mid-simulation must be refused");

        assert!(err.to_string().contains("stop Play"), "{label}: the error tells the user how to proceed: {err}");
        assert!(!path.exists(), "{label}: a refused save must not touch the scene file");
        assert!(editor.command_history.is_dirty(), "{label}: a refused save must not read clean");
    }

    let mut world = World::new();
    let mut editor = dirty_editor(&mut world);
    press_play(&mut editor, &mut world);
    editor.handle_play_action(PlayControlAction::Stop, &mut world);
    let path = dir.path().join("after_stop.ron");
    let result = editor.save_scene_with(&mut world, &test_texture_path, path.clone());
    assert!(result.is_ok(), "saving after Stop must work again: {result:?}");
    assert!(path.exists());
    assert!(!editor.command_history.is_dirty());
    Ok(())
}

#[test]
fn test_scene_replacement_is_refused_mid_session() {
    // New Scene / Open Scene (menu and Ctrl+N / Ctrl+O) share one guard:
    // replacing the world under a pending play snapshot would make the
    // next Stop resurrect the old scene's entities into the new one.
    let mut editor = editor_game();
    let mut world = World::new();
    let entity = spawn_at(&mut world, Vec2::new(1.0, 2.0));
    assert_eq!(editor.scene_replace_refusal(), None, "Editing allows new/open");

    press_play(&mut editor, &mut world);
    assert!(editor.scene_replace_refusal().is_some(), "Playing refuses new/open");
    editor.handle_play_action(PlayControlAction::Pause, &mut world);
    assert!(editor.scene_replace_refusal().is_some(), "Paused refuses new/open");

    editor.new_scene(&mut world);
    assert_eq!(world.entity_count(), 1, "the world must not be cleared mid-simulation");
    assert!(editor.world_snapshot.is_some(), "the pending play snapshot must survive");
    assert!(
        editor.editor.status_bar.message().is_some_and(|m| m.contains("stop Play")),
        "the refusal reaches the status bar"
    );

    editor.handle_play_action(PlayControlAction::Stop, &mut world);
    assert_eq!(editor.scene_replace_refusal(), None, "Stop re-allows new/open");
    assert_eq!(position(&world, entity), Vec2::new(1.0, 2.0), "Stop still restores cleanly");
}

#[test]
fn test_play_warns_about_uncapturable_components_and_stop_reports_the_drop() {
    struct CustomBrain;

    // A fully capturable world must not nag on Play.
    let mut editor = editor_game();
    let mut world = World::new();
    spawn_at(&mut world, Vec2::ZERO);
    press_play(&mut editor, &mut world);
    assert_eq!(editor.editor.status_bar.message(), None);

    // An unregistered component cannot be snapshotted: warn on Play...
    let mut editor = editor_game();
    let mut world = World::new();
    let entity = world.create_entity();
    world.add_component(&entity, CustomBrain).ok();
    press_play(&mut editor, &mut world);
    assert!(
        editor.editor.status_bar.message().is_some_and(|m| m.contains("lost on Stop")),
        "entering Play must warn about the coming loss"
    );

    // ...and report the loss where it happens, since the Play warning is
    // easy to miss.
    editor.editor.status_bar.clear_message();
    editor.handle_play_action(PlayControlAction::Stop, &mut world);
    assert!(
        editor.editor.status_bar.message().is_some_and(|m| m.contains("dropped")),
        "Stop must report what the restore dropped"
    );
    assert!(world.get::<CustomBrain>(entity).is_none(), "the drop itself is the documented loss");
}

#[test]
fn test_scene_authored_ui_is_hidden_outside_play() {
    // `init` inserts the marker; Play removes it so UiLabel/UiPanel/UiButton
    // draw only while the game runs; Stop re-inserts it after the restore.
    let mut editor = editor_game();
    let mut world = World::new();
    world.insert_resource(engine_core::UiElementsHidden);

    press_play(&mut editor, &mut world);
    assert!(!world.has_resource::<engine_core::UiElementsHidden>(), "Play reveals scene UI");

    editor.handle_play_action(PlayControlAction::Pause, &mut world);
    press_play(&mut editor, &mut world);
    assert!(!world.has_resource::<engine_core::UiElementsHidden>(), "resume keeps it visible");

    editor.handle_play_action(PlayControlAction::Stop, &mut world);
    assert!(world.has_resource::<engine_core::UiElementsHidden>(), "Stop hides it again");
}

#[test]
fn test_stop_requests_a_grid_backdrop_reset() {
    // Entity ids survive the restore, so a spring grid stopped mid-ripple
    // would stay deformed and frozen without the reset request.
    let mut editor = editor_game();
    let mut world = World::new();

    press_play(&mut editor, &mut world);
    assert!(!world.has_resource::<engine_core::grid::GridBackdropReset>(), "Play requests nothing");

    editor.handle_play_action(PlayControlAction::Stop, &mut world);
    assert!(world.has_resource::<engine_core::grid::GridBackdropReset>(), "Stop queues the reset");
}

#[test]
fn test_menu_actions_disallowed_while_playing_match_allowed_while_playing() {
    let bar = editor::MenuBar::editor_default();
    for menu in bar.menus() {
        for item in &menu.items {
            if let editor::MenuItem::Action { label, enabled: true, .. } = item {
                let action = editor::action_for_menu_label(label.as_str()).expect("menu label maps to action");
                let is_disallowed = matches!(
                    label.as_str(),
                    "New Scene"
                        | "Open Scene..."
                        | "New Song"
                        | "Open Song..."
                        | "Save Song"
                        | "Save Song As..."
                        | "Close Song"
                        | "Cut"
                        | "Copy"
                        | "Paste"
                        | "Delete"
                        | "Duplicate"
                        | "Undo"
                        | "Redo"
                        | "Create Empty"
                        | "Create Sprite"
                        | "Create Camera"
                        | "Create Static Body"
                        | "Create Dynamic Body"
                        | "Create Kinematic Body"
                        | "Create UI Label"
                        | "Create UI Panel"
                        | "Create UI Button"
                );
                assert_eq!(
                    !action.allowed_while_playing(),
                    is_disallowed,
                    "action for '{label}' allowed_while_playing mismatch"
                );
            }
        }
    }
}

/// A popup or a rename opened while Paused would otherwise survive Resume:
/// the popup's rows write into the live world, and the rename field keeps
/// focus and eats the keys the game is waiting for.
#[test]
fn test_resuming_closes_a_popup_and_a_rename_opened_while_paused() {
    let mut editor = editor_game();
    let mut world = World::new();
    let entity = spawn_at(&mut world, Vec2::ZERO);

    press_play(&mut editor, &mut world);
    editor.handle_play_action(PlayControlAction::Pause, &mut world);
    editor.editor.toggle_add_component_popup();
    editor.editor.script_picker_open = true;
    editor.editor.hierarchy.begin_rename(entity);
    assert!(editor.editor.is_add_component_popup_open(), "the popup opened while Paused");

    press_play(&mut editor, &mut world);

    assert!(editor.editor.is_playing(), "resumed");
    assert!(!editor.editor.is_add_component_popup_open(), "resume closed the add-component popup");
    assert!(!editor.editor.script_picker_open, "resume closed the script picker");
    assert_eq!(editor.editor.hierarchy.renaming(), None, "resume cancelled the rename");
}

/// The frame tail plays a scene's emitters only while the engine's time scale is live,
/// and the editor holds it at zero outside Play: Editing records no first sight, the
/// session's first frame — the one after Play's request, whose drain played the saved song
/// — is the spawn, and Stop's world replacement stops what played.
#[test]
fn test_a_spawn_sound_is_silent_in_editing_plays_on_play_and_is_cleared_by_stop() -> std::io::Result<()> {
    use engine_core::prelude::GameConfig;
    use engine_core::test_support::GameHarness;

    const FRAME: f32 = 1.0 / 60.0;
    let beep = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/assets/sounds/beep_e.wav");
    let base = tempfile::tempdir()?;
    std::fs::create_dir(base.path().join("sounds"))?;
    std::fs::copy(beep, base.path().join("sounds/beep_e.wav"))?;
    let config = GameConfig::new("Emitters in the editor")
        .with_asset_base_path(base.path().to_string_lossy().to_string());
    let mut harness = GameHarness::new(editor_game(), config);
    harness.step(FRAME, &[]);
    let hum = spawn_at(harness.world_mut(), Vec2::ZERO);
    let emitter = ecs::SoundEmitter {
        sound: ecs::SoundRef::Path("sounds/beep_e.wav".into()),
        play_on_spawn: true,
        looping: true,
        ..ecs::SoundEmitter::default()
    };
    harness.world_mut().add_component(&hum, emitter).ok();

    for _ in 0..3 {
        harness.step(FRAME, &[]);
    }
    assert_eq!(harness.sound_emitters().plays(hum), 0, "Editing starts nothing");

    harness.context(|editor, ctx| editor.handle_play_action(PlayControlAction::Play, ctx.world));
    harness.step(FRAME, &[]);
    assert_eq!(harness.sound_emitters().plays(hum), 0, "the request frame runs no session yet");
    harness.step(FRAME, &[]);
    let playback = harness.sound_emitters().playing(hum).expect("the session's first frame is the spawn");
    assert!(harness.audio().is_playing(playback));

    harness.context(|editor, ctx| editor.handle_play_action(PlayControlAction::Stop, ctx.world));
    for _ in 0..3 {
        harness.step(FRAME, &[]);
    }
    assert!(!harness.audio().is_playing(playback), "Stop's restore stopped the loop");
    assert_eq!(harness.sound_emitters().playing(hum), None);
    assert_eq!(harness.sound_emitters().plays(hum), 0, "the replacement forgets the count, and nothing started after it");
    Ok(())
}

#[test]
fn stop_notifies_an_actor_spawning_game_clears_particles_and_resets_time_scale_across_two_cycles() {
    use engine_core::particles::ParticleConfig;
    use engine_core::prelude::{Game, GameConfig, GameContext};
    use engine_core::test_support::GameHarness;

    #[derive(Default)]
    struct MatchSpawningGame {
        in_match: bool,
        actors: Vec<ecs::EntityId>,
        stop_count: usize,
        observed_time_scales: Vec<f32>,
    }

    impl Game for MatchSpawningGame {
        fn update(&mut self, ctx: &mut GameContext) {
            self.observed_time_scales.push(ctx.time_scale);
            if !self.in_match {
                self.in_match = true;
                for index in 0..2 {
                    let actor = ctx
                        .world
                        .spawn()
                        .with(common::Transform2D::new(Vec2::new(index as f32 * 40.0, 0.0)))
                        .id();
                    self.actors.push(actor);
                }
                ctx.particles.spawn_burst(Vec2::ZERO, &ParticleConfig::default());
                // Simulate an inner pause menu freezing time right before the editor Stops.
                ctx.time_scale = 0.0;
            } else {
                for &actor in &self.actors {
                    assert!(
                        ctx.world.validate_entity(&actor).is_ok(),
                        "every tracked match actor must exist while in a match"
                    );
                }
            }
        }

        fn on_play_stopped(&mut self, _ctx: &mut GameContext) {
            self.in_match = false;
            self.actors.clear();
            self.stop_count += 1;
        }
    }

    const FRAME: f32 = 1.0 / 60.0;
    let mut editor = super::EditorGame::new(MatchSpawningGame::default());
    editor.prefs_slot = editor_game().prefs_slot;
    let mut run = GameHarness::new(editor, GameConfig::default());
    run.step(FRAME, &[]);
    let authored = spawn_at(run.world_mut(), Vec2::new(12.0, -8.0));

    for cycle in 1..=2 {
        run.context(|editor, ctx| press_play(editor, ctx.world));
        run.steps(2, FRAME);
        assert!(run.game().inner.in_match, "cycle {cycle} entered its match");
        assert_eq!(run.game().inner.actors.len(), 2, "cycle {cycle} spawned two match actors");
        assert!(
            run.context(|_, ctx| ctx.particles.alive_count()) > 0,
            "cycle {cycle} emitted particles during play"
        );

        // Stop via the shortcut path so notify_play_stopped runs through EditorGame.
        run.context(|editor, ctx| {
            assert!(editor.handle_play_action(PlayControlAction::Stop, ctx.world));
            editor.notify_play_stopped(ctx);
        });
        assert!(!run.game().inner.in_match, "cycle {cycle} returned to title on Stop");
        assert!(run.game().inner.actors.is_empty(), "cycle {cycle} dropped stale actor handles");
        assert_eq!(run.game().inner.stop_count, cycle);
        assert_eq!(
            run.context(|_, ctx| ctx.particles.alive_count()),
            0,
            "Stop cleared mid-session particles"
        );
        assert_eq!(position(run.world(), authored), Vec2::new(12.0, -8.0), "authored entity survived Stop");
        run.step(FRAME, &[]);
    }

    // Both Play sessions started at normal time_scale = 1.0 (never poisoned by the
    // previous session's in-game pause of 0.0).
    assert_eq!(run.game().inner.observed_time_scales[0], 1.0);
    assert_eq!(run.game().inner.observed_time_scales[2], 1.0);
}
