//! Entity CRUD operations for the editor.
//!
//! Pure functions operating on `&mut World` + `&mut Selection` with no UI
//! dependency — fully testable headlessly.

use ecs::sprite_components::{Name, Sprite};
use ecs::hierarchy::GlobalTransform2D;
use ecs::ui_components::{UiButton, UiLabel, UiPanel};
use ecs::{EntityId, World, WorldHierarchyExt};
use editor::Selection;
use glam::Vec2;
use physics::components::{Collider, RigidBody, RigidBodyType};

// Component add/remove and the add-component popup are driven by
// `editor::ComponentKind` — the registry in editor/src/stored_component.rs
// is the single source of truth for editor-visible component types.

/// Create a base entity with Transform2D, GlobalTransform2D, and Name, then select it.
fn create_base_entity(
    world: &mut World,
    selection: &mut Selection,
    position: Vec2,
    label: &str,
    counter: &mut u32,
) -> EntityId {
    *counter += 1;
    let entity = world.create_entity();
    world.add_component(&entity, common::Transform2D::new(position)).ok();
    world.add_component(&entity, GlobalTransform2D::default()).ok();
    world.add_component(&entity, Name::new(format!("{} {}", label, counter))).ok();
    selection.select(entity);
    entity
}

/// Create an empty entity with Transform2D, GlobalTransform2D, and Name.
pub fn create_empty_entity(
    world: &mut World,
    selection: &mut Selection,
    position: Vec2,
    counter: &mut u32,
) -> EntityId {
    create_base_entity(world, selection, position, "Entity", counter)
}

/// Create a sprite entity (empty + Sprite).
pub fn create_sprite_entity(
    world: &mut World,
    selection: &mut Selection,
    position: Vec2,
    counter: &mut u32,
) -> EntityId {
    let entity = create_base_entity(world, selection, position, "Sprite", counter);
    world.add_component(&entity, Sprite::new(0)).ok();
    entity
}

/// Create a camera entity (empty + Camera).
pub fn create_camera_entity(
    world: &mut World,
    selection: &mut Selection,
    position: Vec2,
    counter: &mut u32,
) -> EntityId {
    let entity = create_base_entity(world, selection, position, "Camera", counter);
    world.add_component(&entity, common::Camera::default()).ok();
    entity
}

/// Create a physics body entity (empty + Sprite + RigidBody + Collider).
pub fn create_physics_body(
    world: &mut World,
    selection: &mut Selection,
    position: Vec2,
    body_type: RigidBodyType,
    counter: &mut u32,
) -> EntityId {
    let type_label = match body_type {
        RigidBodyType::Static => "StaticBody",
        RigidBodyType::Dynamic => "DynamicBody",
        RigidBodyType::Kinematic => "KinematicBody",
    };
    let entity = create_base_entity(world, selection, position, type_label, counter);
    world.add_component(&entity, Sprite::new(0)).ok();
    world.add_component(&entity, RigidBody::default().with_body_type(body_type)).ok();
    world.add_component(&entity, Collider::default()).ok();
    entity
}

/// Create a UI entity: Name only — screen-space elements place themselves
/// via anchor + offset, so no Transform2D (a transform would suggest the
/// gizmo/world position matters, and it doesn't).
fn create_ui_entity<T: ecs::Component>(
    world: &mut World,
    selection: &mut Selection,
    label: &str,
    component: T,
    counter: &mut u32,
) -> EntityId {
    *counter += 1;
    let entity = world.create_entity();
    world.add_component(&entity, Name::new(format!("{} {}", label, counter))).ok();
    world.add_component(&entity, component).ok();
    selection.select(entity);
    entity
}

/// Create a UI label entity (Name + UiLabel, no Transform2D).
pub fn create_ui_label(
    world: &mut World,
    selection: &mut Selection,
    counter: &mut u32,
) -> EntityId {
    let label = UiLabel { text: "New Label".to_string(), ..Default::default() };
    create_ui_entity(world, selection, "UiLabel", label, counter)
}

/// Create a UI panel entity (Name + UiPanel, no Transform2D).
pub fn create_ui_panel(
    world: &mut World,
    selection: &mut Selection,
    counter: &mut u32,
) -> EntityId {
    create_ui_entity(world, selection, "UiPanel", UiPanel::default(), counter)
}

