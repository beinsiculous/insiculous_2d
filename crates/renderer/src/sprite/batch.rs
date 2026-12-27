//! CPU-side sprite batching: grouping sprites by texture before GPU upload.

use std::collections::BTreeMap;

use glam::{Mat4, Vec2, Vec3, Vec4};

use crate::sprite::Sprite;
use crate::sprite_data::{Camera, SpriteInstance};
use crate::texture::TextureHandle;

/// The world → device-pixel map a frame's sprite origins are snapped through,
/// built from the camera that frame actually renders with.
///
/// Snapping is a *translation* of the sprite's origin, so it happens on the
/// CPU where the whole camera is available — the vertex shader sees a quad
/// corner and would have to reconstruct each sprite's origin to do the same.
struct PixelSnap {
    clip_from_world: Mat4,
    /// Only its linear part is used: a device-pixel correction is a direction,
    /// not a point.
    world_from_clip: Mat4,
    viewport: Vec2,
    /// The camera's own sub-pixel offset, snapped once and shared by every sprite: the
    /// device position of the world origin, moved to the nearest whole pixel. An odd
    /// viewport (a window the desktop resized to 599 tall) or a fractional camera puts
    /// every whole-pixel sprite exactly half a pixel off, and rounding each one on
    /// that knife-edge sends neighbours different ways as float error tips them — a
    /// seam across a tilemap. Sharing the camera's correction moves them all together.
    camera_correction: Vec2,
}

/// How far a world→device step may sit from whole pixels and still count as whole.
/// It absorbs float error in the camera's matrices; a real fractional scale inside it
/// (a trackpad's zoom can settle anywhere) drifts a 64 px tile by under a tenth of a
/// pixel, which no rounding can turn into a seam.
const WHOLE_FACTOR_TOLERANCE: f32 = 1e-3;

/// Whether one world unit along an axis moves a whole number of device pixels on each
/// device axis, and moves at all. An axis-aligned camera at an integer zoom, or one
/// turned a quarter, qualifies; any other turn does not — its steps are fractions of
/// a pixel on both device axes, and neighbours would round apart.
fn is_whole_step(device_step: Vec2) -> bool {
    let whole = device_step.round();
    whole != Vec2::ZERO && (device_step - whole).abs().max_element() <= WHOLE_FACTOR_TOLERANCE
}

impl PixelSnap {
    /// `None` when the camera cannot produce a sane map — a zero or
    /// non-finite viewport, or a projection that does not invert (a NaN in a
    /// scene-authored zoom) — and `None` when a world unit along either axis
    /// does not step a whole number of device pixels. Callers leave origins
    /// alone then.
    ///
    /// Snapping keeps neighbours abutting only when they all move by whole
    /// pixels together, which needs a whole factor: at a fractional one two
    /// abutting tiles round their origins apart while their widths stay
    /// fractional, and a line of clear colour opens between them (the editor's
    /// zoom, one wheel notch out, seamed The Food Pyramid's counter). Unsnapped,
    /// abutting quads share their edges exactly and rasterize without a gap.
    fn new(camera: &Camera) -> Option<Self> {
        let viewport = camera.viewport_size;
        if !(viewport.x > 0.0 && viewport.y > 0.0) {
            return None;
        }
        let clip_from_world = camera.view_projection_matrix();
        let world_from_clip = clip_from_world.inverse();
        if !clip_from_world.is_finite() || !world_from_clip.is_finite() {
            return None;
        }
        let mut snap = Self {
            clip_from_world,
            world_from_clip,
            viewport,
            camera_correction: Vec2::ZERO,
        };
        if !is_whole_step(snap.device_step(Vec2::X)) || !is_whole_step(snap.device_step(Vec2::Y)) {
            return None;
        }
        let origin_device = snap.device_of(Vec2::ZERO);
        snap.camera_correction = origin_device.round() - origin_device;
        Some(snap)
    }

