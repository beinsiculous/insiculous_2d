//! Resolve one selection on the frame thread. No caller-supplied command lines.
use super::*;
use editor::command_api::{EntityRef, PureWrite, Query};
use editor::commands::DeleteEntityCommand;
use engine_core::SceneEdit;
use serde_json::{json, Value};

impl<G: Game> EditorGame<G> {
    pub(in crate::editor_game) fn inspect_selected(&self, world: &ecs::World) -> Option<Value> {
        if self.editor.play_state() != editor::EditorPlayState::Editing
            || self.editor.gizmo_has_priority()
            || self.api.batch.is_some()
            || self.dialog_up()
            || self.editor.selection.len() != 1
        {
            return None;
        }
        let scene = self.editor.scene_path()?.to_str()?;
        let selected = self.editor.selection.primary()?;
        let context = command_api::QueryCtx {
            world,
            selection: &self.editor.selection,
            scene_path: self.editor.scene_path(),
            dirty: self.is_scene_dirty(),
            play_state: self.editor.play_state(),
            song: self.song.as_ref(),
            status_bar: None,
        };
        let query = Query::Describe {
            entity: EntityRef::Id(selected.value()),
        };
        let answer = command_api::answer_query(&query, &context);
        if answer.len() > 65536 {
            return None;
        }
        let response: Value = serde_json::from_str(&answer).ok()?;
        let entity = response.get("data")?;
        if entity["generation"] != selected.generation() {
            return None;
        }
        let deletable = DeleteEntityCommand::capture_leaf(world, selected).is_some();
        let name_warning = entity["name"]
            .as_str()
            .and_then(|name| crate::panel_renderer::name_ambiguity_warning(world, name));
        Some(
            json!({"scene":scene, "epoch":self.api.scene_epoch, "entity":entity,
            "deletable":deletable,"name_warning":name_warning,"minimum_scale":editor::physical_floors::SCALE_FLOOR}),
        )
    }

    pub(in crate::editor_game) fn edit_selected(
        &mut self,
        world: &mut ecs::World,
        before: &Value,
        edit: &SceneEdit,
    ) -> bool {
        if self.inspect_selected(world).as_ref() != Some(before) || edit.preview(before).is_none() {
            return false;
        }
        let Some(selected) = self.editor.selection.primary() else {
            return false;
        };
        let entity = EntityRef::Id(selected.value());
        let transform = |patch| PureWrite::Set {
            entity: EntityRef::Id(selected.value()),
            component: "Transform2D".into(),
            patch,
        };
        let write = match edit {
            SceneEdit::Move { position } => transform(json!({"position":position})),
            SceneEdit::Scale { scale }
                if world
                    .get::<physics::components::Collider>(selected)
                    .is_some() =>
            {
                return self.scale_physics_entity(world, selected, *scale)
            }
            SceneEdit::Scale { scale } => transform(json!({"scale":scale})),
            SceneEdit::Rotate { radians } => transform(json!({"rotation":radians})),
            SceneEdit::Visibility { visible } => PureWrite::Set {
                entity,
                component: "Sprite".into(),
                patch: json!({"visible":visible}),
            },
            SceneEdit::Rename { name } => PureWrite::Rename {
                entity,
                name: name.clone(),
            },
            SceneEdit::Delete {} => {
                let Some(command) = DeleteEntityCommand::capture_leaf(world, selected) else {
                    return false;
                };
                self.command_history.note_selection(&self.editor.selection);
                self.command_history.execute(Box::new(command), world);
                self.editor.selection.remove(selected);
                return true;
            }
            SceneEdit::CreateSprite { name, position } => {
                let request = HostedWrite::Create {
                    archetype: editor::Archetype::Sprite,
                    name: Some(name.clone()),
                    position: Some((position[0], position[1])),
                };
                return self
                    .run_hosted_write(&request, world, &|_| String::new())
                    .is_ok();
            }
        };
        // A visibility patch can only retain the selected sprite's existing handle.
        let texture = world
            .get::<ecs::sprite_components::Sprite>(selected)
            .map(|sprite| sprite.texture_handle);
        self.command_history.note_selection(&self.editor.selection);
        let play_state = self.editor.play_state();
        let mut context = command_api::write::WriteCtx {
            world,
            history: &mut self.command_history,
            selection: &mut self.editor.selection,
            play_state,
            batch: &mut self.api.batch,
            texture_known: &|handle| Some(handle) == texture,
            song: &mut self.song,
        };
        let applied = command_api::write::run(&write, &mut context).is_ok();
        if let (true, SceneEdit::Rename { name }) = (applied, edit) {
            crate::panel_renderer::warn_if_name_ambiguous(&mut self.editor, world, name);
        }
        applied
    }