/// Create a UI button entity (Name + UiButton, no Transform2D).
pub fn create_ui_button(
    world: &mut World,
    selection: &mut Selection,
    counter: &mut u32,
) -> EntityId {
    let button = UiButton { text: "Button".to_string(), id: "button".to_string(), ..Default::default() };
    create_ui_entity(world, selection, "UiButton", button, counter)
}

/// Create an entity from an archetype. Every variant produces an entity.
pub fn create_archetype(
    archetype: editor::Archetype,
    world: &mut World,
    selection: &mut Selection,
    position: Vec2,
    counter: &mut u32,
) -> EntityId {
    use editor::Archetype;
    match archetype {
        Archetype::Empty => create_empty_entity(world, selection, position, counter),
        Archetype::Sprite => create_sprite_entity(world, selection, position, counter),
        Archetype::Camera => create_camera_entity(world, selection, position, counter),
        Archetype::StaticBody => create_physics_body(world, selection, position, RigidBodyType::Static, counter),
        Archetype::DynamicBody => create_physics_body(world, selection, position, RigidBodyType::Dynamic, counter),
        Archetype::KinematicBody => create_physics_body(world, selection, position, RigidBodyType::Kinematic, counter),
        Archetype::UiLabel => create_ui_label(world, selection, counter),
        Archetype::UiPanel => create_ui_panel(world, selection, counter),
        Archetype::UiButton => create_ui_button(world, selection, counter),
    }
}

/// Assign a texture and its default region to a Sprite in one undo entry.
/// Returns false (and records nothing) when the entity has no Sprite or the
/// texture is unchanged. Used by the asset browser's Assign button and drops.
pub fn assign_sprite_texture<'path>(
    world: &mut World,
    entity: EntityId,
    texture: editor::SpriteTexture,
    texture_path: impl Fn(u32) -> Option<&'path str>,
    history: &mut editor::CommandHistory,
) -> bool {
    let Some(old) = world.get::<Sprite>(entity).cloned() else {
        return false;
    };
    let mut new = old.clone();
    texture.assign_to(&mut new, texture_path(old.texture_handle));
    if old.texture_handle == new.texture_handle
        && old.tex_region == new.tex_region && old.master_first_cell == new.master_first_cell
    {
        return false;
    }
    if let Some(sprite) = world.get_mut::<Sprite>(entity) {
        *sprite = new.clone();
    }
    // Discrete assignments are discrete undo entries — no merging.
    history.push_already_executed(Box::new(editor::commands::SetSpriteCommand::new(
        entity, old, new, "texture_drop",
    )));
    true
}

/// Create a sprite entity showing a texture at `position`, named from
/// the asset's file stem, and record its creation for undo. Used when a
/// texture is dropped on empty viewport space.
pub fn create_sprite_entity_with_texture(
    world: &mut World,
    selection: &mut Selection,
    position: Vec2,
    texture: editor::SpriteTexture,
    name_stem: &str,
    counter: &mut u32,
    history: &mut editor::CommandHistory,
) -> EntityId {
    let entity = create_base_entity(world, selection, position, name_stem, counter);
    let mut sprite = Sprite::new(texture.handle);
    texture.assign_to(&mut sprite, None);
    world.add_component(&entity, sprite).ok();
    history.push_already_executed(Box::new(
        editor::commands::CreateEntityCommand::already_created(world, entity),
    ));
    entity
}

/// Every entity Ctrl+A selects — today all world entities, matching what
/// the hierarchy shows. This helper is the single place a future
/// editor-only-entity filter would go.
pub fn selectable_entities(world: &World) -> Vec<EntityId> {
    world.entities()
}

