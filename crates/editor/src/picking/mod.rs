//! Entity picking for the scene viewport.
//!
//! Handles click-to-select and rectangle selection for entities in the scene.
//! Projects the same bounds for click, marquee, hover, and outline drawing.

use std::cmp::Ordering;

use ecs::{EntityId, UiAnchor};
use glam::Vec2;

use crate::viewport::SceneViewport;

mod geometry;
pub(crate) use geometry::OrientedBounds;

const HANDLE_HALF_SIZE_POINTS: f32 = 5.0;

/// An axis-aligned bounding box in world coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AABB {
    /// Minimum corner (bottom-left in world coords)
    pub min: Vec2,
    /// Maximum corner (top-right in world coords)
    pub max: Vec2,
}

impl AABB {
    /// Create a new AABB from min and max corners.
    pub fn new(min: Vec2, max: Vec2) -> Self {
        Self { min, max }
    }

    /// Create an AABB from center and half-extents.
    pub fn from_center_half_extents(center: Vec2, half_extents: Vec2) -> Self {
        Self {
            min: center - half_extents,
            max: center + half_extents,
        }
    }

    /// Create an AABB from position and size.
    pub fn from_position_size(position: Vec2, size: Vec2) -> Self {
        let half = size * 0.5;
        Self::from_center_half_extents(position, half)
    }

    /// Get the center of the AABB.
    pub fn center(&self) -> Vec2 {
        (self.min + self.max) * 0.5
    }

    /// Get the size (width, height) of the AABB.
    pub fn size(&self) -> Vec2 {
        self.max - self.min
    }

    /// Check if a point is inside the AABB.
    pub fn contains_point(&self, point: Vec2) -> bool {
        point.x >= self.min.x
            && point.x <= self.max.x
            && point.y >= self.min.y
            && point.y <= self.max.y
    }

    /// Check if this AABB intersects another AABB.
    pub fn intersects(&self, other: &AABB) -> bool {
        self.min.x <= other.max.x
            && self.max.x >= other.min.x
            && self.min.y <= other.max.y
            && self.max.y >= other.min.y
    }

    /// Expand the AABB by a margin on all sides.
    pub fn expand(&self, margin: f32) -> Self {
        Self {
            min: self.min - Vec2::splat(margin),
            max: self.max + Vec2::splat(margin),
        }
    }
}

/// Data needed for picking an entity.
#[derive(Debug, Clone)]
pub struct PickableEntity {
    /// Entity ID
    pub entity_id: EntityId,
    /// Center of a sprite or origin handle in world coordinates.
    pub position: Vec2,
    /// Sprite size in world units. Handles have a fixed size on screen.
    pub size: Vec2,
    /// Sprite depth for sorting (higher = in front).
    pub depth: f32,
    shape: PickShape,
}

#[derive(Debug, Clone)]
enum PickShape {
    Sprite { rotation: f32 },
    Origin,
    Hud { anchor: UiAnchor, offset_points: Vec2 },
}

impl PickableEntity {
    /// Create a pickable sprite before optional rotation.
    pub fn new(entity_id: EntityId, position: Vec2, size: Vec2, depth: f32) -> Self {
        Self {
            entity_id,
            position,
            size,
            depth,
            shape: PickShape::Sprite { rotation: 0.0 },
        }
    }

    /// Orient the sprite's bounds by its world rotation in radians.
    pub fn with_rotation(mut self, rotation: f32) -> Self {
        if let PickShape::Sprite { rotation: sprite_rotation } = &mut self.shape {
            *sprite_rotation = rotation;
        }
        self
    }

    /// Create an editor handle at a world entity's transform origin.
    pub fn origin_handle(entity_id: EntityId, position: Vec2) -> Self {
        Self { entity_id, position, size: Vec2::ZERO, depth: 0.0, shape: PickShape::Origin }
    }

    /// Create an editor handle at a HUD element's viewport anchor and offset in points.
    pub fn hud_handle(entity_id: EntityId, anchor: UiAnchor, offset_points: Vec2) -> Self {
        Self {
            entity_id,
            position: Vec2::ZERO,
            size: Vec2::ZERO,
            depth: 0.0,
            shape: PickShape::Hud { anchor, offset_points },
        }
    }

