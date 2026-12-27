//! What an entity wears, laid over its sprite.

use ecs::WornSprite;
use glam::Vec2;
use renderer::sprite::{Sprite, SpriteBatcher};

/// Append a fully transformed `wearer` with `worn` over him. It snaps to whole pixels by the wearer's own
/// position, or the two would round apart by a pixel as he moves.
pub(super) fn append_dressed_sprite(wearer: &Sprite, worn: &WornSprite, region: [f32; 4], batcher: &mut SpriteBatcher) {
    let mut gear = wearer.clone();
    gear.texture_handle = renderer::TextureHandle { id: worn.texture_handle };
    // A wearer is mirrored by his scale or by his region, and his gear and its offset with him.
    let mirror = Vec2::new(1.0_f32.copysign(wearer.tex_region[2]), 1.0_f32.copysign(wearer.tex_region[3]));
    gear.scale *= mirror;
    gear.position += Vec2::from_angle(wearer.rotation).rotate(worn.offset * gear.scale);
    gear.scale *= worn.size;
    gear.tex_region = region;
    gear.snap_anchor = Some(wearer.position);
    batcher.add_dressed(wearer, &gear);
}
