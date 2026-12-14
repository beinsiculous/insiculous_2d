//! Commands for property edits: gizmo drags and inspector field writes.

use std::any::Any;

use ecs::behavior::{Behavior, EntityTag};
use ecs::component_registry::ComponentMeta;
use ecs::sprite_components::{Name, Sprite, SpriteAnimation};
use ecs::ui_components::{UiButton, UiLabel, UiPanel};
use ecs::{EntityId, World};
use physics::components::{Collider, RigidBody};

use super::{
    patch_changed_leaves, script_references_resolve, sync_active_sheet_sprite_uv, EditorCommand,
    Rebase, SheetReloadPatch, UnresolvedClipPolicy,
};

// ---------------------------------------------------------------------------
// SetComponentCommand (inspector property edits & gizmo drags)
// ---------------------------------------------------------------------------

/// Whole-component write for one component type (inspector fields, gizmo drags).
/// Consecutive edits to the same entity AND the same `field_hint` merge into one undo
/// entry. Distinct `T`s are distinct types, so `downcast_ref::<Self>` keeps merge
/// isolation per component exactly as the macro-generated structs once did.
pub struct SetComponentCommand<T: ecs::Component + ComponentMeta + Clone + Send + serde::Serialize + serde::de::DeserializeOwned + 'static> {
    entity: EntityId,
    old: T,
    new: T,
    field_hint: &'static str,
    display: String,
}

impl<T: ecs::Component + ComponentMeta + Clone + Send + serde::Serialize + serde::de::DeserializeOwned + 'static> SetComponentCommand<T> {
    pub fn new(entity: EntityId, old: T, new: T, field_hint: &'static str) -> Self {
        Self {
            entity,
            old,
            new,
            field_hint,
            display: format!("Set {}", <T as ComponentMeta>::type_name()),
        }
    }

    fn sprite_unresolved_policy(&self, world: &World) -> UnresolvedClipPolicy {
        let (Some(old_sprite), Some(new_sprite)) = (
            (&self.old as &dyn Any).downcast_ref::<Sprite>(),
            (&self.new as &dyn Any).downcast_ref::<Sprite>(),
        ) else {
            return UnresolvedClipPolicy::KeepWritten;
        };
        if old_sprite.tex_region == new_sprite.tex_region {
            world
                .get::<Sprite>(self.entity)
                .map_or(UnresolvedClipPolicy::KeepWritten, |sprite| {
                    UnresolvedClipPolicy::PreserveLive(sprite.tex_region)
                })
        } else {
            UnresolvedClipPolicy::KeepWritten
        }
    }
}

