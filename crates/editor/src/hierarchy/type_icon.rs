//! The icon a hierarchy row carries before its name, telling what the entity is.

use ecs::{Camera, EntityId, GridBackdrop, SoundEmitter, Sprite, Tilemap, UiButton, UiLabel, UiPanel, World};

use physics::components::{Collider, RigidBody};

use super::ROW_HEIGHT;
use crate::icons::{draw_icon, Icon};
use crate::layout::GAP;
use crate::theme::EditorTheme;

const TYPE_ICON_SIZE: f32 = 16.0;
const TYPE_ICON_WEIGHT: f32 = 1.25;
/// Width a row gives its icon, the gap before the name included.
pub(super) const TYPE_ICON_COLUMN: f32 = TYPE_ICON_SIZE + GAP;

/// What `entity` is, by the component that says most about it: a camera first, then what
/// it draws, then what it plays, then that it collides.
pub(super) fn entity_icon(world: &World, entity: EntityId) -> Icon {
    if world.get::<Camera>(entity).is_some() {
        Icon::CameraEntity
    } else if world.get::<UiLabel>(entity).is_some()
        || world.get::<UiPanel>(entity).is_some()
        || world.get::<UiButton>(entity).is_some()
    {
        Icon::InterfaceEntity
    } else if world.get::<Sprite>(entity).is_some() || world.get::<Tilemap>(entity).is_some() {
        Icon::SpriteEntity
    } else if world.get::<SoundEmitter>(entity).is_some() {
        Icon::SoundEntity
    } else if world.get::<GridBackdrop>(entity).is_some() {
        Icon::BackdropEntity
    } else if world.get::<RigidBody>(entity).is_some() || world.get::<Collider>(entity).is_some() {
        Icon::BodyEntity
    } else {
        Icon::PlainEntity
    }
}

/// Draw a row's type icon at `x` and return where its name starts.
pub(super) fn draw_type_icon(ui: &mut ui::UIContext, theme: &EditorTheme, icon: Icon, x: f32, y: f32) -> f32 {
    let bounds = ui::Rect::new(x, y + (ROW_HEIGHT - TYPE_ICON_SIZE) / 2.0, TYPE_ICON_SIZE, TYPE_ICON_SIZE);
    draw_icon(ui, icon, bounds, theme.text_secondary, TYPE_ICON_WEIGHT);
    x + TYPE_ICON_COLUMN
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entity_wears_the_icon_of_its_most_telling_component() {
        let mut world = World::new();
        let plain = world.create_entity();
        let sprite = world.create_entity();
        world.add_component(&sprite, Sprite::new(0)).expect("a live entity");
        world.add_component(&sprite, SoundEmitter::default()).expect("a live entity");
        let camera = world.create_entity();
        world.add_component(&camera, Camera::default()).expect("a live entity");
        world.add_component(&camera, Sprite::new(0)).expect("a live entity");
        let sound = world.create_entity();
        world.add_component(&sound, SoundEmitter::default()).expect("a live entity");
        let wall = world.create_entity();
        world.add_component(&wall, Collider::default()).expect("a live entity");
        let backdrop = world.create_entity();
        world.add_component(&backdrop, GridBackdrop::default()).expect("a live entity");

        assert_eq!(entity_icon(&world, wall), Icon::BodyEntity);
        assert_eq!(entity_icon(&world, backdrop), Icon::BackdropEntity);
        assert_eq!(entity_icon(&world, plain), Icon::PlainEntity);
        assert_eq!(entity_icon(&world, sprite), Icon::SpriteEntity);
        assert_eq!(entity_icon(&world, camera), Icon::CameraEntity);
        assert_eq!(entity_icon(&world, sound), Icon::SoundEntity);
    }
}
