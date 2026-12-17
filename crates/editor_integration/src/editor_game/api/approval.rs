//! Snapshot and compare on the frame thread so approval cannot race a GUI edit.
use super::*;
use editor::command_api::{EntityRef, PureWrite};
use serde_json::json;
use std::path::PathBuf;

#[derive(PartialEq)]
pub(in crate::editor_game) struct Target {
    scene: PathBuf,
    entity: ecs::EntityId,
    name: Option<String>,
}

impl Target {
    fn preview(&self) -> serde_json::Value {
        json!({
            "scene": self.scene,
            "id": self.entity.value(),
            "generation": self.entity.generation(),
            "before": self.name,
        })
    }
}

pub(super) enum Dispatch {
    Answer(String),
    Rename(Request),
}

impl<G: Game> EditorGame<G> {
    fn target(&self, world: &ecs::World, number: u64) -> Option<Target> {
        if self.editor.play_state() != editor::EditorPlayState::Editing
            || self.api.batch.is_some()
            || self.stop_confirm.pending
            || self.scene_confirm.pending_action.is_some()
        {
            return None;
        }
        let scene = self.editor.scene_path()?.to_owned();
        scene.to_str()?;
        let entity = EntityRef::Id(number).resolve(world).ok()?;
        let name = world
            .get::<ecs::Name>(entity)
            .map(|name| name.as_str().to_owned());
        Some(Target {
            scene,
            entity,
            name,
        })
    }

    // Only the immediately following line may consume a snapshot.
    pub(super) fn rename_request(&mut self, line: &str, world: &ecs::World) -> Option<Dispatch> {
        let pending = self.api.pending_rename.take();
        let refused = || {
            Dispatch::Answer(error_response(&ApiError::Refused(
                "Rename unavailable or stale. Preview again in a saved scene.".into(),
            )))
        };
        if let Some(number) = line.strip_prefix("inspect-rename ") {
            let Some(target) = number
                .parse()
                .ok()
                .and_then(|number| self.target(world, number))
            else {
                return Some(refused());
            };
            let response = ok_response(target.preview());
            self.api.pending_rename = Some(target);
            return Some(Dispatch::Answer(response));
        }
        let encoded = line.strip_prefix("apply-rename ")?;
        let (Some(target), Ok((preview, name))) = (
            pending,
            serde_json::from_str::<(serde_json::Value, String)>(encoded),
        ) else {
            return Some(refused());
        };
        let number = target.entity.value();
        if target.preview() != preview
            || name.is_empty()
            || name.trim() != name
            || name.len() > 128
            || !name
                .bytes()
                .all(|byte| byte.is_ascii_graphic() || byte == b' ')
            || self.target(world, number).as_ref() != Some(&target)
        {
            return Some(refused());
        }
        Some(Dispatch::Rename(Request::Write(WriteCmd::Pure(
            PureWrite::Rename {
                entity: EntityRef::Id(number),
                name,
            },
        ))))
    }
}

#[cfg(test)]
mod tests {
    use crate::editor_game::test_support::{api_line, assert_ok, editor_game};
    use ecs::{Name, World};

    fn approve(preview: &str) -> String {
        let response: serde_json::Value = serde_json::from_str(preview).unwrap();
        format!(r#"apply-rename [{},"New"]"#, response["data"])
    }

    #[test]
    fn approval_is_single_use_and_gui_undo_restores_the_original_name() {
        let mut game = editor_game();
        game.editor.set_scene_path(Some("first.scene.ron".into()));
        let mut world = World::new();
        let entity = world.create_entity();
        world.add_component(&entity, Name::new("Old")).unwrap();
        let inspect = format!("inspect-rename {}", entity.value());
        let preview = api_line(&mut game, &mut world, &inspect);
        let apply = approve(&preview);
        assert!(preview.contains(r#""before":"Old""#));
        assert!(!game.command_history.can_undo());
        assert_ok(&api_line(&mut game, &mut world, &apply));
        assert_eq!(world.get::<Name>(entity).unwrap().as_str(), "New");
        assert!(game.command_history.undo(&mut world));
        assert_eq!(world.get::<Name>(entity).unwrap().as_str(), "Old");
        assert!(api_line(&mut game, &mut world, &apply).contains("stale"));
        assert!(!game.command_history.can_undo());
    }

    #[test]
    fn scene_switch_or_changed_name_invalidates_the_snapshot() {
        let mut game = editor_game();
        game.editor.set_scene_path(Some("first.scene.ron".into()));
        let mut world = World::new();
        let entity = world.create_entity();
        let inspect = format!("inspect-rename {}", entity.value());
        let apply = approve(&api_line(&mut game, &mut world, &inspect));
        game.editor.set_scene_path(Some("second.scene.ron".into()));
        assert!(api_line(&mut game, &mut world, &apply).contains("stale"));
        assert_ok(&api_line(&mut game, &mut world, &inspect));
        assert!(api_line(&mut game, &mut world, &apply).contains("stale"));
        let apply = approve(&api_line(&mut game, &mut world, &inspect));
        world.add_component(&entity, Name::new("Manual")).unwrap();
        assert!(api_line(&mut game, &mut world, &apply).contains("stale"));
        assert_eq!(world.get::<Name>(entity).unwrap().as_str(), "Manual");
        assert!(!game.command_history.can_undo());
    }
}
