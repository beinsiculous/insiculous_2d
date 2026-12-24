//! Scene I/O through the editor: the mandatory save choke point (file
//! written, parses back, dirty cleared, script targets auto-named through
//! the history), the load dry-run that never costs the live world,
//! the physics block reaching the world as a resource, and New Scene
//! resetting every piece of session state.

use std::path::PathBuf;

use ecs::World;
use engine_core::scene_data::PhysicsSettings;
use engine_core::test_support::{test_texture_path, StubResolver};
use glam::Vec2;

use super::test_support::{editor_game, spawn_at, DummyGame};
use super::EditorGame;

const VALID_SCENE: &str = r#"SceneData(
    name: "Loaded",
    physics: Some(PhysicsSettings(gravity: (0.0, -420.0), pixels_per_meter: 64.0)),
    entities: [
        EntityData(name: Some("a"), components: [Transform2D(position: (1.0, 2.0))]),
        EntityData(name: Some("b"), components: [Transform2D(position: (3.0, 4.0))]),
    ],
)"#;

/// Parses fine, but instantiation fails: the entity references a prefab
/// that the scene never defines.
const UNKNOWN_PREFAB_SCENE: &str = r#"SceneData(
    name: "Broken",
    entities: [
        EntityData(name: Some("a"), components: [Transform2D(position: (0.0, 0.0))]),
        EntityData(name: Some("b"), prefab: Some("DoesNotExist")),
    ],
)"#;

/// An editor session with one unsaved entity, a selection, and a recorded
/// scene path — everything a failed load must leave untouched.
fn session_with_unsaved_work(world: &mut World) -> EditorGame<DummyGame> {
    let entity = world.create_entity();
    let mut editor = editor_game();
    editor.editor.selection.select(entity);
    editor.editor.set_scene_path(Some(PathBuf::from("previous.scene.ron")));
    editor.editor.set_dirty(true);
    editor
}

/// The world, selection, dirty flag and path survived a failed load.
fn assert_session_untouched(editor: &EditorGame<DummyGame>, world: &World, case: &str) {
    assert_eq!(world.entities().len(), 1, "{case}: the current world must survive");
    assert!(!editor.editor.selection.is_empty(), "{case}: selection must survive");
    assert!(editor.editor.is_dirty(), "{case}: dirty state must survive");
    assert_eq!(
        editor.editor.scene_path(),
        Some(std::path::Path::new("previous.scene.ron")),
        "{case}: a failed load must not adopt the new path"
    );
}

#[test]
fn scene_replacement_keeps_unsaved_work_when_a_texture_fails_after_preflight() {
    #[derive(Default)]
    struct VanishingTexture {
        preflight: bool,
    }

    impl engine_core::TextureResolver for VanishingTexture {
        fn set_scene_preflight(&mut self, active: bool) {
            self.preflight = active;
        }

        fn resolve_texture(&mut self, path: &str) -> Result<renderer::TextureHandle, engine_core::SceneLoadError> {
            if self.preflight {
                Ok(renderer::TextureHandle::WHITE)
            } else {
                Err(engine_core::SceneLoadError::TextureLoadError(path.to_string()))
            }
        }
    }

    let mut world = World::new();
    let mut editor = session_with_unsaved_work(&mut world);
    let original = world.entities()[0];
    world.insert_resource(42_u32);
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("next.scene.ron");
    std::fs::write(&path, r#"SceneData(name: "Next", entities: [
        (components: [Sprite(texture: "hero.png")]),
    ])"#).unwrap();

    let error = editor.load_scene(&mut world, &mut VanishingTexture::default(), &path).unwrap_err();

    assert!(error.to_string().contains("hero.png"));
    assert_session_untouched(&editor, &world, "second pass");
    assert_eq!(world.entities(), [original]);
    assert_eq!(world.resource::<u32>(), Some(&42));
}

