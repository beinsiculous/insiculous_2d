//! A game's design-size picture, whole and unstretched, inside a larger surface.

use common::{Camera, Rect};
use glam::Vec2;

/// Where the picture lies in the surface, and the conversions between the two.
///
/// Everything a game and the UI do stays in design coordinates; only the frame's last
/// step — the camera it is submitted with, and its scissors — is in surface pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Presentation {
    surface: Vec2,
    picture: Rect,
    scale: f32,
}

impl Presentation {
    /// `design` as large as fits in `room` (surface pixels), centred in it.
    pub(crate) fn fit(surface: Vec2, room: Rect, design: Vec2) -> Self {
        let scale = (room.width / design.x).min(room.height / design.y).max(f32::EPSILON);
        let size = design * scale;
        let corner = room.position() + (room.size() - size) / 2.0;
        Self { surface, picture: Rect::from_pos_size(corner, size), scale }
    }

    /// The picture's place in the surface, in surface pixels.
    pub(crate) fn picture(&self) -> Rect {
        self.picture
    }

    /// Surface pixels per design unit.
    pub(crate) fn scale(&self) -> f32 {
        self.scale
    }

    pub(crate) fn surface(&self) -> Vec2 {
        self.surface
    }

    /// The camera that shows, in the picture's place, what `game` shows in a window of
    /// the design size.
    pub(crate) fn camera(&self, game: &Camera) -> Camera {
        let zoom = game.zoom * self.scale;
        let centre = self.picture.position() + self.picture.size() / 2.0;
        // The camera looks at the surface's middle; the picture's middle is this far from it, y up.
        let off_centre = Vec2::new(centre.x - self.surface.x / 2.0, self.surface.y / 2.0 - centre.y);
        Camera {
            position: game.position - Vec2::from_angle(-game.rotation).rotate(off_centre) / zoom,
            zoom,
            viewport_size: self.surface,
            ..game.clone()
        }
    }

    /// A design-coordinate rectangle in surface pixels.
    pub(crate) fn to_surface(self, rect: Rect) -> Rect {
        Rect::from_pos_size(self.picture.position() + rect.position() * self.scale, rect.size() * self.scale)
    }

    /// A surface-pixel rectangle in design coordinates.
    pub(crate) fn to_design(self, rect: Rect) -> Rect {
        Rect::from_pos_size((rect.position() - self.picture.position()) / self.scale, rect.size() / self.scale)
    }

    /// The scale and offset `InputHandler::set_pointer_mapping` takes, for a pointer the
    /// window reports in `window` pixels.
    pub(crate) fn pointer_mapping(&self, window: Vec2) -> ((f32, f32), (f32, f32)) {
        let scale = self.surface / window / self.scale;
        let offset = self.picture.position() / self.scale;
        (scale.into(), offset.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DESIGN: Vec2 = Vec2::new(800.0, 600.0);

    fn close(left: Vec2, right: Vec2) -> bool {
        (left - right).length() < 0.01
    }

    #[test]
    fn the_games_corners_land_on_the_pictures_whatever_its_camera_does() {
        let surface = Vec2::new(1170.0, 2000.0);
        let presentation = Presentation::fit(surface, Rect::new(30.0, 100.0, 1110.0, 1200.0), DESIGN);
        let picture = presentation.picture();
        assert!((picture.width / picture.height - DESIGN.x / DESIGN.y).abs() < 0.001, "never stretched");
        for (position, zoom, rotation) in [(Vec2::ZERO, 1.0, 0.0), (Vec2::new(40.0, -70.0), 2.5, 0.0), (Vec2::new(9.0, 3.0), 0.5, 0.7)] {
            let game = Camera { position, zoom, rotation, viewport_size: DESIGN, ..Camera::default() };
            let shown = presentation.camera(&game);
            for corner in [Vec2::ZERO, DESIGN, Vec2::new(800.0, 0.0), DESIGN / 2.0] {
                let seen = shown.world_to_screen(game.screen_to_world(corner));
                let expected = picture.position() + corner * presentation.scale();
                assert!(close(seen, expected), "{corner} at zoom {zoom}: {seen} is not {expected}");
            }
        }
    }

    #[test]
    fn a_pointer_on_the_pictures_corner_reads_the_designs_corner() {
        let surface = Vec2::new(800.0, 1200.0);
        let window = Vec2::new(1200.0, 1800.0);
        let presentation = Presentation::fit(surface, Rect::new(0.0, 0.0, 800.0, 900.0), Vec2::new(400.0, 300.0));
        let ((scale_x, scale_y), (offset_x, offset_y)) = presentation.pointer_mapping(window);
        let read = |x: f32, y: f32| Vec2::new(x * scale_x - offset_x, y * scale_y - offset_y);
        let corner = presentation.picture().position() * 1.5;
        assert!(close(read(corner.x, corner.y), Vec2::ZERO));
        let far = (presentation.picture().position() + presentation.picture().size()) * 1.5;
        assert!(close(read(far.x, far.y), Vec2::new(400.0, 300.0)));
        let rect = Rect::new(10.0, 20.0, 30.0, 40.0);
        assert!(close(presentation.to_design(presentation.to_surface(rect)).position(), rect.position()));
    }
}