/// Selected entities with no selected ancestor — the set a multi-entity
/// drag or nudge operates on. Moving a parent already moves its children
/// through hierarchy propagation, so operating on a selected child of a
/// selected parent would double-move it.
///
/// Ordering contract: the current primary comes FIRST when it is a root
/// (it anchors grid snapping, so the anchor must be deterministic); the
/// remaining roots keep selection insertion order.
pub fn selection_roots(world: &World, selection: &Selection) -> Vec<EntityId> {
    let has_selected_ancestor = |entity: EntityId| {
        let mut current = world.get_parent(entity);
        while let Some(parent) = current {
            if selection.contains(parent) {
                return true;
            }
            current = world.get_parent(parent);
        }
        false
    };

    let mut roots: Vec<EntityId> = selection
        .selected()
        .filter(|&entity| !has_selected_ancestor(entity))
        .collect();
    if let Some(primary) = selection.primary() {
        if let Some(index) = roots.iter().position(|&e| e == primary) {
            let primary = roots.remove(index);
            roots.insert(0, primary);
        }
    }
    roots
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor::CommandHistory;

    #[test]
    fn test_world_factories_place_name_and_select_the_new_entity() {
        use editor::Archetype;
        let (mut world, mut selection, mut counter) = (World::new(), Selection::new(), 0);
        let position = Vec2::new(100.0, -50.0);
        let mut names = std::collections::HashSet::new();

        for archetype in Archetype::ALL {
            let entity = create_archetype(archetype, &mut world, &mut selection, position, &mut counter);

            assert_eq!(selection.primary(), Some(entity), "{:?}: selected", archetype);
            let name = world.get::<Name>(entity).map(|n| n.as_str().to_string()).expect("auto-named");
            assert!(names.insert(name.clone()), "auto-names are unique: {name}");

            let is_ui = matches!(archetype, Archetype::UiLabel | Archetype::UiPanel | Archetype::UiButton);
            if is_ui {
                assert!(world.get::<common::Transform2D>(entity).is_none(), "{:?}: no world transform", archetype);
                assert!(world.get::<GlobalTransform2D>(entity).is_none(), "{:?}: not pickable", archetype);
            } else {
                assert_eq!(
                    world.get::<common::Transform2D>(entity).map(|t| t.position),
                    Some(position),
                    "{:?}: spawned where asked",
                    archetype
                );
                assert!(world.get::<GlobalTransform2D>(entity).is_some(), "{:?}: pickable from frame one", archetype);
            }

            let has_sprite = matches!(
                archetype,
                Archetype::Sprite | Archetype::StaticBody | Archetype::DynamicBody | Archetype::KinematicBody
            );
            assert_eq!(world.get::<Sprite>(entity).is_some(), has_sprite, "{:?}: Sprite", archetype);

            let has_camera = matches!(archetype, Archetype::Camera);
            assert_eq!(world.get::<common::Camera>(entity).is_some(), has_camera, "{:?}: Camera", archetype);

            let body_type = match archetype {
                Archetype::StaticBody => Some(RigidBodyType::Static),
                Archetype::DynamicBody => Some(RigidBodyType::Dynamic),
                Archetype::KinematicBody => Some(RigidBodyType::Kinematic),
                _ => None,
            };
            assert_eq!(world.get::<RigidBody>(entity).map(|b| b.body_type), body_type, "{:?}: body", archetype);
            assert_eq!(world.get::<Collider>(entity).is_some(), body_type.is_some(), "{:?}: Collider", archetype);
        }
    }

    #[test]
    fn test_ui_factories_give_a_name_but_no_world_transform() {
        // Screen-space elements place themselves by anchor + offset; a
        // Transform2D would suggest the gizmo and world position matter.
        let (mut world, mut selection, mut counter) = (World::new(), Selection::new(), 0);

        let label = create_ui_label(&mut world, &mut selection, &mut counter);
        let panel = create_ui_panel(&mut world, &mut selection, &mut counter);
        let button = create_ui_button(&mut world, &mut selection, &mut counter);

        assert!(world.get::<UiLabel>(label).is_some());
        assert!(world.get::<UiPanel>(panel).is_some());
        assert!(world.get::<UiButton>(button).is_some());
        for entity in [label, panel, button] {
            assert!(world.get::<Name>(entity).is_some(), "UI entities are named");
            assert!(world.get::<common::Transform2D>(entity).is_none(), "no world transform");
            assert!(world.get::<GlobalTransform2D>(entity).is_none(), "never pickable in the viewport");
        }
        assert_eq!(selection.primary(), Some(button), "the last created is selected");
    }

    #[test]
    fn test_select_all_reaches_every_entity_sprite_or_not() {
        // Ctrl+A matches what the hierarchy shows: a camera-like entity
        // without a sprite is still selectable.
        let (mut world, mut selection, mut counter) = (World::new(), Selection::new(), 0);
        let sprite = create_sprite_entity(&mut world, &mut selection, Vec2::ZERO, &mut counter);
        let camera = create_camera_entity(&mut world, &mut selection, Vec2::ZERO, &mut counter);
        let bare = world.create_entity();

        let all = selectable_entities(&world);

        assert_eq!(all.len(), 3);
        for entity in [sprite, camera, bare] {
            assert!(all.contains(&entity), "{entity:?} is selectable");
        }
    }

    #[test]
    fn test_texture_assignment_records_one_undo_entry_and_skips_no_ops() {
        let (mut world, mut selection, mut counter) = (World::new(), Selection::new(), 0);
        let sprite = create_sprite_entity(&mut world, &mut selection, Vec2::ZERO, &mut counter);
        let bare = create_empty_entity(&mut world, &mut selection, Vec2::ZERO, &mut counter);
        let mut history = CommandHistory::new();

        let master = editor::SpriteTexture { handle: 7, first_cell: Some([0.0, 0.0, 0.25, 0.5]), is_master: true };
        assert!(assign_sprite_texture(&mut world, sprite, master, |_| None, &mut history));
        assert_eq!(world.get::<Sprite>(sprite).map(|s| s.texture_handle), Some(7));
        assert_eq!(world.get::<Sprite>(sprite).map(|s| s.tex_region), master.first_cell);
        assert!(history.undo(&mut world));
        assert_eq!(world.get::<Sprite>(sprite).map(|s| s.texture_handle), Some(0), "undo restores the old texture");
        assert_eq!(world.get::<Sprite>(sprite).unwrap().tex_region, [0.0, 0.0, 1.0, 1.0]);

        let original = editor::SpriteTexture { handle: 0, first_cell: None, is_master: false };
        assert!(!assign_sprite_texture(&mut world, sprite, original, |_| None, &mut history), "same handle is a no-op");
        assert!(!assign_sprite_texture(&mut world, bare, master, |_| None, &mut history), "no Sprite is a no-op");
        assert!(!history.can_undo(), "no-ops record nothing");
    }

    #[test]
    fn replacing_a_master_with_a_png_resets_the_crop_and_undo_restores_the_first_cell() {
        let mut world = World::new();
        let entity = world.create_entity();
        let master_region = [0.0, 0.0, 0.25, 1.0];
        let mut sprite = Sprite::new(7);
        sprite.tex_region = master_region;
        world.add_component(&entity, sprite).unwrap();
        let mut history = CommandHistory::new();
        let image = editor::SpriteTexture { handle: 8, first_cell: None, is_master: false };
        assert!(assign_sprite_texture(&mut world, entity, image, |_| Some("hero.ase"), &mut history));
        let assigned = world.get::<Sprite>(entity).unwrap();
        assert_eq!(assigned.texture_handle, 8);
        assert_eq!(assigned.tex_region, [0.0, 0.0, 1.0, 1.0]);
        assert!(history.undo(&mut world));
        assert_eq!(world.get::<Sprite>(entity).unwrap().tex_region, master_region);
    }

    #[test]
    fn test_texture_dropped_on_empty_space_spawns_an_undoable_named_sprite() {
        let (mut world, mut selection, mut counter) = (World::new(), Selection::new(), 0);
        let mut history = CommandHistory::new();
        let master = editor::SpriteTexture { handle: 9, first_cell: Some([0.0, 0.0, 0.25, 0.5]), is_master: true };

        let entity = create_sprite_entity_with_texture(
            &mut world, &mut selection, Vec2::new(50.0, -20.0), master, "crate", &mut counter, &mut history,
        );

        assert_eq!(world.get::<Sprite>(entity).map(|s| s.texture_handle), Some(9));
        assert_eq!(world.get::<Sprite>(entity).map(|s| s.tex_region), master.first_cell);
        assert_eq!(world.get::<common::Transform2D>(entity).map(|t| t.position), Some(Vec2::new(50.0, -20.0)));
        assert!(
            world.get::<Name>(entity).is_some_and(|n| n.as_str().starts_with("crate")),
            "named after the asset's file stem"
        );
        assert_eq!(selection.primary(), Some(entity));
        assert!(history.undo(&mut world));
        assert!(world.get::<Sprite>(entity).is_none(), "undo deletes the spawned entity");
    }
}
