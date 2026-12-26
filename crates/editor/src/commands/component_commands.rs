//! Commands for adding and removing components on entities.

use std::any::Any;

use ecs::sprite_components::Sprite;
use ecs::{EntityId, World};

use crate::stored_component::{ComponentKind, ComponentRef, StoredComponent};

use super::{
    entity_is_alive, patch_changed_leaves, region_is_animation_driven, script_references_resolve,
    sync_active_sheet_sprite_uv, sync_inline_animation_uv, EditorCommand, Rebase,
    SheetReloadPatch, UnresolvedClipPolicy,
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
// ValidatedSibling
// ---------------------------------------------------------------------------

/// Sibling texture/sheet state validated when a whole-component write or add
/// ran, so `rebase_onto` can drop paused edits if Stop restores a different
/// sibling without needing a texture-path lookup closure.
#[derive(Debug, Clone, Default)]
struct ValidatedSibling {
    captured: bool,
    sprite_handle: Option<u32>,
    animation_sheet: Option<String>,
}

impl ValidatedSibling {
    fn capture(&mut self, world: &World, entity: EntityId) {
        self.captured = true;
        self.sprite_handle = world.get::<Sprite>(entity).map(|sprite| sprite.texture_handle);
        self.animation_sheet = world
            .get::<ecs::SpriteAnimation>(entity)
            .and_then(|animation| animation.sheet.clone());
    }

    fn capture_if_unset(&mut self, world: &World, entity: EntityId) {
        if !self.captured {
            self.capture(world, entity);
        }
    }

    fn patch_sheet_reload(&mut self, patch: &SheetReloadPatch<'_>) {
        if let Some((old_handle, new_handle)) = patch.filter_change {
            if self.sprite_handle == Some(old_handle) {
                self.sprite_handle = Some(new_handle);
            }
        }
    }

    fn matches_restored_world(
        &self,
        world: &World,
        entity: EntityId,
        candidate: &StoredComponent,
    ) -> bool {
        match candidate {
            StoredComponent::SpriteAnimation(animation) if animation.sheet.is_some() => {
                self.sprite_handle.is_some()
                    && world.get::<Sprite>(entity).map(|sprite| sprite.texture_handle)
                        == self.sprite_handle
            }
            StoredComponent::Sprite(_) => {
                match world
                    .get::<ecs::SpriteAnimation>(entity)
                    .and_then(|animation| animation.sheet.as_deref())
                {
                    None => true,
                    Some(restored_sheet) => {
                        self.animation_sheet.as_deref() == Some(restored_sheet)
                    }
                }
            }
            _ => true,
        }
    }
}

// ---------------------------------------------------------------------------
// AddComponentWithValueCommand
// ---------------------------------------------------------------------------

/// Command for adding a component with an explicit stored value (used when
/// pasting a copied component onto an entity that does not yet carry it).
///
/// When adding a `SpriteAnimation`, snapshots the target `Sprite`'s UV fields
/// immediately before applying so `undo` restores the manually authored region
/// instead of leaving the animation's frame behind.
pub struct AddComponentWithValueCommand {
    entity: EntityId,
    target: ComponentRef,
    initial: StoredComponent,
    /// Captured on undo so redo restores edits made after pasting.
    captured: Option<StoredComponent>,
    /// Target sprite snapshot taken before applying a `SpriteAnimation`.
    prior_sprite: Option<Sprite>,
    /// Whether the animation drove the sprite's region when `captured` was taken.
    region_was_driven: bool,
    validated_sibling: ValidatedSibling,
    display: String,
}

impl AddComponentWithValueCommand {
    pub fn new(
        entity: EntityId,
        target: ComponentRef,
        initial: StoredComponent,
        display: impl Into<String>,
    ) -> Self {
        Self {
            entity,
            target,
            initial,
            captured: None,
            prior_sprite: None,
            region_was_driven: false,
            validated_sibling: ValidatedSibling::default(),
            display: display.into(),
        }
    }

    /// Record the sibling texture handle and animation sheet validated before
    /// this command ran so rebase drops if Stop restores a different sibling.
    pub fn with_validated_sibling(mut self, world: &World, entity: EntityId) -> Self {
        self.validated_sibling.capture(world, entity);
        self
    }
}

impl EditorCommand for AddComponentWithValueCommand {
    fn execute(&mut self, world: &mut World) {
        self.validated_sibling.capture_if_unset(world, self.entity);
        let is_redo = self.captured.is_some();
        let value = self.captured.as_ref().unwrap_or(&self.initial);
        self.prior_sprite = matches!(value, StoredComponent::SpriteAnimation(_))
            .then(|| world.get::<Sprite>(self.entity).cloned())
            .flatten();
        value.apply_to(world, self.entity);
        if is_redo {
            sync_restored_component(world, self.entity, value, self.region_was_driven);
        } else {
            sync_for_stored_component(world, self.entity, value, UnresolvedClipPolicy::KeepWritten);
            sync_inline_animation_uv(world, self.entity);
        }
    }

    fn undo(&mut self, world: &mut World) {
        self.region_was_driven = region_is_animation_driven(world, self.entity);
        self.captured = self.target.capture(world, self.entity);
        self.target.remove(world, self.entity);
        if let (Some(prior), Some(sprite)) = (&self.prior_sprite, world.get_mut::<Sprite>(self.entity)) {
            sprite.tex_region = prior.tex_region;
            sprite.master_first_cell = prior.master_first_cell;
        }
    }

    fn rebase_onto(&mut self, world: &mut World) -> Rebase {
        if !entity_is_alive(world, self.entity)
            || self.target.is_present_on(world, self.entity)
            || crate::stored_component::ops::validate_component_world_state(
                world,
                self.entity,
                &self.initial,
                "paste",
            )
            .is_err()
            || !self
                .validated_sibling
                .matches_restored_world(world, self.entity, &self.initial)
        {
            return Rebase::DROP;
        }
        self.captured = None;
        self.prior_sprite = None;
        self.region_was_driven = false;
        Rebase::Apply
    }

    fn display_name(&self) -> &str {
        &self.display
    }

    fn patch_sheet_reload(&mut self, patch: &SheetReloadPatch<'_>) {
        patch.patch_stored_component(&mut self.initial);
        if let Some(captured) = &mut self.captured {
            patch.patch_stored_component(captured);
        }
        if let Some(prior_sprite) = &mut self.prior_sprite {
            patch.patch_sprite(prior_sprite, false, None);
        }
        self.validated_sibling.patch_sheet_reload(patch);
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
    /// Target sprite snapshot taken before replacing a `SpriteAnimation`.
    prior_sprite: Option<Sprite>,
    /// Whether the animation drove the sprite's region before `execute`.
    prior_region_was_driven: bool,
    /// Whole-component replacements (Reset / Paste) apply `self.new` verbatim
    /// on rebase and revalidate siblings against the restored world; command
    /// API `set` calls keep changed-leaf rebasing.
    whole_component: bool,
    validated_sibling: ValidatedSibling,
    name: String,
}

impl SetComponentValueCommand {
    /// `old` and `new` must store the same component type.
    pub fn new(entity: EntityId, old: StoredComponent, new: StoredComponent) -> Self {
        debug_assert_eq!(old.type_name(), new.type_name());
        let name = format!("Set {} (API)", new.type_name());
        Self {
            entity,
            old,
            new,
            prior_sprite: None,
            prior_region_was_driven: false,
            whole_component: false,
            validated_sibling: ValidatedSibling::default(),
            name,
        }
    }

    /// Build a discrete whole-component replacement (Reset or Paste) with a
    /// custom undo-history label.
    pub fn with_label(
        entity: EntityId,
        old: StoredComponent,
        new: StoredComponent,
        label: impl Into<String>,
    ) -> Self {
        debug_assert_eq!(old.type_name(), new.type_name());
        Self {
            entity,
            old,
            new,
            prior_sprite: None,
            prior_region_was_driven: false,
            whole_component: true,
            validated_sibling: ValidatedSibling::default(),
            name: label.into(),
        }
    }

    /// Record the sibling texture handle and animation sheet validated before
    /// this command ran so rebase drops if Stop restores a different sibling.
    pub fn with_validated_sibling(mut self, world: &World, entity: EntityId) -> Self {
        self.validated_sibling.capture(world, entity);
        self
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
        if self.whole_component {
            self.validated_sibling.capture_if_unset(world, self.entity);
        }
        self.prior_region_was_driven = region_is_animation_driven(world, self.entity);
        self.prior_sprite = matches!(self.new, StoredComponent::SpriteAnimation(_))
            .then(|| world.get::<Sprite>(self.entity).cloned())
            .flatten();
        let policy = self.unresolved_policy(world);
        self.new.apply_to(world, self.entity);
        sync_for_stored_component(world, self.entity, &self.new, policy);
        sync_inline_animation_uv(world, self.entity);
    }

    fn undo(&mut self, world: &mut World) {
        let policy = if matches!(self.old, StoredComponent::SpriteAnimation(_)) {
            UnresolvedClipPolicy::for_region(self.prior_region_was_driven)
        } else {
            self.unresolved_policy(world)
        };
        self.old.apply_to(world, self.entity);
        if let (Some(prior), Some(sprite)) = (&self.prior_sprite, world.get_mut::<Sprite>(self.entity)) {
            sprite.tex_region = prior.tex_region;
            sprite.master_first_cell = prior.master_first_cell;
        }
        sync_for_stored_component(world, self.entity, &self.old, policy);
    }

    fn rebase_onto(&mut self, world: &mut World) -> Rebase {
        let name = self.new.type_name().to_string();
        let Ok(Some(authored)) =
            crate::stored_component::capture_component_by_name(world, self.entity, &name)
        else {
            return Rebase::DROP;
        };
        let rebased = if self.whole_component {
            let mut candidate = self.new.clone();
            if let StoredComponent::SpriteTiling(tiling) = &mut candidate {
                tiling.normalize();
            }
            if crate::stored_component::ops::validate_component_world_state(
                world,
                self.entity,
                &candidate,
                "set",
            )
            .is_err()
                || !self
                    .validated_sibling
                    .matches_restored_world(world, self.entity, &candidate)
            {
                return Rebase::DROP;
            }
            candidate
        } else {
            let (Some(authored_value), Some(before), Some(after)) =
                (authored.value(), self.old.value(), self.new.value())
            else {
                return Rebase::DROP;
            };
            let patched = patch_changed_leaves(&authored_value, &before, &after);
            let Ok(mut candidate) =
                crate::stored_component::stored_component_from_json(&name, patched)
            else {
                return Rebase::DROP;
            };
            if let StoredComponent::SpriteTiling(tiling) = &mut candidate {
                tiling.normalize();
            }
            if !stored_script_references_resolve(&candidate, world) {
                return Rebase::DROP;
            }
            candidate
        };
        self.old = authored;
        self.new = rebased;
        self.prior_sprite = None;
        self.prior_region_was_driven = false;
        Rebase::Apply
    }

    fn display_name(&self) -> &str {
        &self.name
    }

    fn patch_sheet_reload(&mut self, patch: &SheetReloadPatch<'_>) {
        patch.patch_stored_component(&mut self.old);
        patch.patch_stored_component(&mut self.new);
        if let Some(prior_sprite) = &mut self.prior_sprite {
            patch.patch_sprite(prior_sprite, false, None);
        }
        self.validated_sibling.patch_sheet_reload(patch);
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