    pub(crate) fn is_sprite(&self) -> bool {
        matches!(self.shape, PickShape::Sprite { .. })
    }

    /// World bounds for camera framing. A HUD handle has no world position.
    pub fn world_bounds(&self) -> Option<AABB> {
        self.world_box().map(OrientedBounds::envelope)
    }

    fn world_box(&self) -> Option<OrientedBounds> {
        let rotation = match self.shape {
            PickShape::Sprite { rotation } => rotation,
            PickShape::Origin => 0.0,
            PickShape::Hud { .. } => return None,
        };
        let bounds = OrientedBounds::new(self.position, self.size, rotation);
        bounds.is_finite().then_some(bounds)
    }

    pub(crate) fn screen_bounds(&self, viewport: &SceneViewport) -> Option<OrientedBounds> {
        let handle_size = Vec2::splat(2.0 * HANDLE_HALF_SIZE_POINTS);
        let bounds = match self.shape {
            PickShape::Sprite { rotation } => OrientedBounds::new(
                viewport.world_to_screen(self.position),
                self.size * viewport.camera_zoom(),
                -rotation,
            ),
            PickShape::Origin => {
                OrientedBounds::new(viewport.world_to_screen(self.position), handle_size, 0.0)
            }
            PickShape::Hud { anchor, offset_points } => {
                let area = viewport.viewport_bounds();
                if area.width <= 0.0 || area.height <= 0.0 || !offset_points.is_finite() {
                    return None;
                }
                let anchor = ecs::resolve_anchored_pos(anchor, offset_points, Vec2::ZERO, area.size());
                let inset = Vec2::splat(HANDLE_HALF_SIZE_POINTS).min(area.size() * 0.5);
                let center = area.position() + anchor.clamp(inset, area.size() - inset);
                OrientedBounds::new(center, handle_size, 0.0)
            }
        };
        bounds.is_finite().then_some(bounds)
    }

    pub(crate) fn front_first(&self, other: &Self) -> Ordering {
        other.is_sprite().cmp(&self.is_sprite())
            .then_with(|| other.depth.total_cmp(&self.depth))
            .then_with(|| self.entity_id.value().cmp(&other.entity_id.value()))
    }
}

/// Result of a pick operation.
#[derive(Debug, Clone, Default)]
pub struct PickResult {
    /// Entities hit by the pick (sorted by depth, front to back)
    pub hits: Vec<EntityId>,
}

impl PickResult {
    /// Get the topmost (front) entity hit.
    pub fn topmost(&self) -> Option<EntityId> {
        self.hits.first().copied()
    }

    /// Check if any entities were hit.
    pub fn is_empty(&self) -> bool {
        self.hits.is_empty()
    }

    /// Number of entities hit.
    pub fn len(&self) -> usize {
        self.hits.len()
    }
}

/// Handles entity picking in the scene viewport.
#[derive(Debug, Clone)]
pub struct EntityPicker {
    /// Margin added to click bounds for easier picking, in physical pixels.
    pub pick_margin: f32,
    /// Index for cycling through overlapping entities on repeated clicks
    cycle_index: usize,
    /// Last pick position (for cycle detection)
    last_pick_pos: Option<Vec2>,
    /// Front-to-back hits from the last click, before cycling.
    last_hit_stack: Vec<EntityId>,
    /// Primary after the last click was applied, possibly with selection modifiers.
    last_click_primary: Option<EntityId>,
    /// Distance threshold for considering a click at the same position
    same_position_threshold: f32,
}

impl Default for EntityPicker {
    fn default() -> Self {
        Self::new()
    }
}

impl EntityPicker {
    /// Create a new entity picker.
    pub fn new() -> Self {
        Self {
            pick_margin: 2.0,
            cycle_index: 0,
            last_pick_pos: None,
            last_hit_stack: Vec::new(),
            last_click_primary: None,
            same_position_threshold: 5.0,
        }
    }

    /// Pick entities at a screen position when one UI point is one pixel.
    pub fn pick_at_screen_pos(
        &mut self,
        viewport: &SceneViewport,
        screen_pos: Vec2,
        entities: &[PickableEntity],
    ) -> PickResult {
        self.pick_at_scaled_screen_pos(viewport, screen_pos, 1.0, entities)
    }

