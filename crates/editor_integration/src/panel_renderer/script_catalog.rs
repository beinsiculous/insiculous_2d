//! Script catalog construction combining native registry behaviors and project Rhai scripts.

use std::collections::BTreeMap;
use std::path::Path;

use ecs::script::ScriptValue;
use editor::{AssetEntry, AssetKind, ScriptCatalogEntry};
use engine_core::script_data::ScriptValueData;
use engine_core::scripting::{parse_param_header, ScriptRegistry};

/// Build the catalog of available scripts from registered native behaviors
/// and scanned project `.rhai` files.
pub fn build_script_catalog(
    entries: &[AssetEntry],
    registry: &ScriptRegistry,
    asset_base: &str,
) -> Vec<ScriptCatalogEntry> {
    let mut catalog = Vec::new();

    for descriptor in registry.descriptors() {
        let mut params = BTreeMap::new();
        for p in descriptor.params {
            params.insert(p.name.to_string(), p.default.clone());
        }
        catalog.push(ScriptCatalogEntry {
            id: descriptor.id.to_string(),
            display_name: descriptor.display_name.to_string(),
            category: descriptor.category.to_string(),
            params,
            entity_param_defaults: BTreeMap::new(),
            source_path: None,
        });
    }

    for entry in entries {
        if entry.kind == AssetKind::Script && entry.relative_path.ends_with(".rhai") {
            let stem = Path::new(&entry.relative_path)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(&entry.name);

            let full_path = if asset_base.is_empty() {
                Path::new(&entry.relative_path).to_path_buf()
            } else {
                Path::new(asset_base).join(&entry.relative_path)
            };

            let (params, entity_param_defaults) = match common::vfs::read_to_string(&full_path) {
                Ok(source) => match parse_param_header(&source) {
                    Ok(parsed) => partition_header_defaults(parsed),
                    Err(err) => {
                        log::warn!(
                            "Failed to parse script header for '{}': {err}",
                            entry.relative_path
                        );
                        (BTreeMap::new(), BTreeMap::new())
                    }
                },
                Err(err) => {
                    log::warn!(
                        "Failed to read script file for '{}': {err}",
                        entry.relative_path
                    );
                    (BTreeMap::new(), BTreeMap::new())
                }
            };

            catalog.push(ScriptCatalogEntry {
                id: stem.to_string(),
                display_name: stem.to_string(),
                category: "Project".to_string(),
                params,
                entity_param_defaults,
                source_path: Some(entry.relative_path.clone()),
            });
        }
    }

    catalog
}