    /// How far one step along `direction` in the world moves in device pixels, y up.
    ///
    /// Taken through the matrix's linear part alone: differencing two translated
    /// positions loses the step to float error once the camera is far from the origin
    /// (at x 32768.25 a unit measured 1.002 pixels), and snapping would switch off and
    /// on as a level scrolled.
    fn device_step(&self, direction: Vec2) -> Vec2 {
        let clip = self.clip_from_world * Vec4::new(direction.x, direction.y, 0.0, 0.0);
        Vec2::new(clip.x, clip.y) * 0.5 * self.viewport
    }

    /// Where a world position lands in device pixels, y up, before any snapping.
    fn device_of(&self, world: Vec2) -> Vec2 {
        let clip = self.clip_from_world * Vec4::new(world.x, world.y, 0.0, 1.0);
        (Vec2::new(clip.x, clip.y) * 0.5 + Vec2::splat(0.5)) * self.viewport
    }

    /// The world position `origin` is drawn at, moved to the whole device
    /// pixel nearest it.
    ///
    /// The device space here is y-up (clips mapped linearly), not the y-down
    /// space `Camera::world_to_screen` reports: the pixel lattice is the same
    /// either way, and the correction has to be measured in the same space it
    /// is applied in.
    fn snap(&self, origin: Vec2) -> Vec2 {
        let device = self.device_of(origin);
        // The camera's correction first, so a sprite on a whole world pixel is a whole
        // device pixel plus float noise — never a half, where rounding is arbitrary.
        let shifted = device + self.camera_correction;
        let correction_clip = (shifted.round() - device) * 2.0 / self.viewport;
        let correction_world =
            self.world_from_clip
                .transform_vector3(Vec3::new(correction_clip.x, correction_clip.y, 0.0));
        origin + Vec2::new(correction_world.x, correction_world.y)
    }
}

/// A batch of sprites using the same texture
#[derive(Debug, Clone)]
pub struct SpriteBatch {
    /// Texture handle for this batch
    pub texture_handle: TextureHandle,
    /// Sprite instances
    pub instances: Vec<SpriteInstance>,
    /// Whether this batch is sorted by depth
    pub sorted: bool,
    /// GPU scissor rect (`[x, y, w, h]` in physical surface pixels) applied
    /// when drawing this batch, or `None` for the pass default. Set by the
    /// UI batcher from `PushClipRect`/`PopClipRect`; game
    /// batches never carry a clip.
    pub clip: Option<[u32; 4]>,
}

impl SpriteBatch {
    /// Create a new sprite batch
    pub fn new(texture_handle: TextureHandle) -> Self {
        Self {
            texture_handle,
            instances: Vec::new(),
            sorted: false,
            clip: None,
        }
    }

    /// Add a sprite instance to the batch
    pub fn add_instance(&mut self, instance: SpriteInstance) {
        self.instances.push(instance);
        self.sorted = false;
    }

    /// Sort instances by depth (for proper alpha blending).
    ///
    /// Uses `total_cmp` so NaN depths sort deterministically instead of
    /// panicking.
    pub fn sort_by_depth(&mut self) {
        if !self.sorted {
            self.instances.sort_by(|a, b| a.depth.total_cmp(&b.depth));
            self.sorted = true;
        }
    }

    /// Get the number of instances
    pub fn len(&self) -> usize {
        self.instances.len()
    }

    /// Check if batch is empty
    pub fn is_empty(&self) -> bool {
        self.instances.is_empty()
    }

    /// Clear all instances
    pub fn clear(&mut self) {
        self.instances.clear();
        self.sorted = false;
    }
}

/// Sprite batcher for efficient rendering.
///
/// Batches are keyed by `(texture, clip)`: sprites sharing a texture AND
/// the active clip rect merge into one draw. Game rendering never sets a
/// clip, so its batching is identical to the old by-texture map; the UI
/// integration drives [`set_clip`](Self::set_clip) from its clip-rect
/// stack so clipped UI regions scissor on the GPU.
#[derive(Default)]
pub struct SpriteBatcher {
    /// Ordered, so that two frames of the same sprites hand their batches out alike.
    batches: BTreeMap<(TextureHandle, Option<[u32; 4]>), SpriteBatch>,
    /// Clip applied to sprites added from now on (a cursor, not a filter).
    current_clip: Option<[u32; 4]>,
    /// Dressed sprites added since the last clear, which number themselves by it.
    dressed_count: u32,
}

