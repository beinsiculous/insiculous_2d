//! What an entity wears, laid over its sprite.

use ecs::{EntityId, World, WornSprite, WornSprites};
use glam::Vec2;
use renderer::sprite::{Sprite, SpriteBatcher};

/// Append a fully transformed `sprite`, and over it whatever `entity` wears.
pub(super) fn append_sprite(world: &World, entity: EntityId, sprite: &Sprite, batcher: &mut SpriteBatcher) {
    let pieces = world.get::<WornSprite>(entity).into_iter().chain(world.get::<WornSprites>(entity).into_iter().flatten());
    let mut gear = pieces.filter_map(|worn| laid_over(sprite, worn)).peekable();
    if gear.peek().is_none() {
        batcher.add_sprite(sprite);
    } else {
        batcher.add_dressed(sprite, gear);
    }
}

/// `worn` as its `wearer` draws it, or `None` when it has no such cell. It snaps to whole pixels by the
/// wearer's own position, or the two would round apart by a pixel as he moves.
fn laid_over(wearer: &Sprite, worn: &WornSprite) -> Option<Sprite> {
    let mut gear = wearer.clone();
    gear.tex_region = worn.region(wearer.tex_region)?;
    gear.texture_handle = renderer::TextureHandle { id: worn.texture_handle };
    // A wearer is mirrored by his scale or by his region, and his gear and its offset with him.
    let mirror = Vec2::new(1.0_f32.copysign(wearer.tex_region[2]), 1.0_f32.copysign(wearer.tex_region[3]));
    gear.scale *= mirror;
    gear.position += Vec2::from_angle(wearer.rotation).rotate(worn.offset * gear.scale);
    gear.scale *= worn.size;
    gear.snap_anchor = Some(wearer.position);
    Some(gear)
}
