//! Commands for adding and removing components on entities.

use std::any::Any;

use ecs::sprite_components::Sprite;
use ecs::{EntityId, World};

use crate::stored_component::{ComponentKind, ComponentRef, StoredComponent};

use super::{
    entity_is_alive, patch_changed_leaves, script_references_resolve, sync_active_sheet_sprite_uv,
    EditorCommand, Rebase, SheetReloadPatch, UnresolvedClipPolicy, region_is_animation_driven,
};

// ---------------------------------------------------------------------------
// AddComponentCommand
// ---------------------------------------------------------------------------

/// Command for adding a default component to an entity.
pub struct AddComponentCommand {
    entity: EntityId,
    target: ComponentRef,
    display: String,
    /// Captured on undo so that redo can restore modifications made between add and undo.
    captured: Option<StoredComponent>,
    /// Whether the animation drove the sprite's region when `captured` was taken.
    region_was_driven: bool,
}

impl AddComponentCommand {
    pub fn new(entity: EntityId, kind: ComponentKind) -> Self {
        Self::for_ref(entity, ComponentRef::Typed(kind))
    }

    pub fn dynamic(entity: EntityId, name: impl Into<String>) -> Self {
        Self::for_ref(entity, ComponentRef::Dynamic(name.into()))
    }

    fn for_ref(entity: EntityId, target: ComponentRef) -> Self {
        let display = format!("Add {}", target.display_name());
        Self {
            entity,
            target,
            display,
            captured: None,
            region_was_driven: false,
        }
    }
}

impl EditorCommand for AddComponentCommand {
    fn execute(&mut self, world: &mut World) {
        if let Some(ref stored) = self.captured {
            // Redo — restore the captured value.
            stored.apply_to(world, self.entity);
            sync_restored_component(world, self.entity, stored, self.region_was_driven);
        } else {
            // First execute — add default.
            self.target.add_default(world, self.entity);
        }
    }

    fn undo(&mut self, world: &mut World) {
        // Capture the component before removing it.
        self.region_was_driven = region_is_animation_driven(world, self.entity);
        self.captured = self.target.capture(world, self.entity);
        self.target.remove(world, self.entity);
    }

    fn rebase_onto(&mut self, world: &mut World) -> Rebase {
        if !entity_is_alive(world, self.entity) {
            return Rebase::DROP;
        }
        // Adding over a component the authored entity already has would
        // overwrite it with no before-image, and the undo would then strip
        // an authored component the user never removed.
        if self.target.is_present_on(world, self.entity) {
            return Rebase::DROP;
        }
        // The capture is the simulated value; redo re-adds the default.
        self.captured = None;
        Rebase::Apply
    }

    fn display_name(&self) -> &str {
        &self.display
    }

    fn patch_sheet_reload(&mut self, patch: &SheetReloadPatch<'_>) {
        if let Some(captured) = &mut self.captured {
            patch.patch_stored_component(captured);
        }
    }

    fn as_any(&self) -> &dyn Any { self }
    fn as_any_mut(&mut self) -> &mut dyn Any { self }
}

// ---------------------------------------------------------------------------
// RemoveComponentCommand
// ---------------------------------------------------------------------------

/// Command for removing a component from an entity.
pub struct RemoveComponentCommand {
    entity: EntityId,
    target: ComponentRef,
    display: String,
    /// Primary stored component.
    stored: Option<StoredComponent>,
    /// Extra component captured during RigidBody cascade (the Collider).
    cascade_stored: Option<StoredComponent>,
    /// Whether the animation drove the sprite's region when `stored` was taken.
    region_was_driven: bool,
}

impl RemoveComponentCommand {
    pub fn new(entity: EntityId, kind: ComponentKind) -> Self {
        Self::for_ref(entity, ComponentRef::Typed(kind))
    }

    pub fn dynamic(entity: EntityId, name: impl Into<String>) -> Self {
        Self::for_ref(entity, ComponentRef::Dynamic(name.into()))
    }

    fn for_ref(entity: EntityId, target: ComponentRef) -> Self {
        let display = format!("Remove {}", target.display_name());
        Self {
            entity,
            target,
            display,
            stored: None,
            cascade_stored: None,
            region_was_driven: false,
        }
    }
}

impl EditorCommand for RemoveComponentCommand {
    fn execute(&mut self, world: &mut World) {
        // Capture before removal.
        self.region_was_driven = region_is_animation_driven(world, self.entity);
        self.stored = self.target.capture(world, self.entity);

        // Handle RigidBody → Collider cascade (a collider without a rigid
        // body is meaningless in the physics system).
        if let Some(cascade_target) = self.target.cascade() {
            self.cascade_stored = cascade_target.capture(world, self.entity);
            cascade_target.remove(world, self.entity);
        }

        self.target.remove(world, self.entity);
    }

    fn undo(&mut self, world: &mut World) {
        if let Some(ref stored) = self.stored {
            stored.apply_to(world, self.entity);
        }
        if let Some(ref stored) = self.cascade_stored {
            stored.apply_to(world, self.entity);
        }
        if let Some(ref stored) = self.stored {
            sync_restored_component(world, self.entity, stored, self.region_was_driven);
        }
    }