#[test]
fn test_save_writes_a_file_that_parses_back_and_clears_dirty() -> std::io::Result<()> {
    let dir = tempfile::tempdir()?;
    let mut editor = editor_game();
    let mut world = World::new();
    let player = spawn_at(&mut world, Vec2::new(100.0, 200.0));
    world.add_component(&player, ecs::Name::new("player")).ok();
    spawn_at(&mut world, Vec2::new(50.0, 50.0));
    editor.command_history.push_already_executed(Box::new(
        editor::commands::CreateEntityCommand::already_created(&world, player),
    ));
    assert!(editor.command_history.is_dirty());
    let path = dir.path().join("roundtrip.ron");

    editor
        .save_scene_with(&mut world, &test_texture_path, path.clone())
        .expect("save succeeds");

    let parsed = engine_core::scene_loader::SceneLoader::load_from_file(&path).expect("valid RON");
    assert_eq!(parsed.name, "roundtrip", "the scene is named after the file stem");
    assert_eq!(parsed.entities.len(), 2);
    assert!(!editor.command_history.is_dirty(), "save marks the watermark");
    assert!(!editor.editor.is_dirty(), "the same frame's mirror already reads clean");
    assert_eq!(editor.editor.scene_path(), Some(path.as_path()));
    assert_eq!(editor.editor.status_bar.message(), Some("Scene saved"));
    Ok(())
}

#[test]
fn test_save_refuses_runtime_rgba_without_overwriting_the_scene() -> std::io::Result<()> {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("level.scene.ron");
    std::fs::write(&path, VALID_SCENE)?;
    let mut world = World::new();
    let mut editor = session_with_unsaved_work(&mut world);
    let entity = world.entities()[0];
    world.add_component(&entity, ecs::Name::new("preview")).expect("name");
    world.add_component(&entity, ecs::sprite_components::Sprite::new(7)).expect("sprite");
    editor.command_history.push_already_executed(Box::new(
        editor::commands::CreateEntityCommand::already_created(&world, entity),
    ));

    let error = editor.save_scene_with(&mut world, &|_| "#rgba".into(), path.clone())
        .expect_err("generated pixels cannot be saved").to_string();

    assert!(error.contains("preview") && error.contains("#rgba"), "{error}");
    assert_eq!(std::fs::read_to_string(&path)?, VALID_SCENE);
    assert!(editor.command_history.is_dirty());
    assert_session_untouched(&editor, &world, "runtime texture");
    Ok(())
}

#[test]
fn test_save_auto_names_script_targets_through_command_history() -> std::io::Result<()> {
    // The save-time auto-naming must be an UNDOABLE
    // CommandHistory entry, never a silent world mutation.
    use ecs::script::{ScriptRef, ScriptValue, Scripts};
    let dir = tempfile::tempdir()?;
    let mut editor = editor_game();
    let mut world = World::new();
    let target = world.create_entity(); // unnamed
    let owner = world.create_entity();
    world.add_component(&owner, ecs::Name::new("runner")).ok();
    let mut script = ScriptRef::new("chase");
    script.params.insert("target".to_string(), ScriptValue::Entity(target));
    world.add_component(&owner, Scripts(vec![script])).ok();
    let path = dir.path().join("autoname.ron");

    editor
        .save_scene_with(&mut world, &test_texture_path, path.clone())
        .expect("save succeeds");

    let assigned = world
        .get::<ecs::Name>(target)
        .map(|n| n.0.clone())
        .expect("referenced target auto-named on save");
    assert!(assigned.starts_with("script_target_"));
    let saved = std::fs::read_to_string(&path)?;
    assert!(saved.contains(&assigned), "the binding reached the file by name");

    assert!(editor.command_history.undo(&mut world), "the naming is one undoable entry");
    assert!(world.get::<ecs::Name>(target).is_none(), "undo removes the auto-assigned name");
    Ok(())
}

