//! Cross-panel drag-and-drop state for the editor.
//!
//! One drag can be in flight at a time. Sources arm a payload on mouse press;
//! the state machine promotes it to a drag once the mouse travels
//! [`DRAG_THRESHOLD`] pixels, and to a one-frame `Dropped` state on release.
//! Drop targets consume the drop geometrically via [`DragDropState::take_drop_in`]
//! — first target to claim the position wins; unclaimed drops expire after
//! one frame.

use glam::Vec2;

/// Pixels the mouse must travel from the press point before an armed
/// payload becomes a drag (below this, release is a plain click).
pub const DRAG_THRESHOLD: f32 = 4.0;

/// A loaded texture and, for a sheet, the first cell it displays.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpriteTexture {
    pub handle: u32,
    pub first_cell: Option<[f32; 4]>,
    /// An Aseprite master, whose first cell replaces even a crop someone made.
    pub is_master: bool,
}

impl SpriteTexture {
    /// Apply the handle and the region that goes with it. A crop someone made stays, unless
    /// either texture is an Aseprite master.
    pub fn assign_to(self, sprite: &mut ecs::Sprite, previous_path: Option<&str>) {
        const WHOLE: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
        let shows_default = sprite.tex_region == WHOLE || sprite.master_first_cell == Some(sprite.tex_region);
        let leaves_master = self.handle != sprite.texture_handle
            && previous_path.is_some_and(|path| common::asset_path::is_aseprite_path(std::path::Path::new(path)));
        sprite.texture_handle = self.handle;
        if !shows_default && !leaves_master && !self.is_master {
            return;
        }
        if let Some(first_cell) = self.first_cell {
            sprite.use_master_first_cell(first_cell);
        } else {
            sprite.tex_region = WHOLE;
            sprite.master_first_cell = None;
        }
    }
}

/// What is being dragged.
#[derive(Debug, Clone, PartialEq)]
pub enum DragPayload {
    /// A texture from the asset browser. `path` is the asset-relative path
    /// used for labels and status messages.
    Texture { texture: SpriteTexture, path: String },
    /// A script from the asset browser. `path` is the asset-relative path.
    Script { path: String },
    /// A recorded sound from the asset browser. `path` is the asset-relative
    /// path a `SoundEmitter` names.
    Sound { path: String },
    /// A song's `.mid` from the asset browser, which the Conductor panel opens.
    Song { path: String },
    /// A SoundFont from the asset browser, which the Conductor panel adds as an instrument.
    SoundFont { path: String },
}

#[derive(Debug, Default)]
enum DragState {
    #[default]
    Idle,
    /// Mouse pressed on a source; not yet moved past the threshold.
    Armed { payload: DragPayload, press_pos: Vec2 },
    /// Actively dragging.
    Dragging { payload: DragPayload },
    /// Released this frame at `pos`; consumable by a target for ONE frame.
    Dropped { payload: DragPayload, pos: Vec2 },
}

/// Editor-wide drag-and-drop coordinator (a field on `EditorContext`).
#[derive(Debug, Default)]
pub struct DragDropState {
    state: DragState,
}

impl DragDropState {
    /// Create a new idle drag-drop state.
    pub fn new() -> Self {
        Self::default()
    }

    /// Advance the state machine. Call ONCE per frame, before panels render.
    pub fn begin_frame(&mut self, mouse_pos: Vec2, mouse_down: bool, mouse_just_released: bool) {
        self.state = match std::mem::take(&mut self.state) {
            DragState::Idle => DragState::Idle,
            DragState::Armed { payload, press_pos } => {
                if mouse_just_released || !mouse_down {
                    // Released before the threshold: a plain click, not a drag
                    DragState::Idle
                } else if (mouse_pos - press_pos).length() >= DRAG_THRESHOLD {
                    DragState::Dragging { payload }
                } else {
                    DragState::Armed { payload, press_pos }
                }
            }
            DragState::Dragging { payload } => {
                if mouse_just_released {
                    DragState::Dropped { payload, pos: mouse_pos }
                } else if !mouse_down {
                    // Hold dropped without an ordinary release edge (e.g.
                    // focus loss): cancel the drag instead of firing a drop.
                    DragState::Idle
                } else {
                    DragState::Dragging { payload }
                }
            }
            // A drop no target consumed last frame expires
            DragState::Dropped { .. } => DragState::Idle,
        };
    }

    /// Cancel any armed, dragging, or pending-drop payload immediately.
    pub fn cancel(&mut self) {
        self.state = DragState::Idle;
    }

    /// Arm a drag from a source widget on mouse press. Ignored unless idle.
    pub fn arm(&mut self, payload: DragPayload, press_pos: Vec2) {
        if matches!(self.state, DragState::Idle) {
            self.state = DragState::Armed { payload, press_pos };
        }
    }

    /// The payload currently being dragged (for ghost rendering and
    /// drop-target hover highlights). `None` unless in the Dragging state.
    pub fn dragging_payload(&self) -> Option<&DragPayload> {
        match &self.state {
            DragState::Dragging { payload } => Some(payload),
            _ => None,
        }
    }

    /// Consume the drop if it landed inside `bounds`. First caller wins.
    pub fn take_drop_in(&mut self, bounds: common::Rect) -> Option<(DragPayload, Vec2)> {
        if let DragState::Dropped { pos, .. } = &self.state {
            if bounds.contains(*pos) {
                if let DragState::Dropped { payload, pos } = std::mem::take(&mut self.state) {
                    return Some((payload, pos));
                }
            }
        }
        None
    }