    /// Pick entities at a screen position in points, keeping the margin in pixels.
    pub fn pick_at_scaled_screen_pos(
        &mut self,
        viewport: &SceneViewport,
        screen_pos: Vec2,
        pixels_per_point: f32,
        entities: &[PickableEntity],
    ) -> PickResult {
        let margin = self.pick_margin / pixels_per_point;
        let hits = sorted_hits(entities, |entity| {
            entity.screen_bounds(viewport).is_some_and(|bounds| bounds.contains(screen_pos, margin))
        });
        self.cycle_click(screen_pos, hits)
    }

    /// Pick a sprite for a texture drop without advancing the click cycle.
    pub fn sprite_at_screen_pos(
        &self,
        viewport: &SceneViewport,
        screen_pos: Vec2,
        pixels_per_point: f32,
        entities: &[PickableEntity],
    ) -> Option<EntityId> {
        let margin = self.pick_margin / pixels_per_point;
        entities.iter().filter(|entity| {
            entity.is_sprite()
                && entity.screen_bounds(viewport).is_some_and(|bounds| bounds.contains(screen_pos, margin))
        })
        .min_by(|first, second| first.front_first(second))
        .map(|entity| entity.entity_id)
    }

    /// Pick at a world position without projection, using the margin at unit zoom and scale.
    pub fn pick_at_world_pos(
        &mut self,
        world_pos: Vec2,
        screen_pos: Vec2,
        entities: &[PickableEntity],
    ) -> PickResult {
        let hits = sorted_hits(entities, |entity| {
            entity.world_box().is_some_and(|bounds| bounds.contains(world_pos, self.pick_margin))
        });
        self.cycle_click(screen_pos, hits)
    }

    fn cycle_click(&mut self, screen_pos: Vec2, mut hits: PickResult) -> PickResult {
        let is_same_position = self.last_pick_pos.is_some_and(|last| {
            (screen_pos - last).length() < self.same_position_threshold
        });
        if is_same_position && hits.len() > 1 && hits.hits == self.last_hit_stack {
            self.cycle_index = (self.cycle_index + 1) % hits.len();
        } else {
            self.cycle_index = 0;
            self.last_hit_stack.clone_from(&hits.hits);
        }
        hits.hits.rotate_left(self.cycle_index);
        self.last_pick_pos = Some(screen_pos);
        hits
    }

    /// Start a fresh cycle after a non-click selection gesture.
    pub fn reset_cycle(&mut self) {
        self.cycle_index = 0;
        self.last_pick_pos = None;
        self.last_hit_stack.clear();
        self.last_click_primary = None;
    }

    /// Discard a previous click's cycle if another control changed the primary selection.
    pub fn reset_cycle_if_primary_changed(&mut self, primary: Option<EntityId>) {
        if self.last_click_primary != primary {
            self.reset_cycle();
        }
    }

    /// Remember the primary left by the click, including Shift and Ctrl behavior.
    pub fn note_click_selection(&mut self, primary: Option<EntityId>) {
        self.last_click_primary = primary;
    }

    /// Pick all entities within a screen rectangle.
    pub fn pick_in_screen_rect(
        &self,
        viewport: &SceneViewport,
        screen_start: Vec2,
        screen_end: Vec2,
        entities: &[PickableEntity],
    ) -> PickResult {
        let rect = AABB::new(screen_start.min(screen_end), screen_start.max(screen_end));
        sorted_hits(entities, |entity| {
            entity.screen_bounds(viewport).is_some_and(|bounds| bounds.overlaps(rect))
        })
    }

    /// Pick all entities within a world rectangle.
    pub fn pick_in_world_rect(&self, rect: AABB, entities: &[PickableEntity]) -> PickResult {
        sorted_hits(entities, |entity| {
            entity.world_box().is_some_and(|bounds| bounds.overlaps(rect))
        })
    }
}

fn sorted_hits(entities: &[PickableEntity], hit: impl Fn(&PickableEntity) -> bool) -> PickResult {
    let mut hits: Vec<_> = entities.iter().filter(|entity| hit(entity)).collect();
    hits.sort_by(|first, second| first.front_first(second));
    PickResult { hits: hits.into_iter().map(|entity| entity.entity_id).collect() }
}

#[cfg(test)]
mod tests;