#[test]
fn test_failed_parse_or_missing_file_preserves_the_live_world() -> std::io::Result<()> {
    let dir = tempfile::tempdir()?;
    let malformed = dir.path().join("malformed.scene.ron");
    std::fs::write(&malformed, "SceneData(this is not ron")?;
    let missing = dir.path().join("does_not_exist.scene.ron");

    for (case, path) in [("malformed RON", malformed), ("missing file", missing)] {
        let mut world = World::new();
        let mut editor = session_with_unsaved_work(&mut world);

        let result = editor.load_scene(&mut world, &mut StubResolver::default(), &path);

        assert!(result.is_err(), "{case} must fail the load");
        assert_session_untouched(&editor, &world, case);
    }
    Ok(())
}

#[test]
fn test_load_instantiate_failure_preserves_the_live_world() -> std::io::Result<()> {
    // The file parses, so the naive fix (parse before wiping) is not enough:
    // the dry-run instantiate must also pass before the world is touched.
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("unknown_prefab.scene.ron");
    std::fs::write(&path, UNKNOWN_PREFAB_SCENE)?;
    let mut world = World::new();
    let mut editor = session_with_unsaved_work(&mut world);

    let result = editor.load_scene(&mut world, &mut StubResolver::default(), &path);

    let err = result.expect_err("an unknown prefab must fail the load");
    assert!(err.to_string().contains("DoesNotExist"), "error should name the missing prefab: {err}");
    assert_session_untouched(&editor, &world, "instantiate failure");
    Ok(())
}

#[test]
fn test_load_replaces_the_world_publishes_physics_and_save_keeps_the_block() -> std::io::Result<()> {
    // An old bypass load left physics_settings None, so a
    // save silently DROPPED the scene's gravity/scale. Through the real
    // load path the block round-trips, and the settings reach the world as
    // a resource for the host game's lazy physics preview.
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("loaded.scene.ron");
    std::fs::write(&path, VALID_SCENE)?;
    let mut world = World::new();
    let mut editor = session_with_unsaved_work(&mut world);

    editor
        .load_scene(&mut world, &mut StubResolver::default(), &path)
        .expect("a valid scene loads");

    assert_eq!(world.entities().len(), 2, "old entities replaced by the scene's two");
    assert!(editor.editor.selection.is_empty(), "selection is cleared on load");
    assert!(!editor.editor.is_dirty(), "a freshly loaded scene is clean");
    assert_eq!(editor.editor.scene_path(), Some(path.as_path()));
    assert_eq!(editor.physics_settings.as_ref().map(|p| p.gravity), Some((0.0, -420.0)));
    assert_eq!(
        world.resource::<PhysicsSettings>().map(|p| p.pixels_per_meter),
        Some(64.0),
        "physics published as a world resource"
    );

    let out = dir.path().join("resaved.scene.ron");
    editor
        .save_scene_with(&mut world, &test_texture_path, out.clone())
        .expect("save succeeds");
    let saved = std::fs::read_to_string(&out)?;
    assert!(saved.contains("-420"), "gravity persisted: {saved}");
    Ok(())
}

#[test]
fn test_new_scene_resets_world_and_editor_state() {
    let mut editor = editor_game();
    let mut world = World::new();
    let entity = spawn_at(&mut world, Vec2::ZERO);
    spawn_at(&mut world, Vec2::ONE);
    editor.editor.selection.select(entity);
    editor.command_history.push_already_executed(Box::new(
        editor::commands::CreateEntityCommand::already_created(&world, entity),
    ));
    editor.editor.set_dirty(true);
    editor.editor.set_scene_path(Some(PathBuf::from("test.ron")));
    editor.entity_counter = 5;
    editor.physics_settings = Some(PhysicsSettings::default());
    world.insert_resource(PhysicsSettings::default());

    // Dirty or not, new_scene proceeds — the confirm dialog gates upstream.
    editor.new_scene(&mut world);

    assert_eq!(world.entities().len(), 0);
    assert!(editor.editor.selection.is_empty());
    assert!(!editor.command_history.can_undo(), "the history is fresh");
    assert!(!editor.editor.is_dirty());
    assert_eq!(editor.editor.scene_path(), None);
    assert_eq!(editor.entity_counter, 0);
    assert!(editor.physics_settings.is_none());
    assert!(!world.has_resource::<PhysicsSettings>(), "no inherited physics settings");
    assert!(
        world.has_resource::<ecs::TransformHierarchyReset>(),
        "a replaced world starts its transform propagation over"
    );
}

