use std::any::Any;

use common::SheetGrid;
use ecs::{ClipStateMachine, EntityId, SpriteAnimation, World};

use super::{EditorCommand, Rebase};

/// An Inspector edit that leaves sidecar-owned data in the live component.
pub(crate) struct SetSpriteAnimationCommand {
    entity: EntityId,
    old: SpriteAnimation,
    new: SpriteAnimation,
    changes_autoplay: bool,
}

impl SetSpriteAnimationCommand {
    pub(crate) fn new(
        entity: EntityId,
        old: SpriteAnimation,
        new: SpriteAnimation,
        field_hint: &'static str,
    ) -> Self {
        Self {
            entity,
            old,
            new,
            changes_autoplay: field_hint == "autoplay",
        }
    }

    fn apply(&self, world: &mut World, before: &SpriteAnimation, after: &SpriteAnimation) {
        let driven_by_state_machine = world.get::<ClipStateMachine>(self.entity).is_some();
        if let Some(animation) = world.get_mut::<SpriteAnimation>(self.entity) {
            self.apply_fields(animation, before, after, driven_by_state_machine);
        }
    }

    fn apply_fields(
        &self,
        animation: &mut SpriteAnimation,
        before: &SpriteAnimation,
        after: &SpriteAnimation,
        driven_by_state_machine: bool,
    ) -> (bool, bool) {
        if animation.sheet != before.sheet {
            return (false, false);
        }
        let mut grid_applied = false;
        if animation.sheet.is_none() && before.grid != after.grid {
            let cols = if before.grid.cols != after.grid.cols {
                after.grid.cols
            } else {
                animation.grid.cols
            };
            let rows = if before.grid.rows != after.grid.rows {
                after.grid.rows
            } else {
                animation.grid.rows
            };
            let grid = if (cols, rows) == (after.grid.cols, after.grid.rows) {
                after.grid
            } else {
                SheetGrid::new(cols, rows)
            };
            if cols.checked_mul(rows).is_some() && frame_outside_grid(animation, grid).is_none() {
                animation.grid = grid;
                grid_applied = true;
            }
        }
        let autoplay_applied =
            self.changes_autoplay && !driven_by_state_machine && restore_playback(animation, after);
        (grid_applied, autoplay_applied)
    }
}

impl EditorCommand for SetSpriteAnimationCommand {
    fn execute(&mut self, world: &mut World) {
        self.apply(world, &self.old, &self.new);
    }

    fn undo(&mut self, world: &mut World) {
        self.apply(world, &self.new, &self.old);
    }

    fn display_name(&self) -> &str {
        "Set SpriteAnimation"
    }

    fn rebase_onto(&mut self, world: &mut World) -> Rebase {
        let Some(authored) = world.get::<SpriteAnimation>(self.entity) else {
            return Rebase::DROP;
        };
        let mut rebased = authored.clone();
        let driven_by_state_machine = world.get::<ClipStateMachine>(self.entity).is_some();
        let (grid_applied, autoplay_applied) =
            self.apply_fields(&mut rebased, &self.old, &self.new, driven_by_state_machine);
        if !grid_applied && !autoplay_applied {
            return Rebase::DROP;
        }
        self.changes_autoplay = autoplay_applied;
        self.old = authored.clone();
        self.new = rebased;
        Rebase::Apply
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// A clip frame that would become unreachable with the proposed grid.
pub(crate) fn frame_outside_grid(
    animation: &SpriteAnimation,
    grid: SheetGrid,
) -> Option<(&str, u32)> {
    let cells = grid.cell_count();
    animation.clips.iter().find_map(|(name, clip)| {
        let frame = clip
            .frame_indices
            .iter()
            .copied()
            .find(|&frame| frame >= cells)?;
        Some((name.as_str(), frame))
    })
}

fn restore_playback(animation: &mut SpriteAnimation, after: &SpriteAnimation) -> bool {
    let Some(name) = after.current_clip.as_deref() else {
        animation.stop();
        return true;
    };
    let Some((_, clip)) = animation
        .clips
        .iter()
        .find(|(candidate, _)| candidate == name)
    else {
        return false;
    };
    let last_frame = clip.frame_indices.len().saturating_sub(1);
    animation.current_clip = after.current_clip.clone();
    animation.current_frame = after.current_frame.min(last_frame);
    animation.playing = after.playing;
    animation.time_accumulator = after.time_accumulator;
    animation.finished = after.finished;
    true
}