    /// Whether click handlers should ignore this frame's click: true while
    /// dragging and on the release frame, so a drop never doubles as a
    /// click-select underneath the cursor.
    pub fn suppresses_click(&self) -> bool {
        matches!(self.state, DragState::Dragging { .. } | DragState::Dropped { .. })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use common::Rect;

    const ANYWHERE: Rect = Rect::new(0.0, 0.0, 1000.0, 1000.0);

    fn texture_payload() -> DragPayload {
        DragPayload::Texture { texture: crate::SpriteTexture { handle: 7, first_cell: None, is_master: false }, path: "player.png".into() }
    }

    /// Arm at (100,100), drag past the threshold, release at `drop_pos`.
    fn drag_and_drop_at(drop_pos: Vec2) -> DragDropState {
        let mut dd = DragDropState::new();
        dd.arm(texture_payload(), Vec2::new(100.0, 100.0));
        dd.begin_frame(Vec2::new(150.0, 150.0), true, false);
        assert_eq!(dd.dragging_payload(), Some(&texture_payload()), "past the threshold the drag is live");
        assert!(dd.suppresses_click(), "a live drag is not a click");
        dd.begin_frame(drop_pos, false, true);
        dd
    }

    #[test]
    fn test_release_under_threshold_is_a_click_not_a_drag() {
        let mut dd = DragDropState::new();
        dd.arm(texture_payload(), Vec2::new(100.0, 100.0));
        dd.begin_frame(Vec2::new(102.0, 100.0), false, true); // released 2px away

        assert_eq!(dd.dragging_payload(), None);
        assert!(!dd.suppresses_click(), "a plain click must not be suppressed");
        assert_eq!(dd.take_drop_in(ANYWHERE), None);
    }

    #[test]
    fn test_drop_is_consumed_once_by_the_first_target_that_contains_it() {
        let mut dd = drag_and_drop_at(Vec2::new(300.0, 200.0));
        assert!(dd.suppresses_click(), "the release frame still suppresses clicks");

        // A target whose bounds miss the drop leaves it for the others...
        assert_eq!(dd.take_drop_in(Rect::new(0.0, 0.0, 50.0, 50.0)), None);
        // ...the containing target takes it, payload and position...
        assert_eq!(
            dd.take_drop_in(Rect::new(250.0, 150.0, 200.0, 200.0)),
            Some((texture_payload(), Vec2::new(300.0, 200.0)))
        );
        // ...and a second taker gets nothing.
        assert_eq!(dd.take_drop_in(ANYWHERE), None);
    }

    #[test]
    fn test_unconsumed_drop_expires_after_one_frame() {
        let mut dd = drag_and_drop_at(Vec2::new(300.0, 200.0));

        dd.begin_frame(Vec2::new(300.0, 200.0), false, false);

        assert!(!dd.suppresses_click());
        assert_eq!(dd.take_drop_in(ANYWHERE), None, "nobody consumed it — it is gone, not stuck");
    }

    #[test]
    fn test_arming_while_a_drag_is_in_flight_is_ignored() {
        let mut dd = DragDropState::new();
        dd.arm(texture_payload(), Vec2::new(100.0, 100.0));
        dd.begin_frame(Vec2::new(150.0, 150.0), true, false);

        let other = DragPayload::Texture { texture: crate::SpriteTexture { handle: 99, first_cell: None, is_master: false }, path: "other.png".into() };
        dd.arm(other, Vec2::ZERO);

        assert_eq!(dd.dragging_payload(), Some(&texture_payload()), "the in-flight drag wins");
    }

    #[test]
    fn test_script_payload_drags_and_drops() {
        let mut dd = DragDropState::new();
        let payload = DragPayload::Script { path: "scripts/paddle.rhai".into() };
        dd.arm(payload.clone(), Vec2::new(10.0, 10.0));
        dd.begin_frame(Vec2::new(30.0, 30.0), true, false);
        assert_eq!(dd.dragging_payload(), Some(&payload));

        dd.begin_frame(Vec2::new(50.0, 50.0), false, true);
        assert_eq!(
            dd.take_drop_in(ANYWHERE),
            Some((payload, Vec2::new(50.0, 50.0)))
        );
    }

    #[test]
    fn test_missing_release_edge_or_explicit_cancel_drops_drag_without_firing_drop() {
        let mut dd = DragDropState::new();
        dd.arm(texture_payload(), Vec2::new(100.0, 100.0));
        dd.begin_frame(Vec2::new(150.0, 150.0), true, false);
        assert_eq!(dd.dragging_payload(), Some(&texture_payload()));

        // Hold cleared without mouse_just_released (focus loss): must cancel, not drop.
        dd.begin_frame(Vec2::new(200.0, 200.0), false, false);
        assert_eq!(dd.dragging_payload(), None);
        assert!(!dd.suppresses_click());
        assert_eq!(dd.take_drop_in(ANYWHERE), None);

        // Explicit cancel clears both armed and active drag states.
        dd.arm(texture_payload(), Vec2::new(10.0, 10.0));
        dd.cancel();
        assert!(!dd.suppresses_click());
        dd.begin_frame(Vec2::new(50.0, 50.0), true, false);
        assert_eq!(dd.dragging_payload(), None);

        dd.arm(texture_payload(), Vec2::new(10.0, 10.0));
        dd.begin_frame(Vec2::new(50.0, 50.0), true, false);
        assert_eq!(dd.dragging_payload(), Some(&texture_payload()));
        dd.cancel();
        assert_eq!(dd.dragging_payload(), None);
        assert_eq!(dd.take_drop_in(ANYWHERE), None);
    }
}