const NESTED_SCENE: &str = r#"SceneData(
    name: "Nested",
    entities: [
        EntityData(
            name: Some("parent"),
            components: [Transform2D(position: (100.0, 0.0))],
            children: [EntityData(name: Some("child"), components: [Transform2D(position: (5.0, 6.0))])],
        ),
    ],
)"#;

fn named(world: &World, name: &str) -> ecs::EntityId {
    world
        .entity_ids()
        .find(|&entity| world.get::<ecs::Name>(entity).is_some_and(|found| found.0 == name))
        .unwrap_or_else(|| panic!("the scene names {name}"))
}

#[test]
fn test_reopening_a_scene_files_the_reset_and_every_global_matches_its_local() -> std::io::Result<()> {
    use ecs::System;

    let dir = tempfile::tempdir()?;
    let path = dir.path().join("nested.scene.ron");
    std::fs::write(&path, NESTED_SCENE)?;
    let mut world = World::new();
    let mut editor = editor_game();
    // Stands in for the frame tail's, which every host runs under.
    let mut tail_hierarchy = ecs::TransformHierarchySystem::new();

    editor.load_scene(&mut world, &mut StubResolver::default(), &path).expect("the scene loads");
    tail_hierarchy.update(&mut world, 0.016);
    let parent = named(&world, "parent");
    if let Some(transform) = world.get_mut::<common::Transform2D>(parent) {
        transform.position = Vec2::new(-300.0, 40.0);
    }
    tail_hierarchy.update(&mut world, 0.016);

    editor.load_scene(&mut world, &mut StubResolver::default(), &path).expect("the scene re-opens");
    assert!(
        world.has_resource::<ecs::TransformHierarchyReset>(),
        "Open replaced the world, so it files the reset"
    );
    let child = named(&world, "child");
    assert!(
        world.get::<ecs::GlobalTransform2D>(child).is_none(),
        "the loader writes no global; the tail's first propagation adds the real one"
    );
    tail_hierarchy.update(&mut world, 0.016);

    let global = |entity| world.get::<ecs::GlobalTransform2D>(entity).map(|global| global.position);
    assert_eq!(global(named(&world, "parent")), Some(Vec2::new(100.0, 0.0)));
    assert_eq!(global(child), Some(Vec2::new(105.0, 6.0)), "the child follows the re-opened parent");
    assert!(!world.has_resource::<ecs::TransformHierarchyReset>(), "the propagation consumed it");
    Ok(())
}

#[test]
fn test_save_scene_with_creates_parent_directories_and_writes_valid_scene() -> std::io::Result<()> {
    let dir = tempfile::tempdir()?;
    let nested_path = dir.path().join("nested/sub/deep/level.scene.ron");
    let mut editor = editor_game();
    let mut world = World::new();
    let entity = spawn_at(&mut world, Vec2::new(10.0, 20.0));
    world.add_component(&entity, ecs::Name::new("hero")).ok();

    editor
        .save_scene_with(&mut world, &test_texture_path, nested_path.clone())
        .expect("save succeeds and creates parent directories");

    assert!(nested_path.exists());
    let written = std::fs::read_to_string(&nested_path)?;
    assert!(written.contains("hero"));
    Ok(())
}

#[test]
fn test_default_scene_path_joins_asset_base() {
    let mut editor = editor_game();
    let base = PathBuf::from("/playground/v1/assets/projects/my_project/assets");
    editor.asset_base = base.clone();

    let default_path = editor.default_scene_path();
    assert!(default_path.starts_with(&base), "default scene path must start with asset_base");
    assert_eq!(default_path, base.join(crate::constants::DEFAULT_SCENE_PATH));
    assert!(default_path.ends_with("untitled.scene.ron"));
}