/// Split parsed header defaults into immediate [`ScriptValue`]s and deferred
/// by-name `entity` defaults that resolve against an open scene at attach time.
fn partition_header_defaults(
    parsed: BTreeMap<String, ScriptValueData>,
) -> (BTreeMap<String, ScriptValue>, BTreeMap<String, String>) {
    let mut params = BTreeMap::new();
    let mut entity_defaults = BTreeMap::new();
    for (name, value) in parsed {
        match value {
            ScriptValueData::F32(v) => {
                params.insert(name, ScriptValue::F32(v));
            }
            ScriptValueData::I32(v) => {
                params.insert(name, ScriptValue::I32(v));
            }
            ScriptValueData::Bool(v) => {
                params.insert(name, ScriptValue::Bool(v));
            }
            ScriptValueData::Str(v) => {
                params.insert(name, ScriptValue::Str(v));
            }
            ScriptValueData::Vec2((x, y)) => {
                params.insert(name, ScriptValue::Vec2(glam::Vec2::new(x, y)));
            }
            ScriptValueData::Color((r, g, b, a)) => {
                params.insert(name, ScriptValue::Color([r, g, b, a]));
            }
            ScriptValueData::Entity(target_name) => {
                entity_defaults.insert(name, target_name);
            }
        }
    }
    (params, entity_defaults)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecs::script::ScriptValue;

    #[test]
    fn test_build_script_catalog_lists_builtin_and_rhai() {
        let temp_dir = tempfile::tempdir().expect("create temp dir");
        let scripts_dir = temp_dir.path().join("scripts");
        std::fs::create_dir_all(&scripts_dir).expect("create scripts dir");
        let script_file = scripts_dir.join("mover.rhai");
        std::fs::write(
            &script_file,
            "// @param speed: f32 = 120.0\nfn update(me, view, params, out, dt) {}\n",
        )
        .expect("write script");

        let entries = editor::scan_assets(temp_dir.path(), &[]).files;
        let registry = ScriptRegistry::new();
        let catalog = build_script_catalog(&entries, &registry, temp_dir.path().to_str().expect("path str"));

        assert!(catalog.iter().any(|e| e.id == "engine::rotate" && e.params.contains_key("degrees_per_second")));
        let mover = catalog.iter().find(|e| e.id == "mover").expect("mover script in catalog");
        assert_eq!(mover.params.get("speed"), Some(&ScriptValue::F32(120.0)));
        assert_eq!(mover.source_path, Some("scripts/mover.rhai".to_string()));
    }

    #[test]
    fn test_script_drop_resolves_entity_header_default_by_name_and_warns_when_missing() {
        let temp_dir = tempfile::tempdir().expect("create temp dir");
        let scripts_dir = temp_dir.path().join("scripts");
        std::fs::create_dir_all(&scripts_dir).expect("create scripts dir");
        std::fs::write(
            scripts_dir.join("paddle.rhai"),
            "// @param target: entity = \"Ball\"\nfn update(me, view, params, cmd, dt) {}\n",
        )
        .expect("write script");

        let entries = editor::scan_assets(temp_dir.path(), &[]).files;
        let registry = ScriptRegistry::new();
        let catalog =
            build_script_catalog(&entries, &registry, temp_dir.path().to_str().expect("path str"));

        let paddle = catalog
            .iter()
            .find(|entry| entry.id == "paddle")
            .expect("paddle script in catalog");
        assert!(!paddle.params.contains_key("target"));
        assert_eq!(
            paddle.entity_param_defaults.get("target").map(String::as_str),
            Some("Ball")
        );

        let mut world = ecs::World::new();
        let ball = world.create_entity();
        world.add_component(&ball, ecs::Name::new("Ball")).unwrap();
        let holder = world.create_entity();
        world.add_component(&holder, ecs::Name::new("Paddle")).unwrap();

        let mut editor = editor::EditorContext::new();
        editor.script_catalog = catalog.clone();
        let mut history = editor::CommandHistory::new();
        super::super::apply_script_drop(
            &mut editor,
            &mut world,
            &mut history,
            holder,
            "scripts/paddle.rhai",
        );

        let attached = world
            .get::<ecs::script::Scripts>(holder)
            .expect("scripts attached");
        assert_eq!(
            attached.0[0].params.get("target"),
            Some(&ScriptValue::Entity(ball))
        );
        assert_eq!(editor.status_bar.message(), Some("Attached paddle to Paddle"));

        // When the target entity is absent from the scene, the param still lands
        // as Entity(unset) and surfaces a status-bar warning.
        let mut empty_world = ecs::World::new();
        let other = empty_world.create_entity();
        empty_world
            .add_component(&other, ecs::Name::new("Paddle"))
            .unwrap();
        let mut editor2 = editor::EditorContext::new();
        editor2.script_catalog = catalog;
        let mut history2 = editor::CommandHistory::new();
        super::super::apply_script_drop(
            &mut editor2,
            &mut empty_world,
            &mut history2,
            other,
            "scripts/paddle.rhai",
        );

        let attached_missing = empty_world
            .get::<ecs::script::Scripts>(other)
            .expect("scripts attached");
        assert_eq!(
            attached_missing.0[0].params.get("target"),
            Some(&ScriptValue::Entity(ScriptValue::unset_entity()))
        );
        assert!(
            editor2
                .status_bar
                .message()
                .is_some_and(|message| message.contains("Ball") && message.contains("not found")),
            "expected missing-target warning on status bar, got {:?}",
            editor2.status_bar.message()
        );
    }

    #[test]
    fn test_duplicate_and_missing_entity_defaults_survive_save_load_as_unset() {
        let temp_dir = tempfile::tempdir().expect("create temp dir");
        let scripts_dir = temp_dir.path().join("scripts");
        std::fs::create_dir_all(&scripts_dir).expect("create scripts dir");
        std::fs::write(
            scripts_dir.join("paddle.rhai"),
            "// @param target: entity = \"Ball\"\nfn update(me, view, params, cmd, dt) {}\n",
        )
        .expect("write script");

        let entries = editor::scan_assets(temp_dir.path(), &[]).files;
        let registry = ScriptRegistry::new();
        let catalog =
            build_script_catalog(&entries, &registry, temp_dir.path().to_str().expect("path str"));

        let mut world = ecs::World::new();
        let first_ball = world.create_entity();
        world.add_component(&first_ball, ecs::Name::new("Ball")).unwrap();
        let second_ball = world.create_entity();
        world.add_component(&second_ball, ecs::Name::new("Ball")).unwrap();
        let holder = world.create_entity();
        world.add_component(&holder, ecs::Name::new("Paddle")).unwrap();

        let mut editor = editor::EditorContext::new();
        editor.script_catalog = catalog;
        let mut history = editor::CommandHistory::new();
        super::super::apply_script_drop(
            &mut editor,
            &mut world,
            &mut history,
            holder,
            "scripts/paddle.rhai",
        );

        let attached = world
            .get::<ecs::script::Scripts>(holder)
            .expect("scripts attached");
        assert_eq!(
            attached.0[0].params.get("target"),
            Some(&ScriptValue::Entity(ScriptValue::unset_entity()))
        );
        assert!(
            editor
                .status_bar
                .message()
                .is_some_and(|message| message.contains("ambiguous")),
            "expected ambiguity warning on status bar, got {:?}",
            editor.status_bar.message()
        );

        let scene = engine_core::scene_serializer::world_to_scene_data(
            &world,
            "DuplicateTest",
            None,
            &|_| "#white".to_string(),
        );
        let saved_ron =
            engine_core::scene_serializer::serialize_to_ron(&scene).expect("serialize world");
        let scene_data = engine_core::scene_loader::SceneLoader::parse(&saved_ron).expect("parse scene");
        let mut reloaded_world = ecs::World::new();
        let mut resolver = crate::HeadlessAssets::new();
        let instance = engine_core::scene_loader::SceneLoader::instantiate(
            &scene_data,
            &mut reloaded_world,
            &mut resolver,
        )
        .expect("instantiate scene");
        assert!(instance.load_warnings.is_empty());
        let reloaded_holder = instance.named_entities["Paddle"];
        let reloaded_scripts = reloaded_world
            .get::<ecs::script::Scripts>(reloaded_holder)
            .expect("reloaded Scripts");
        assert_eq!(
            reloaded_scripts.0[0].params.get("target"),
            Some(&ScriptValue::Entity(ScriptValue::unset_entity()))
        );
    }
}