    fn scale_physics_entity(
        &mut self,
        world: &mut ecs::World,
        selected: ecs::EntityId,
        scale: [f32; 2],
    ) -> bool {
        use editor::commands::{
            MacroCommand, SetColliderCommand, SetTransformCommand, GIZMO_FIELD_HINT,
        };
        use physics::components::Collider;
        let (Some(start), Some(collider)) = (
            world.get::<common::Transform2D>(selected).copied(),
            world.get::<Collider>(selected),
        ) else {
            return false;
        };
        let mut scaled = start;
        scaled.scale = glam::Vec2::from_array(scale);
        let factor = scaled.scale / start.scale;
        if !factor.is_finite() || factor.min_element() <= 0.0 {
            return false;
        }
        let mut rebuilt = collider.clone();
        crate::editor_game::gizmo_drag::scale_collider(&mut rebuilt, factor);
        // JSON cannot round-trip infinities from an overflowing dimension or offset.
        if serde_json::to_value(&rebuilt)
            .and_then(serde_json::from_value::<Collider>)
            .as_ref()
            .ok()
            != Some(&rebuilt)
        {
            return false;
        }
        let command = MacroCommand::new(
            "Scale entity and collider",
            vec![
                Box::new(SetTransformCommand::new(
                    selected,
                    start,
                    scaled,
                    GIZMO_FIELD_HINT,
                )),
                Box::new(SetColliderCommand::new(
                    selected,
                    collider.clone(),
                    rebuilt,
                    "gizmo_scale",
                )),
            ],
        );
        self.command_history.note_selection(&self.editor.selection);
        self.command_history.execute(Box::new(command), world);
        true
    }
}

#[cfg(test)]
mod tests {
    use crate::editor_game::test_support::{editor_game, position, spawn_at};
    use engine_core::Game;
    use glam::Vec2;

    #[test]
    fn selection_move_is_stale_after_manual_edits_and_undo_is_one_step() {
        let mut game = editor_game();
        let mut world = ecs::World::new();
        let coin = spawn_at(&mut world, Vec2::ZERO);
        let other = spawn_at(&mut world, Vec2::ZERO);
        game.editor.set_scene_path(Some("demo.scene.ron".into()));
        assert!(game.tool_selection(&world).is_none());
        game.editor.selection.select(coin);
        let before = game.tool_selection(&world).unwrap();
        game.editor.selection.select(other);
        assert!(!game.tool_move(&mut world, &before, [1., 2.]));
        game.editor.selection.select(coin);
        assert!(!game.tool_move(&mut world, &before, [f32::NAN, 2.]));
        assert!(game.tool_move(&mut world, &before, [1., 2.]));
        assert_eq!(position(&world, coin), Vec2::new(1., 2.));
        assert!(!game.tool_move(&mut world, &before, [3., 4.]));
        assert!(game.command_history.undo(&mut world));
        assert_eq!(position(&world, coin), Vec2::ZERO);
        assert!(!game.command_history.can_undo());
        game.api.scene_epoch += 1;
        assert!(!game.tool_move(&mut world, &before, [1., 2.]));
    }

    #[test]
    fn each_edit_round_trips_in_one_undo_and_cannot_reuse_a_stale_target() {
        use engine_core::SceneEdit;
        let mut game = editor_game();
        let mut world = ecs::World::new();
        let coin = spawn_at(&mut world, Vec2::ZERO);
        world
            .add_component(&coin, ecs::sprite_components::Sprite::new(9))
            .unwrap();
        game.editor.set_scene_path(Some("demo.scene.ron".into()));
        game.editor.selection.select(coin);
        let before = game.tool_selection(&world).unwrap();
        for edit in [
            SceneEdit::Visibility { visible: false },
            SceneEdit::Rotate { radians: 1.5 },
            SceneEdit::Scale { scale: [2., 3.] },
            SceneEdit::Rename {
                name: "Prize".into(),
            },
            SceneEdit::CreateSprite {
                name: "Star".into(),
                position: [5., 8.],
            },
            SceneEdit::Delete {},
        ] {
            assert!(
                game.tool_edit(&mut world, &before, &edit),
                "{edit:?} {before}"
            );
            assert_ne!(game.tool_selection(&world).as_ref(), Some(&before));
            assert!(!game.tool_edit(&mut world, &before, &edit));
            assert!(game.command_history.undo(&mut world));
            assert!(!game.command_history.can_undo());
            game.editor.selection.select(coin);
            assert_eq!(world.entities(), vec![coin]);
            assert_eq!(game.tool_selection(&world).unwrap(), before);
        }
    }