#[test]
fn test_default_scene_path_numbers_taken_names_and_passes_project_layout_gate() -> std::io::Result<()> {
    let project_directory = tempfile::tempdir()?;
    let assets_directory = project_directory.path().join("assets");
    let mut editor = editor_game();
    editor.asset_base = assets_directory.clone();
    let mut world = World::new();
    let entity = spawn_at(&mut world, Vec2::new(10.0, 20.0));
    world.add_component(&entity, ecs::Name::new("hero")).ok();

    let first_path = editor.default_scene_path();
    assert_eq!(first_path, assets_directory.join("scenes/untitled.scene.ron"));
    editor
        .save_scene_with(&mut world, &test_texture_path, first_path.clone())
        .expect("save first default scene");

    assert_eq!(editor.base_default_scene_path(), first_path);
    let second_path = editor.default_scene_path();
    assert_eq!(second_path, assets_directory.join("scenes/untitled_2.scene.ron"));
    editor
        .save_scene_with(&mut world, &test_texture_path, second_path)
        .expect("save numbered default scene");

    let engine_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let gate_script = engine_root.join("scripts/check_project_layout.sh");
    let output = std::process::Command::new("bash")
        .arg(&gate_script)
        .arg(project_directory.path())
        .output()?;
    assert!(
        output.status.success(),
        "project layout gate failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    Ok(())
}

#[test]
fn test_resolve_asset_path_joins_relative_path_under_base() {
    let mut editor = editor_game();
    let base = PathBuf::from("my_game/assets");
    editor.asset_base = base.clone();

    let relative_target = std::path::Path::new("scenes/x.scene.ron");
    let resolved = editor.resolve_asset_path(relative_target);
    assert_eq!(resolved, base.join("scenes/x.scene.ron"));

    // Absolute path is untouched
    let absolute_target = std::path::Path::new("/tmp/custom.scene.ron");
    assert_eq!(editor.resolve_asset_path(absolute_target), absolute_target);

    // Path already under base is untouched
    let already_under_base = base.join("scenes/y.scene.ron");
    assert_eq!(editor.resolve_asset_path(&already_under_base), already_under_base);
}

/// A prefab with two instances, one of them moved, and a prefab nothing uses yet.
const PREFAB_SCENE: &str = r#"SceneData(
    name: "Prefabs",
    prefabs: {
        "Spare": PrefabData(components: [Transform2D()]),
        "Crate": PrefabData(components: [Transform2D(scale: (2.0, 2.0)), EntityTag(tag: "crate")]),
    },
    entities: [
        EntityData(name: Some("still"), prefab: Some("Crate")),
        EntityData(name: Some("moved"), prefab: Some("Crate"), overrides: [Transform2D(position: (5.0, 6.0))]),
    ],
)"#;

#[test]
fn prefab_instances_keep_their_prefab_through_open_play_stop_and_save() -> std::io::Result<()> {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("prefabs.scene.ron");
    std::fs::write(&path, PREFAB_SCENE)?;
    let mut editor = editor_game();
    let mut world = World::new();
    editor.load_scene(&mut world, &mut StubResolver::default(), &path).expect("the scene opens");
    editor::world_snapshot::WorldSnapshot::capture(&world).restore(&mut world);

    let preview = editor.scene_snapshot(&world, &test_texture_path).expect("the preview reads the world").ron;
    editor.save_scene_with(&mut world, &test_texture_path, path.clone()).expect("the scene saves");
    let saved = std::fs::read_to_string(&path)?;

    assert_eq!(preview.matches("prefab: Some(\"Crate\")").count(), 2, "{preview}");
    assert_eq!(saved.matches("prefab: Some(\"Crate\")").count(), 2, "{saved}");
    assert!(saved.contains("Transform2D(position: (5.0, 6.0))"), "only the moved field: {saved}");
    assert!(saved.contains("\"Spare\""), "a prefab nothing uses stays: {saved}");

    editor.new_scene(&mut world);
    editor.save_scene_with(&mut world, &test_texture_path, path.clone()).expect("the new scene saves");
    assert!(!std::fs::read_to_string(&path)?.contains("Crate"), "a new scene starts with no prefabs");
    Ok(())
}