    fn rebase_onto(&mut self, world: &mut World) -> Rebase {
        if !entity_is_alive(world, self.entity) || !self.target.is_present_on(world, self.entity) {
            return Rebase::DROP;
        }
        Rebase::Apply
    }

    fn display_name(&self) -> &str {
        &self.display
    }

    fn patch_sheet_reload(&mut self, patch: &SheetReloadPatch<'_>) {
        if let Some(stored) = &mut self.stored {
            patch.patch_stored_component(stored);
        }
        if let Some(cascade_stored) = &mut self.cascade_stored {
            patch.patch_stored_component(cascade_stored);
        }
    }

    fn as_any(&self) -> &dyn Any { self }
    fn as_any_mut(&mut self) -> &mut dyn Any { self }
}


// ---------------------------------------------------------------------------
// SetComponentValueCommand
// ---------------------------------------------------------------------------

/// Generic whole-component write used by the command API's `set` verb: the
/// old and new values are captured as [`StoredComponent`]s, so ANY registry
/// component works — including the ones without a typed `Set*Command`
/// (Camera, SpriteAnimation, Tilemap). Never merges: each
/// API `set` line is one discrete undo entry.
pub struct SetComponentValueCommand {
    entity: EntityId,
    old: StoredComponent,
    new: StoredComponent,
    name: String,
}

impl SetComponentValueCommand {
    /// `old` and `new` must store the same component type.
    pub fn new(entity: EntityId, old: StoredComponent, new: StoredComponent) -> Self {
        debug_assert_eq!(old.type_name(), new.type_name());
        let name = format!("Set {} (API)", new.type_name());
        Self { entity, old, new, name }
    }

    fn unresolved_policy(&self, world: &World) -> UnresolvedClipPolicy {
        if matches!(self.new, StoredComponent::SpriteAnimation(_)) {
            return UnresolvedClipPolicy::for_region(region_is_animation_driven(world, self.entity));
        }
        if let (StoredComponent::Sprite(old_sprite), StoredComponent::Sprite(new_sprite)) =
            (&self.old, &self.new)
        {
            if old_sprite.tex_region == new_sprite.tex_region {
                return world
                    .get::<Sprite>(self.entity)
                    .map_or(UnresolvedClipPolicy::KeepWritten, |sprite| {
                        UnresolvedClipPolicy::PreserveLive(sprite.tex_region)
                    });
            }
        }
        UnresolvedClipPolicy::KeepWritten
    }
}

impl EditorCommand for SetComponentValueCommand {
    fn execute(&mut self, world: &mut World) {
        let policy = self.unresolved_policy(world);
        self.new.apply_to(world, self.entity);
        sync_for_stored_component(world, self.entity, &self.new, policy);
    }

    fn undo(&mut self, world: &mut World) {
        let policy = self.unresolved_policy(world);
        self.old.apply_to(world, self.entity);
        sync_for_stored_component(world, self.entity, &self.old, policy);
    }

    fn rebase_onto(&mut self, world: &mut World) -> Rebase {
        let name = self.new.type_name().to_string();
        let Ok(Some(authored)) =
            crate::stored_component::capture_component_by_name(world, self.entity, &name)
        else {
            return Rebase::DROP;
        };
        let (Some(authored_value), Some(before), Some(after)) =
            (authored.value(), self.old.value(), self.new.value())
        else {
            return Rebase::DROP;
        };
        let patched = patch_changed_leaves(&authored_value, &before, &after);
        let Ok(mut rebased) = crate::stored_component::stored_component_from_json(&name, patched) else {
            return Rebase::DROP;
        };
        if let StoredComponent::SpriteTiling(tiling) = &mut rebased {
            tiling.normalize();
        }
        if !stored_script_references_resolve(&rebased, world) {
            return Rebase::DROP;
        }
        self.old = authored;
        self.new = rebased;
        Rebase::Apply
    }

    fn display_name(&self) -> &str {
        &self.name
    }

    fn patch_sheet_reload(&mut self, patch: &SheetReloadPatch<'_>) {
        patch.patch_stored_component(&mut self.old);
        patch.patch_stored_component(&mut self.new);
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}


/// Sync the active animation's UV after restoring a captured `Sprite` or `SpriteAnimation`.
fn sync_restored_component(
    world: &mut World,
    entity: EntityId,
    stored: &StoredComponent,
    region_was_driven: bool,
) {
    let policy = UnresolvedClipPolicy::for_region(region_was_driven);
    sync_for_stored_component(world, entity, stored, policy);
}

/// Sync the active animation's UV after writing a `Sprite` or `SpriteAnimation`.
fn sync_for_stored_component(
    world: &mut World,
    entity: EntityId,
    stored: &StoredComponent,
    policy: UnresolvedClipPolicy,
) {
    if matches!(stored, StoredComponent::Sprite(_) | StoredComponent::SpriteAnimation(_)) {
        sync_active_sheet_sprite_uv(world, entity, policy);
    }
}

/// [`script_references_resolve`] for a stored (type-erased) component.
fn stored_script_references_resolve(stored: &StoredComponent, world: &World) -> bool {
    match stored {
        StoredComponent::Scripts(scripts) => script_references_resolve(scripts, world),
        _ => true,
    }
}