    #[test]
    fn a_new_child_invalidates_delete_and_cannot_be_orphaned() {
        use ecs::WorldHierarchyExt;
        let mut game = editor_game();
        let mut world = ecs::World::new();
        let parent = spawn_at(&mut world, Vec2::ZERO);
        game.editor.set_scene_path(Some("demo.scene.ron".into()));
        game.editor.selection.select(parent);
        let before = game.tool_selection(&world).unwrap();
        let child = spawn_at(&mut world, Vec2::ZERO);
        world.set_parent(child, parent).unwrap();
        let current = game.tool_selection(&world).unwrap();
        for target in [before, current] {
            assert!(!game.tool_edit(&mut world, &target, &engine_core::SceneEdit::Delete {}));
        }
        assert_eq!(world.get_parent(child), Some(parent));
        assert!(!game.command_history.can_undo());
    }
    ecs::define_component! {
        pub struct SceneToolCoordinates {
            pub cells: std::collections::HashMap<(u32,u32),u32> = std::collections::HashMap::new(),
        }
    }

    #[test]
    fn a_registered_component_that_cannot_be_serialized_blocks_deletion() {
        ecs::register_components(|registry| registry.register::<SceneToolCoordinates>());
        let mut game = editor_game();
        let mut world = ecs::World::new();
        let selected = spawn_at(&mut world, Vec2::ZERO);
        game.editor.set_scene_path(Some("demo.scene.ron".into()));
        game.editor.selection.select(selected);
        let mut coordinates = SceneToolCoordinates::default();
        coordinates.cells.insert((3, 5), 7);
        world.add_component(&selected, coordinates).unwrap();
        let before = game.tool_selection(&world).unwrap();
        assert_eq!(before["deletable"], false);
        assert!(!game.tool_edit(&mut world, &before, &engine_core::SceneEdit::Delete {}));
        assert_eq!(
            world.get::<SceneToolCoordinates>(selected).unwrap().cells[&(3, 5)],
            7
        );
        assert!(!game.command_history.can_undo());
    }

    #[test]
    fn scaling_a_body_resizes_absolute_bounds_and_offset_in_one_undo_step() {
        use physics::components::{Collider, ColliderShape};
        let mut game = editor_game();
        let mut world = ecs::World::new();
        let body = spawn_at(&mut world, Vec2::ZERO);
        game.editor.set_scene_path(Some("demo.scene.ron".into()));
        game.editor.selection.select(body);
        world.get_mut::<common::Transform2D>(body).unwrap().scale = Vec2::new(2., 1.);
        let mut collider = Collider::box_collider(80., 40.);
        collider.offset = Vec2::new(2., -3.);
        world.add_component(&body, collider.clone()).unwrap();
        let before = game.tool_selection(&world).unwrap();
        assert!(!game.tool_edit(
            &mut world,
            &before,
            &engine_core::SceneEdit::Scale {
                scale: [f32::MAX, 3.]
            }
        ));
        assert!(!game.command_history.can_undo());
        let edit = engine_core::SceneEdit::Scale { scale: [4., 3.] };
        assert!(edit.preview(&before).unwrap().contains("collider"));
        assert!(game.tool_edit(&mut world, &before, &edit));
        let updated = world.get::<Collider>(body).unwrap();
        assert_eq!(updated.offset, Vec2::new(4., -9.));
        assert_eq!(
            updated.shape,
            ColliderShape::Box {
                half_extents: Vec2::new(80., 60.)
            }
        );
        assert_eq!(
            world.get::<common::Transform2D>(body).unwrap().scale,
            Vec2::new(4., 3.)
        );
        assert!(game.command_history.undo(&mut world));
        assert_eq!(world.get::<Collider>(body), Some(&collider));
        assert_eq!(game.tool_selection(&world).unwrap(), before);
        assert!(!game.command_history.can_undo());
    }

    #[test]
    fn duplicate_rename_reports_the_same_warning_as_the_inspector() {
        let mut game = editor_game();
        let mut world = ecs::World::new();
        let coin = spawn_at(&mut world, Vec2::ZERO);
        let other = spawn_at(&mut world, Vec2::ZERO);
        world.add_component(&other, ecs::Name::new("Mint")).unwrap();
        game.editor.set_scene_path(Some("demo.scene.ron".into()));
        game.editor.selection.select(coin);
        let before = game.tool_selection(&world).unwrap();
        assert!(game.tool_edit(
            &mut world,
            &before,
            &engine_core::SceneEdit::Rename {
                name: "Mint".into()
            }
        ));
        let after = game.tool_selection(&world).unwrap();
        assert!(after["name_warning"]
            .as_str()
            .unwrap()
            .contains("ambiguous"));
    }
}
