//! Cardinal drags in screen points. Keep in step with Studio's party-room/swipe.js.
use glam::Vec2;
use input::{
    REMOTE_ACTION_MOVE_DOWN as DOWN, REMOTE_ACTION_MOVE_LEFT as LEFT,
    REMOTE_ACTION_MOVE_RIGHT as RIGHT, REMOTE_ACTION_MOVE_UP as UP,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Swipe {
    anchor: Vec2,
    pub mask: u32,
}

impl Swipe {
    pub fn new(anchor: Vec2) -> Self {
        Self { anchor, mask: 0 }
    }

    pub fn sample(&mut self, position: Vec2, units_per_point: f32) {
        let delta = position - self.anchor;
        if delta.abs().max_element() < 18.0 * units_per_point {
            return;
        }
        self.anchor = position;
        let (direction, reverse) = if delta.x.abs() > delta.y.abs() {
            if delta.x < 0.0 {
                (LEFT, RIGHT)
            } else {
                (RIGHT, LEFT)
            }
        } else if delta.y < 0.0 {
            (UP, DOWN)
        } else {
            (DOWN, UP)
        };
        // Recoil on lift must not consume a slot in the next corner.
        if self.mask != reverse {
            self.mask = direction;
        }
    }
}

#[test]
fn shared_swipe_paths() {
    let paths: Vec<Vec<(f32, f32, u32)>> =
        serde_json::from_str(include_str!("../../fixtures/touch-stick-v1/swipe.json")).unwrap();
    for path in paths {
        let mut swipe = Swipe::new(Vec2::new(path[0].0, path[0].1) * 2.0);
        for (x, y, expected) in path {
            swipe.sample(Vec2::new(x, y) * 2.0, 2.0);
            assert_eq!(swipe.mask, expected, "at {x}, {y}");
        }
    }
}
