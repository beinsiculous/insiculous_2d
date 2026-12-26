//! Reconcile live and history-stored sprite/animation data across a sheet reload.

use common::SheetGrid;
use ecs::sprite_components::{AnimationClip, Sprite, SpriteAnimation};
use ecs::{EntityId, World};

use crate::stored_component::StoredComponent;

/// Snapshot of a reloaded sprite sheet used to migrate live components and
/// undo/redo history entries together.
pub struct SheetReloadPatch<'a> {
    pub path: &'a str,
    pub handles: &'a [u32],
    pub filter_change: Option<(u32, u32)>,
    pub grid: SheetGrid,
    pub previous_grid: Option<SheetGrid>,
    pub cell_count: u32,
    pub clips: &'a [(String, AnimationClip)],
}

impl<'a> SheetReloadPatch<'a> {
    /// Update `animation` when it references this sheet, returning any clip warning.
    pub fn patch_animation(&self, animation: &mut SpriteAnimation) -> Option<String> {
        if animation.sheet.as_deref() != Some(self.path) {
            return None;
        }
        animation.grid = self.grid;
        animation.clips.clear();
        animation.clips.extend_from_slice(self.clips);
        reconcile_clip(animation)
    }

    /// Return the UV region `animation` should display when it references this sheet.
    pub fn animation_region(&self, animation: &SpriteAnimation) -> Option<[f32; 4]> {
        if animation.sheet.as_deref() != Some(self.path) {
            return None;
        }
        animation
            .current_uv()
            .or_else(|| animation.current_clip.as_ref().map(|_| self.grid.uv_rect(0)))
    }

    /// Read `(has_clip, animation_region)` from `entity`'s live `SpriteAnimation`, if any.
    pub fn animation_state_for(&self, world: &World, entity: EntityId) -> (bool, Option<[f32; 4]>) {
        let Some(animation) = world
            .get::<SpriteAnimation>(entity)
            .filter(|animation| animation.sheet.as_deref() == Some(self.path))
        else {
            return (false, None);
        };
        let has_clip = animation.current_clip.is_some();
        (has_clip, self.animation_region(animation))
    }

    /// Update `sprite` when its texture handle belongs to this sheet, returning any cell notice.
    pub fn patch_sprite(
        &self,
        sprite: &mut Sprite,
        has_clip: bool,
        animation_region: Option<[f32; 4]>,
    ) -> Option<String> {
        if !self.handles.contains(&sprite.texture_handle) {
            return None;
        }
        if let Some((old_handle, new_handle)) = self.filter_change {
            if sprite.texture_handle == old_handle {
                sprite.texture_handle = new_handle;
            }
        }
        if let Some(region) = animation_region {
            if sprite.master_first_cell.is_some() {
                sprite.master_first_cell = Some(self.grid.uv_rect(0));
            }
            sprite.tex_region = region;
            return None;
        }
        if has_clip {
            return None;
        }
        if sprite.master_first_cell == Some(sprite.tex_region) {
            sprite.use_master_first_cell(self.grid.uv_rect(0));
            return None;
        }
        if let Some(index) = self
            .previous_grid
            .and_then(|grid| cell_at_region(grid, sprite.tex_region))
        {
            if index < self.cell_count {
                sprite.tex_region = self.grid.uv_rect(index);
            } else {
                sprite.tex_region = self.grid.uv_rect(0);
                return Some(format!(
                    "cell {index} disappeared; the sprite now shows the first cell"
                ));
            }
        }
        None
    }

    /// Patch one isolated stored component snapshot without consulting live animation state.
    pub fn patch_stored_component(&self, stored: &mut StoredComponent) {
        match stored {
            StoredComponent::Sprite(sprite) => {
                self.patch_sprite(sprite, false, None);
            }
            StoredComponent::SpriteAnimation(animation) => {
                self.patch_animation(animation);
            }
            _ => {}
        }
    }

    /// Patch a whole captured entity's component list together so its `Sprite` sees
    /// the updated sibling `SpriteAnimation`.
    pub fn patch_stored_components(&self, components: &mut [StoredComponent]) {
        let mut animation_state = (false, None);
        for component in components.iter_mut() {
            if let StoredComponent::SpriteAnimation(animation) = component {
                if animation.sheet.as_deref() == Some(self.path) {
                    self.patch_animation(animation);
                    animation_state = (
                        animation.current_clip.is_some(),
                        self.animation_region(animation),
                    );
                }
            }
        }
        for component in components.iter_mut() {
            if let StoredComponent::Sprite(sprite) = component {
                self.patch_sprite(sprite, animation_state.0, animation_state.1);
            }
        }
    }
}