impl SpriteBatcher {
    /// Create a new sprite batcher
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the clip rect (physical surface pixels) applied to every sprite
    /// added after this call. `None` = unclipped (the default).
    pub fn set_clip(&mut self, clip: Option<[u32; 4]>) {
        self.current_clip = clip;
    }

    /// Add a sprite to the batcher
    pub fn add_sprite(&mut self, sprite: &Sprite) {
        self.add_instance(sprite, sprite.to_instance());
    }

    /// Add a sprite and what it wears, innermost first, at the wearer's depth. A pass's
    /// [`RunBuilder`](crate::sprite::RunBuilder) draws the gear straight after its wearer and in that
    /// order, so whatever covers him covers it too, though they are of different textures.
    pub fn add_dressed(&mut self, wearer: &Sprite, gear: impl IntoIterator<Item = Sprite>) {
        self.dressed_count += 1;
        self.add_layer(wearer, wearer.depth, 0);
        for (piece, layer) in gear.into_iter().zip(1..) {
            self.add_layer(&piece, wearer.depth, layer);
        }
    }

    fn add_layer(&mut self, sprite: &Sprite, depth: f32, layer: u32) {
        let mut instance = sprite.to_instance();
        (instance.depth, instance.dressed, instance.worn_layer) = (depth, self.dressed_count, layer);
        self.add_instance(sprite, instance);
    }

    fn add_instance(&mut self, sprite: &Sprite, instance: SpriteInstance) {
        let clip = self.current_clip;
        let batch = self.batches
            .entry((sprite.texture_handle, clip))
            .or_insert_with(|| {
                let mut batch = SpriteBatch::new(sprite.texture_handle);
                batch.clip = clip;
                batch
            });

        batch.add_instance(instance);
    }

    /// Move every sprite's origin onto the whole device pixel nearest it as
    /// seen through `camera`.
    ///
    /// Snapping the origin — not each corner — is what keeps pixel art crisp
    /// without tearing a row apart: at an integer world→device factor
    /// neighbouring sprites shift by the same whole number of pixels, so a
    /// tilemap stays gap-free. It is a no-op on a camera the map cannot be
    /// built from, and at a fractional factor, where snapping would seam a
    /// tilemap — so it is safe to leave on for a game the editor zooms.
    pub fn snap_origins(&mut self, camera: &Camera) {
        let Some(snap) = PixelSnap::new(camera) else {
            return;
        };
        for batch in self.batches.values_mut() {
            for instance in &mut batch.instances {
                let position = Vec2::from(instance.position);
                let anchor = if instance.has_snap_anchor != 0 {
                    Vec2::from(instance.snap_anchor)
                } else {
                    position
                };
                let snapped = snap.snap(anchor);
                instance.position = if position == anchor {
                    snapped.to_array()
                } else {
                    (position + (snapped - anchor)).to_array()
                };
                if instance.has_snap_anchor != 0 {
                    instance.snap_anchor = snapped.to_array();
                }
            }
        }
    }

    /// Sort all batches by depth
    pub fn sort_all_batches(&mut self) {
        for batch in self.batches.values_mut() {
            batch.sort_by_depth();
        }
    }

    /// Get all batches
    pub fn batches(&self) -> &BTreeMap<(TextureHandle, Option<[u32; 4]>), SpriteBatch> {
        &self.batches
    }

    /// The unclipped batch for a texture, if any — the common case for game
    /// rendering, where no clip is ever set.
    pub fn batch_for(&self, texture: TextureHandle) -> Option<&SpriteBatch> {
        self.batches.get(&(texture, None))
    }

