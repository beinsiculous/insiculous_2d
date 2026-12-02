use glam::Vec2;

use super::AABB;

#[derive(Clone, Copy)]
pub(crate) struct OrientedBounds {
    center: Vec2,
    half_size: Vec2,
    horizontal: Vec2,
}

impl OrientedBounds {
    pub(super) fn new(center: Vec2, size: Vec2, rotation: f32) -> Self {
        Self {
            center,
            half_size: size.abs() * 0.5,
            horizontal: Vec2::from_angle(rotation),
        }
    }

    fn along_axes(self, vector: Vec2) -> Vec2 {
        Vec2::new(
            vector.dot(self.horizontal),
            vector.dot(self.horizontal.perp()),
        )
    }

    pub(super) fn is_finite(self) -> bool {
        self.center.is_finite() && self.half_size.is_finite() && self.horizontal.is_finite()
    }

    pub(crate) fn has_area(self) -> bool {
        self.half_size.cmpgt(Vec2::ZERO).all()
    }

    pub(crate) fn contains(self, point: Vec2, margin: f32) -> bool {
        self.along_axes(point - self.center)
            .abs()
            .cmple(self.half_size + margin)
            .all()
    }

    pub(super) fn envelope(self) -> AABB {
        let half_extents = self.horizontal.abs() * self.half_size.x
            + self.horizontal.perp().abs() * self.half_size.y;
        AABB::from_center_half_extents(self.center, half_extents)
    }

    pub(crate) fn overlaps(self, rect: AABB) -> bool {
        // The envelope tests the two marquee axes. The other two axes reject
        // the empty corners of that envelope, even when no vertex is inside.
        if !self.envelope().intersects(&rect) {
            return false;
        }
        let marquee_half_size = rect.size() * 0.5;
        let marquee_on_box_axes = Vec2::new(
            marquee_half_size.dot(self.horizontal.abs()),
            marquee_half_size.dot(self.horizontal.perp().abs()),
        );
        self.along_axes(rect.center() - self.center)
            .abs()
            .cmple(self.half_size + marquee_on_box_axes)
            .all()
    }

    pub(crate) fn edges(self) -> [(Vec2, Vec2); 4] {
        let right = self.horizontal * self.half_size.x;
        let down = self.horizontal.perp() * self.half_size.y;
        let bottom_left = self.center - right + down;
        let bottom_right = self.center + right + down;
        let top_right = self.center + right - down;
        let top_left = self.center - right - down;
        [
            (bottom_left, bottom_right),
            (bottom_right, top_right),
            (top_right, top_left),
            (top_left, bottom_left),
        ]
    }
}
