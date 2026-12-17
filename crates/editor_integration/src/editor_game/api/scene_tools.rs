//! Resolve one selection on the frame thread. No caller-supplied command lines.
use super::*;
use editor::command_api::{EntityRef, PureWrite, Query};
use serde_json::{json, Value};

impl<G: Game> EditorGame<G> {
    pub(in crate::editor_game) fn inspect_selected(&self, world: &ecs::World) -> Option<Value> {
        if self.editor.play_state() != editor::EditorPlayState::Editing
            || self.editor.gizmo_has_priority()
            || self.api.batch.is_some()
            || self.stop_confirm.pending
            || self.scene_confirm.pending_action.is_some()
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
        Some(json!({"scene":scene, "epoch":self.api.scene_epoch, "entity":entity}))
    }

    pub(in crate::editor_game) fn move_selected(
        &mut self,
        world: &mut ecs::World,
        before: &Value,
        position: [f32; 2],
    ) -> bool {
        if !position.iter().all(|value| value.is_finite())
            || self.inspect_selected(world).as_ref() != Some(before)
            || before["entity"]["components"]["Transform2D"]["position"] == json!(position)
        {
            return false;
        }
        let Some(selected) = self.editor.selection.primary() else {
            return false;
        };
        let write = PureWrite::Set {
            entity: EntityRef::Id(selected.value()),
            component: "Transform2D".into(),
            patch: json!({"position":position}),
        };
        self.command_history.note_selection(&self.editor.selection);
        let play_state = self.editor.play_state();
        let mut context = command_api::write::WriteCtx {
            world,
            history: &mut self.command_history,
            selection: &mut self.editor.selection,
            play_state,
            batch: &mut self.api.batch,
            texture_known: &|_| false,
            song: &mut self.song,
        };
        command_api::write::run(&write, &mut context).is_ok()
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
}