impl<T: ecs::Component + ComponentMeta + Clone + Send + serde::Serialize + serde::de::DeserializeOwned + 'static> EditorCommand for SetComponentCommand<T> {
    fn execute(&mut self, world: &mut World) {
        let sprite_policy = self.sprite_unresolved_policy(world);
        if let Some(component) = world.get_mut::<T>(self.entity) {
            *component = self.new.clone();
        }
        if std::any::TypeId::of::<T>() == std::any::TypeId::of::<Sprite>() {
            sync_active_sheet_sprite_uv(world, self.entity, sprite_policy);
        } else if std::any::TypeId::of::<T>() == std::any::TypeId::of::<SpriteAnimation>() {
            sync_active_sheet_sprite_uv(
                world,
                self.entity,
                UnresolvedClipPolicy::FallbackToFirstCell,
            );
        }
    }

    fn undo(&mut self, world: &mut World) {
        let sprite_policy = self.sprite_unresolved_policy(world);
        if let Some(component) = world.get_mut::<T>(self.entity) {
            *component = self.old.clone();
        }
        if std::any::TypeId::of::<T>() == std::any::TypeId::of::<Sprite>() {
            sync_active_sheet_sprite_uv(world, self.entity, sprite_policy);
        } else if std::any::TypeId::of::<T>() == std::any::TypeId::of::<SpriteAnimation>() {
            sync_active_sheet_sprite_uv(
                world,
                self.entity,
                UnresolvedClipPolicy::FallbackToFirstCell,
            );
        }
    }

    fn display_name(&self) -> &str {
        &self.display
    }

    fn rebase_onto(&mut self, world: &mut World) -> Rebase {
        let Some(authored) = world.get::<T>(self.entity).cloned() else {
            return Rebase::DROP;
        };
        let (Ok(authored_value), Ok(before), Ok(after)) = (
            serde_json::to_value(&authored),
            serde_json::to_value(&self.old),
            serde_json::to_value(&self.new),
        ) else {
            return Rebase::DROP;
        };
        let patched = patch_changed_leaves(&authored_value, &before, &after);
        let Ok(mut rebased) = serde_json::from_value::<T>(patched) else {
            return Rebase::DROP;
        };
        if let Some(tiling) = (&mut rebased as &mut dyn Any).downcast_mut::<ecs::SpriteTiling>() {
            tiling.normalize();
        }
        if !script_references_resolve(&rebased, world) {
            return Rebase::DROP;
        }
        self.old = authored;
        self.new = rebased;
        Rebase::Apply
    }

    fn patch_sheet_reload(&mut self, patch: &SheetReloadPatch<'_>) {
        if (&self.old as &dyn Any).is::<Sprite>() {
            if let Some(old_sprite) = (&mut self.old as &mut dyn Any).downcast_mut::<Sprite>() {
                patch.patch_sprite(old_sprite, false, None);
            }
            if let Some(new_sprite) = (&mut self.new as &mut dyn Any).downcast_mut::<Sprite>() {
                patch.patch_sprite(new_sprite, false, None);
            }
            return;
        }
        if (&self.old as &dyn Any).is::<SpriteAnimation>() {
            if let Some(old_animation) =
                (&mut self.old as &mut dyn Any).downcast_mut::<SpriteAnimation>()
            {
                patch.patch_animation(old_animation);
            }
            if let Some(new_animation) =
                (&mut self.new as &mut dyn Any).downcast_mut::<SpriteAnimation>()
            {
                patch.patch_animation(new_animation);
            }
        }
    }

    fn try_merge(&mut self, other: &dyn EditorCommand) -> bool {
        match other.as_any().downcast_ref::<Self>() {
            Some(newer) if newer.entity == self.entity && newer.field_hint == self.field_hint => {
                self.new = newer.new.clone();
                true
            }
            _ => false,
        }
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// Gizmo drags are Transform2D sets under this hint: they merge with each other and
/// never with an inspector field edit ("position", "rotation", ...).
pub const GIZMO_FIELD_HINT: &str = "gizmo";

pub type SetTransformCommand = SetComponentCommand<common::Transform2D>;
pub type SetSpriteCommand = SetComponentCommand<Sprite>;
pub type SetRigidBodyCommand = SetComponentCommand<RigidBody>;
pub type SetColliderCommand = SetComponentCommand<Collider>;
pub type SetBehaviorCommand = SetComponentCommand<Behavior>;
pub type SetUiLabelCommand = SetComponentCommand<UiLabel>;
pub type SetUiPanelCommand = SetComponentCommand<UiPanel>;
pub type SetUiButtonCommand = SetComponentCommand<UiButton>;
pub type SetEntityTagCommand = SetComponentCommand<EntityTag>;
pub type SetScriptsCommand = SetComponentCommand<ecs::script::Scripts>;
pub type SetGridBackdropCommand = SetComponentCommand<ecs::GridBackdrop>;
pub type SetNameCommand = SetComponentCommand<Name>;


// ---------------------------------------------------------------------------
// RenameEntityCommand
// ---------------------------------------------------------------------------

/// Rename an entity from the hierarchy (F2): assigns or replaces its `Name`,
/// including entities that have none yet. Undo restores the prior state —
/// the old name, or no `Name` component at all.
pub struct RenameEntityCommand {
    entity: EntityId,
    old: Option<Name>,
    new: Name,
}

impl RenameEntityCommand {
    /// Capture the entity's current `Name` (if any) and the replacement.
    pub fn new(world: &World, entity: EntityId, new: Name) -> Self {
        Self { entity, old: world.get::<Name>(entity).cloned(), new }
    }
}

impl EditorCommand for RenameEntityCommand {
    fn execute(&mut self, world: &mut World) {
        world.add_component(&self.entity, self.new.clone()).ok();
    }

    fn undo(&mut self, world: &mut World) {
        match &self.old {
            Some(name) => {
                world.add_component(&self.entity, name.clone()).ok();
            }
            None => {
                world.remove_component::<Name>(&self.entity).ok();
            }
        }
    }

    fn rebase_onto(&mut self, world: &mut World) -> Rebase {
        if !super::entity_is_alive(world, self.entity) {
            return Rebase::DROP;
        }
        // The captured before-image is whatever the simulation left on the
        // entity; undo after Keep must restore the AUTHORED name.
        self.old = world.get::<Name>(self.entity).cloned();
        Rebase::Apply
    }

    fn display_name(&self) -> &str {
        "Rename Entity"
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}


// ---------------------------------------------------------------------------
// NudgeCommand
// ---------------------------------------------------------------------------

/// One arrow-key nudge of the selection roots.
///
/// OS key-repeat machine-guns `on_key_pressed`, so consecutive nudges over
/// the SAME entity set merge into one history entry (each keeps the first
/// `old` and adopts the latest `new`); the caller seals the entry with
/// `CommandHistory::break_merge()` on key release, giving one undo step per
/// key hold. Being a distinct type, it can never merge into a preceding
/// gizmo-drag entry.
pub struct NudgeCommand {
    /// Per entity: `(id, old_position, new_position)`
    moves: Vec<(EntityId, glam::Vec2, glam::Vec2)>,
}

impl NudgeCommand {
    pub fn new(moves: Vec<(EntityId, glam::Vec2, glam::Vec2)>) -> Self {
        Self { moves }
    }
}

impl EditorCommand for NudgeCommand {
    fn execute(&mut self, world: &mut World) {
        for (entity, _, new_pos) in &self.moves {
            if let Some(transform) = world.get_mut::<common::Transform2D>(*entity) {
                transform.position = *new_pos;
            }
        }
    }

    fn undo(&mut self, world: &mut World) {
        for (entity, old_pos, _) in &self.moves {
            if let Some(transform) = world.get_mut::<common::Transform2D>(*entity) {
                transform.position = *old_pos;
            }
        }
    }

    fn rebase_onto(&mut self, world: &mut World) -> Rebase {
        // A nudge is a DELTA, not a destination: replay it from wherever
        // the authored transform sits, not from the simulated pose.
        for (entity, old_position, new_position) in &mut self.moves {
            let Some(authored) = world.get::<common::Transform2D>(*entity) else {
                return Rebase::DROP;
            };
            let delta = *new_position - *old_position;
            *old_position = authored.position;
            *new_position = authored.position + delta;
        }
        Rebase::Apply
    }

    fn display_name(&self) -> &str {
        "Nudge"
    }

    fn try_merge(&mut self, other: &dyn EditorCommand) -> bool {
        if let Some(other) = other.as_any().downcast_ref::<NudgeCommand>() {
            let same_set = self.moves.len() == other.moves.len()
                && self
                    .moves
                    .iter()
                    .zip(&other.moves)
                    .all(|(a, b)| a.0 == b.0);
            if same_set {
                for (mine, theirs) in self.moves.iter_mut().zip(&other.moves) {
                    mine.2 = theirs.2;
                }
                return true;
            }
        }
        false
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