fn cell_at_region(grid: SheetGrid, region: [f32; 4]) -> Option<u32> {
    let size = grid.cell_uv_size();
    let column = (region[0] / size.x).round() as u32;
    let row = (region[1] / size.y).round() as u32;
    if column >= grid.cols || row >= grid.rows {
        return None;
    }
    let index = row.checked_mul(grid.cols)?.checked_add(column)?;
    (grid.uv_rect(index) == region).then_some(index)
}

fn reconcile_clip(animation: &mut SpriteAnimation) -> Option<String> {
    let clip_name = animation.current_clip.as_deref()?;
    let last_frame = animation
        .clips
        .iter()
        .find(|(name, _)| name == clip_name)
        .and_then(|(_, clip)| clip.frame_indices.len().checked_sub(1));
    let Some(last_frame) = last_frame else {
        animation.playing = false;
        animation.finished = false;
        animation.current_frame = 0;
        animation.time_accumulator = 0.0;
        return Some(format!(
            "clip '{clip_name}' is no longer in the sheet; the sprite shows the first cell"
        ));
    };
    if animation.current_frame <= last_frame {
        return None;
    }
    let was = animation.current_frame;
    animation.current_frame = last_frame;
    animation.time_accumulator = 0.0;
    Some(format!(
        "clip '{clip_name}' now has {} frame(s); its frame {was} clamped to {last_frame}",
        last_frame + 1
    ))
}

/// How `sync_active_sheet_sprite_uv` handles a linked-sheet `SpriteAnimation`
/// whose `current_clip` is set but unresolved (`current_uv() == None`).
#[derive(Clone, Copy)]
pub(crate) enum UnresolvedClipPolicy {
    /// Leave the written `Sprite.tex_region` untouched (explicit `tex_region` edits).
    KeepWritten,
    /// Preserve the live `Sprite.tex_region` from before this write (non-region `Sprite` edits).
    PreserveLive([f32; 4]),
    /// Fall back to `animation.grid.uv_rect(0)` (regions the animation was driving).
    FallbackToFirstCell,
}

impl UnresolvedClipPolicy {
    /// The policy for a restore or an animation write over a region that was, or was not, the
    /// animation's: its own region falls back with it, and one chosen by hand stays.
    pub(crate) fn for_region(animation_driven: bool) -> Self {
        if animation_driven {
            Self::FallbackToFirstCell
        } else {
            Self::KeepWritten
        }
    }
}

/// Whether `entity`'s sprite shows the region its linked-sheet animation gives it, the first
/// cell when the selected clip is gone. A region chosen by hand over a missing clip is not.
pub(crate) fn region_is_animation_driven(world: &World, entity: EntityId) -> bool {
    let (Some(sprite), Some(animation)) =
        (world.get::<Sprite>(entity), world.get::<SpriteAnimation>(entity))
    else {
        return false;
    };
    animation.sheet.is_some()
        && animation.current_clip.is_some()
        && (animation.current_uv().is_some() || sprite.tex_region == animation.grid.uv_rect(0))
}

/// After an isolated `Sprite` or `SpriteAnimation` write, re-sync `tex_region` and
/// `master_first_cell` when the entity runs a linked-sheet animation clip.
pub(crate) fn sync_active_sheet_sprite_uv(
    world: &mut World,
    entity: EntityId,
    unresolved: UnresolvedClipPolicy,
) {
    let active = world
        .get::<SpriteAnimation>(entity)
        .filter(|animation| animation.sheet.is_some() && animation.current_clip.is_some())
        .and_then(|animation| {
            let first_cell = animation.grid.uv_rect(0);
            let region = match animation.current_uv() {
                Some(region) => region,
                None => match unresolved {
                    UnresolvedClipPolicy::KeepWritten => return None,
                    UnresolvedClipPolicy::PreserveLive(live_region) => live_region,
                    UnresolvedClipPolicy::FallbackToFirstCell => first_cell,
                },
            };
            Some((first_cell, region))
        });
    if let (Some((first_cell, region)), Some(sprite)) = (active, world.get_mut::<Sprite>(entity)) {
        if sprite.master_first_cell.is_some() {
            sprite.master_first_cell = Some(first_cell);
        }
        sprite.tex_region = region;
    }
}

/// Preview the active frame of an inline (`sheet: None`) `SpriteAnimation` on execute.
pub(crate) fn sync_inline_animation_uv(world: &mut World, entity: EntityId) {
    let region = world
        .get::<SpriteAnimation>(entity)
        .filter(|animation| animation.sheet.is_none())
        .and_then(SpriteAnimation::current_uv);
    if let (Some(region), Some(sprite)) = (region, world.get_mut::<Sprite>(entity)) {
        sprite.tex_region = region;
    }
}