    /// Clear all batches. Also resets the clip cursor, so an unbalanced
    /// push/pop in one frame can never leak a clip into the next.
    pub fn clear(&mut self) {
        for batch in self.batches.values_mut() {
            batch.clear();
        }
        self.current_clip = None;
        self.dressed_count = 0;
    }

    /// Discard all clip batches for a retired, single-use preview texture.
    #[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
    pub fn forget_preview(&mut self, handle: TextureHandle) {
        self.batches.retain(|(texture, _), _| *texture != handle);
    }

    /// Total instances across every texture and clip batch.
    pub fn sprite_count(&self) -> usize {
        self.batches.values().map(|batch| batch.len()).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sprite::fixtures::{batch_with, instance_at_depth};

    fn depths(batch: &SpriteBatch) -> Vec<f32> {
        batch.instances.iter().map(|instance| instance.depth).collect()
    }

    #[test]
    fn pixel_snapping_uses_the_current_position_of_an_ordinary_instance() {
        let texture = TextureHandle::WHITE;
        let mut batcher = SpriteBatcher::new();
        batcher.add_sprite(&Sprite::new(texture));
        let instance = &mut batcher.batches.get_mut(&(texture, None)).expect("batch").instances[0];
        instance.position = [10.6, -3.2];
        batcher.snap_origins(&Camera::new(Vec2::ZERO, Vec2::new(800.0, 600.0)));
        let position = batcher.batch_for(texture).expect("batch").instances[0].position;
        assert!((Vec2::from(position) - Vec2::new(11.0, -3.0)).length() < 0.0001);
    }

    // === SpriteBatch: depth order ===

    /// Alpha blending needs back-to-front order; `total_cmp` puts NaN last
    /// instead of panicking the way `partial_cmp().unwrap()` did.
    #[test]
    fn test_sort_by_depth_orders_ascending_with_nan_last() {
        let mut batch = batch_with(
            &[
                instance_at_depth(3.0),
                instance_at_depth(f32::NAN),
                instance_at_depth(1.0),
                instance_at_depth(2.0),
            ],
            TextureHandle::WHITE,
        );

        batch.sort_by_depth();

        let sorted = depths(&batch);
        assert_eq!(&sorted[..3], &[1.0, 2.0, 3.0]);
        assert!(sorted[3].is_nan(), "NaN sorts after every real depth, got {sorted:?}");
        assert!(batch.sorted);
    }

    /// The `sorted` flag is the whole point of the guard in `sort_by_depth`:
    /// a sorted batch is not re-sorted (mutating `instances` behind its back
    /// proves the skip), and only an add or a clear makes it dirty again.
    #[test]
    fn test_sorted_flag_skips_resort_until_an_add_or_clear() {
        let mut batch = batch_with(
            &[instance_at_depth(2.0), instance_at_depth(1.0)],
            TextureHandle::WHITE,
        );
        batch.sort_by_depth();

        batch.instances.swap(0, 1);
        batch.sort_by_depth();
        assert_eq!(depths(&batch), [2.0, 1.0], "a sorted batch must not re-sort");

        batch.add_instance(instance_at_depth(0.0));
        assert!(!batch.sorted, "an add dirties the flag");
        batch.sort_by_depth();
        assert_eq!(depths(&batch), [0.0, 1.0, 2.0]);

        batch.clear();
        assert!(!batch.sorted, "a clear dirties the flag");
        assert!(batch.is_empty());
    }

    // === SpriteBatcher: grouping ===

    /// The game path: no clip is ever set, so sprites group purely by
    /// texture and every batch is unclipped.
    #[test]
    fn test_sprites_group_into_one_unclipped_batch_per_texture() {
        let mut batcher = SpriteBatcher::new();
        let (one, two, three) = (
            TextureHandle { id: 1 },
            TextureHandle { id: 2 },
            TextureHandle { id: 3 },
        );

        for texture in [one, one, two, two, three] {
            batcher.add_sprite(&Sprite::new(texture));
        }

        assert_eq!(batcher.batches().len(), 3, "one batch per texture");
        assert_eq!(batcher.sprite_count(), 5);
        for (texture, expected) in [(one, 2), (two, 2), (three, 1)] {
            let batch = batcher.batch_for(texture).expect("a batch per texture");
            assert_eq!(batch.len(), expected, "sprites on texture {}", texture.id);
            assert_eq!(batch.texture_handle, texture);
            assert_eq!(batch.clip, None, "game batches never carry a clip");
        }
    }

    /// Two frames of the same sprites hand their batches out in the same order, however the
    /// sprites were added; an order that changed would swap two sprites at one depth.
    #[test]
    fn test_batches_come_in_one_order_whatever_order_their_sprites_were_added() {
        let order = |textures: &[u32]| {
            let mut batcher = SpriteBatcher::new();
            for &id in textures {
                batcher.add_sprite(&Sprite::new(TextureHandle { id }));
            }
            batcher.batches().keys().map(|(texture, _)| texture.id).collect::<Vec<_>>()
        };
        let forward: Vec<u32> = (1..=40).collect();
        let backward: Vec<u32> = (1..=40).rev().collect();
        assert_eq!(order(&backward), forward);
        assert_eq!(order(&forward), forward);
    }

    /// `sort_all_batches` is what `engine_core` calls once per frame; every
    /// group must come out depth-ordered, not just the first.
    #[test]
    fn test_sort_all_batches_orders_every_texture_group_by_depth() {
        let mut batcher = SpriteBatcher::new();
        let (one, two) = (TextureHandle { id: 1 }, TextureHandle { id: 2 });
        for (texture, depth) in [(one, 3.0), (one, 1.0), (two, 5.0), (two, 2.0)] {
            batcher.add_sprite(&Sprite::new(texture).with_depth(depth));
        }

        batcher.sort_all_batches();

        for (texture, expected) in [(one, [1.0, 3.0]), (two, [2.0, 5.0])] {
            let batch = batcher.batch_for(texture).expect("a batch per texture");
            assert_eq!(depths(batch), expected, "texture {}", texture.id);
            assert!(batch.sorted);
        }
    }

    // === SpriteBatcher: pixel snapping ===

    /// A sprite drawn at a fractional world position lands on a whole device
    /// pixel, and moves by less than one pixel to get there.
    #[test]
    fn test_snapped_origin_lands_on_a_whole_device_pixel_under_a_fractional_camera() {
        // A camera whose own position is fractional: the snap has to correct
        // for the camera, not just round the world position.
        let camera = Camera::new(Vec2::new(3.5, -7.25), Vec2::new(800.0, 600.0));
        let snap = PixelSnap::new(&camera).expect("a finite camera snaps");
        let origin = Vec2::new(12.34, -5.67);

        let snapped = snap.snap(origin);
        let device = camera.world_to_screen(snapped);
        assert!(
            (device.x - device.x.round()).abs() < 1e-2 && (device.y - device.y.round()).abs() < 1e-2,
            "expected whole device pixels, got {device:?}"
        );
        // Up to half a pixel for the camera's own fraction and half for the sprite's.
        assert!((device - camera.world_to_screen(origin)).length() < 1.5, "a snap moves by under a pixel per axis");

        // A camera that cannot be inverted leaves the origin where it is.
        let mut degenerate = camera.clone();
        degenerate.viewport_size = Vec2::new(0.0, 600.0);
        assert!(PixelSnap::new(&degenerate).is_none());
        degenerate.viewport_size = Vec2::new(800.0, 600.0);
        degenerate.zoom = f32::NAN;
        assert!(PixelSnap::new(&degenerate).is_none());
    }

    /// A window the desktop resized to an odd height puts every whole-pixel sprite
    /// exactly half a device pixel off. A column of abutting 64 px tiles must still
    /// abut after the snap — rounding each tile on its own knife-edge tore one seam
    /// across the court (Tong and frogger, 2026-09-15).
    #[test]
    fn test_a_column_of_tiles_stays_seamless_when_the_viewport_is_odd() {
        let camera = Camera::new(Vec2::ZERO, Vec2::new(800.0, 599.0));
        let snap = PixelSnap::new(&camera).expect("a finite camera snaps");
        let rows: Vec<f32> = (-4..=4).map(|k| 32.0 + 64.0 * k as f32).collect();
        let snapped: Vec<Vec2> = rows.iter().map(|&y| snap.snap(Vec2::new(0.0, y))).collect();
        for pair in snapped.windows(2) {
            let pitch = pair[1].y - pair[0].y;
            assert!((pitch - 64.0).abs() < 1e-3, "the tile pitch survives the snap: {pitch}");
        }
        for (row, point) in rows.iter().zip(&snapped) {
            let device = camera.world_to_screen(*point);
            assert!((device.y - device.y.round()).abs() < 1e-2, "row {row} lands on a whole pixel: {device:?}");
        }
    }

    /// Two sprites that abut exactly at an integer world→device factor stay
    /// gap-free: both origins move by the same whole number of pixels.
    #[test]
    fn test_two_abutting_sprites_at_an_integer_world_to_device_factor_stay_gap_free() {
        let camera = Camera::new(Vec2::ZERO, Vec2::new(800.0, 600.0));
        let mut batcher = SpriteBatcher::new();
        let texture = TextureHandle { id: 1 };
        for x in [0.4, 16.4] {
            batcher.add_sprite(
                &Sprite::new(texture)
                    .with_position(Vec2::new(x, 0.0))
                    .with_scale(Vec2::splat(16.0)),
            );
        }

        batcher.snap_origins(&camera);

        let instances = &batcher.batch_for(texture).expect("one batch").instances;
        let left = camera.world_to_screen(Vec2::from(instances[0].position));
        let right = camera.world_to_screen(Vec2::from(instances[1].position));
        assert!((left.x - left.x.round()).abs() < 1e-2, "the left origin is on a pixel");
        assert!((right.x - right.x.round()).abs() < 1e-2, "the right origin is on a pixel");
        assert!((right.x - left.x - 16.0).abs() < 1e-3, "the 16px pitch survives the snap");
    }

    /// Snapping needs a whole world→device factor: at 1 and at 2 the map is
    /// built, at the editor's one-notch zoom-out it is not, and a batch snapped
    /// through that camera keeps its origins exactly where they were — the row of
    /// 64 px tiles abuts as authored instead of seaming where two round apart.
    #[test]
    fn test_snapping_is_a_no_op_at_a_fractional_world_to_device_factor() {
        let mut camera = Camera::new(Vec2::new(3.5, -7.25), Vec2::new(1068.0, 751.0));
        for whole in [1.0, 2.0] {
            camera.zoom = whole;
            assert!(PixelSnap::new(&camera).is_some(), "a factor of {whole} snaps");
        }
        camera.zoom = 1.0 / 1.1;
        assert!(PixelSnap::new(&camera).is_none(), "a factor of 1/1.1 does not");
        camera.zoom = 0.5;
        assert!(PixelSnap::new(&camera).is_none(), "nor does a half: two world units share a pixel");

        let mut batcher = SpriteBatcher::new();
        let texture = TextureHandle { id: 1 };
        let origins: Vec<Vec2> = (-5..=5).map(|k| Vec2::new(32.0 + 64.0 * k as f32, 0.3)).collect();
        for origin in &origins {
            batcher.add_sprite(&Sprite::new(texture).with_position(*origin).with_scale(Vec2::splat(64.0)));
        }
        camera.zoom = 1.0 / 1.1;
        batcher.snap_origins(&camera);
        let instances = &batcher.batch_for(texture).expect("one batch").instances;
        for (instance, origin) in instances.iter().zip(&origins) {
            assert_eq!(Vec2::from(instance.position), *origin, "left where it was authored");
        }
    }

    #[test]
    fn test_a_whole_step_is_whole_on_both_device_axes_within_float_noise() {
        assert!(is_whole_step(Vec2::new(1.0, 0.0)) && is_whole_step(Vec2::new(0.0, -2.0)));
        assert!(is_whole_step(Vec2::new(3.0004, 0.0003)));
        assert!(!is_whole_step(Vec2::new(0.909, 0.0)) && !is_whole_step(Vec2::new(1.5, 0.0)));
        assert!(!is_whole_step(Vec2::new(0.5, 0.0)), "two world units share a pixel");
        let eighth_turn = std::f32::consts::FRAC_1_SQRT_2;
        assert!(!is_whole_step(Vec2::splat(eighth_turn)), "a turn of an eighth steps in fractions");
        assert!(!is_whole_step(Vec2::new(0.0004, 0.0)), "a step of no pixels is no factor to snap at");
    }

    /// Far from the origin the factor is still read exactly: a camera parked at
    /// x 32768.25 at zoom 1 snaps, as it does at the origin, so a scrolling level never
    /// toggles snapping as it pans.
    #[test]
    fn test_a_distant_camera_at_a_whole_zoom_still_snaps() {
        for x in [32768.25, 32769.0, -50000.75, 1.0e6 + 0.5] {
            let camera = Camera::new(Vec2::new(x, 1234.5), Vec2::new(800.0, 600.0));
            assert!(PixelSnap::new(&camera).is_some(), "a camera at x {x}, zoom 1, snaps");
        }
    }

    /// A camera turned a quarter still steps whole pixels, so it snaps; one turned an
    /// eighth steps fractions of a pixel on both axes, so it does not.
    #[test]
    fn test_a_turned_camera_snaps_only_at_a_quarter_turn() {
        let mut camera = Camera::new(Vec2::ZERO, Vec2::new(800.0, 600.0));
        camera.rotation = std::f32::consts::FRAC_PI_2;
        assert!(PixelSnap::new(&camera).is_some(), "a quarter turn keeps the lattice");
        camera.rotation = std::f32::consts::FRAC_PI_4;
        assert!(PixelSnap::new(&camera).is_none(), "an eighth turn leaves it");
    }

    /// Clipped UI: the same texture under two clip states is two
    /// draws, each carrying its own scissor.
    #[test]
    fn test_same_texture_under_two_clip_states_splits_into_two_batches() {
        let mut batcher = SpriteBatcher::new();
        let texture = TextureHandle { id: 1 };
        let clip = [10, 20, 100, 50];

        batcher.add_sprite(&Sprite::new(texture));
        batcher.set_clip(Some(clip));
        batcher.add_sprite(&Sprite::new(texture));
        batcher.add_sprite(&Sprite::new(texture));
        batcher.set_clip(None);
        batcher.add_sprite(&Sprite::new(texture));

        assert_eq!(batcher.batches().len(), 2, "same texture, two clip states");
        let unclipped = batcher.batch_for(texture).expect("the unclipped batch");
        assert_eq!((unclipped.len(), unclipped.clip), (2, None));
        let clipped = batcher
            .batches()
            .get(&(texture, Some(clip)))
            .expect("the clipped batch");
        assert_eq!((clipped.len(), clipped.clip), (2, Some(clip)));
    }

    /// An unbalanced push in one frame must not clip the next; the batches
    /// themselves stay allocated (emptied, not dropped) so a steady frame
    /// never reallocates.
    #[test]
    fn test_clear_resets_the_clip_cursor_and_keeps_batches_allocated() {
        let mut batcher = SpriteBatcher::new();
        let texture = TextureHandle { id: 1 };
        let clip = [0, 0, 10, 10];
        batcher.set_clip(Some(clip));
        batcher.add_sprite(&Sprite::new(texture));

        batcher.clear();
        batcher.add_sprite(&Sprite::new(texture));

        assert_eq!(batcher.sprite_count(), 1);
        let next_frame = batcher.batch_for(texture).expect("the new sprite is unclipped");
        assert_eq!((next_frame.len(), next_frame.clip), (1, None));
        let stale = batcher
            .batches()
            .get(&(texture, Some(clip)))
            .expect("kept, not dropped");
        assert!(stale.is_empty(), "cleared, not dropped");
    }
}
