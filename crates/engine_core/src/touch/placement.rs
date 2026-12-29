//! Where the picture and the on-screen controls go: a pure function of the surface, the
//! safe insets, the declared controls and the design size.
//!
//! The controls take a column on each side of the picture or a strip under it, whichever
//! leaves the picture larger. Every length here is in points (CSS pixels on the web), and
//! only the result is in design coordinates, the cursor's and the UI's.

use common::Rect;
use glam::Vec2;
use input::{remote_action_bit, GameAction, REMOTE_ACTION_AIM_HOLD};

use super::{Presentation, TouchControls, TouchLayout, TouchStyle};

const MARGIN: f32 = 8.0;
const GAP: f32 = 8.0;
/// A pad's side: three finger-wide cells of 44.
const PAD_SIDE: f32 = 132.0;
const BUTTON_HEIGHT: f32 = 48.0;
/// The menu button's width, and the least width of a strip's middle column.
const MENU_WIDTH: f32 = 72.0;
const MENU_HEIGHT: f32 = 44.0;

/// The surface the picture is drawn on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Surface {
    /// Its size in pixels.
    pub size: Vec2,
    /// Its pixels in one point.
    pub pixels_per_point: f32,
    /// The part of it something else covers.
    pub insets: SafeInsets,
}

/// How far a notch, a rounded corner or a system bar reaches in from each edge, in
/// surface pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SafeInsets {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl SafeInsets {
    /// The edges of a surface of this size outside `clear`, its left, top, right and bottom.
    /// A platform that has not measured yet reports nothing clear, which covers nothing.
    #[cfg(any(target_os = "android", target_os = "ios", test))]
    pub(crate) fn around(surface: (u32, u32), clear: (i32, i32, i32, i32)) -> Self {
        let (left, top, right, bottom) = clear;
        if right <= left || bottom <= top {
            return Self::default();
        }
        let edge = |covered: i32| covered.max(0) as f32;
        Self {
            left: edge(left),
            top: edge(top),
            right: edge(surface.0 as i32 - right),
            bottom: edge(surface.1 as i32 - bottom),
        }
    }
}

/// How a finger on a pad is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PadReach {
    Horizontal,
    Turn,
    Vertical,
    /// The stronger axis only.
    Four,
    /// Both axes on a diagonal.
    Eight,
}

/// Which logical stick a floating thumbstick control drives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StickRole {
    Move,
    Aim { engage_bit: u32 },
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum ControlKind {
    /// Directions, as `REMOTE_ACTION_*` bits in left, right, down, up order.
    Pad { bits: [u32; 4], reach: PadReach },
    Swipe,
    /// Floating analogue thumbstick.
    Stick { role: StickRole },
    Button { bit: u32, label: String },
}

/// One control: what it is, and where in design coordinates.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Control {
    pub kind: ControlKind,
    pub bounds: Rect,
}

impl Control {
    /// A climb on a turn pad frees the other thumb to fire. The fourth custom
    /// direction is flight-only so a slide never sends Up into a menu.
    pub(super) fn slide(&self, position: Vec2, climb_points: f32, previous: u32) -> u32 {
        if let ControlKind::Pad { reach: PadReach::Turn, bits: [left, right, ..] } = self.kind {
            let thrust = input::REMOTE_ACTION_CUSTOM[3];
            let threshold = if previous & thrust == 0 { 36.0 } else { 20.0 };
            if climb_points >= threshold {
                let across = (position.x - self.bounds.center().x) / self.bounds.width;
                let keep_turn = previous & thrust != 0 &&
                    ((across < 0.0 && previous & left != 0) || (across > 0.0 && previous & right != 0));
                let lane = if keep_turn { 0.12 } else { 0.18 };
                return thrust | if across.abs() < lane { 0 } else if across < 0.0 { left } else { right };
            }
        }
        self.held_by(position)
    }

    /// The actions a finger at `position` holds.
    pub(super) fn held_by(&self, position: Vec2) -> u32 {
        let (bits, reach) = match &self.kind {
            ControlKind::Button { bit, .. } => return *bit,
            ControlKind::Stick { .. } | ControlKind::Swipe => return 0,
            ControlKind::Pad { bits, reach } => (bits, *reach),
        };
        let [left, right, down, up] = *bits;
        let from_centre = position - (self.bounds.position() + self.bounds.size() / 2.0);
        let across = if from_centre.x < 0.0 { left } else { right };
        let along = if from_centre.y < 0.0 { up } else { down };
        // A finger resting on the middle means nothing yet.
        if from_centre.length() < self.bounds.width.min(self.bounds.height) * 0.08 {
            return 0;
        }
        let reached = from_centre.abs();
        match reach {
            PadReach::Horizontal | PadReach::Turn => across,
            PadReach::Vertical => along,
            PadReach::Four => if reached.x > reached.y { across } else { along },
            PadReach::Eight => {
                // An eighth of a turn each: past tan(22.5°) the lesser axis counts too.
                let diagonal = reached.min_element() > reached.max_element() * 0.414;
                match (diagonal, reached.x > reached.y) {
                    (true, _) => across | along,
                    (false, true) => across,
                    (false, false) => along,
                }
            }
        }
    }
}

/// The arrangement for one surface.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Placement {
    pub presentation: Presentation,
    pub controls: Vec<Control>,
    /// How much larger than drawn a menu must be to show at the size it was designed.
    pub menu_scale: f32,
    /// Design units in one point.
    pub units_per_point: f32,
}

/// Place the picture and, when `controls` are shown, the controls around it.
pub(super) fn place(
    surface: &Surface,
    design: Vec2,
    controls: Option<(&TouchControls, TouchStyle)>,
) -> Placement {
    let ratio = surface.pixels_per_point.max(f32::EPSILON);
    let inset = |pixels: f32| pixels.max(0.0) / ratio;
    let insets = surface.insets;
    let size = surface.size / ratio;
    let safe = Rect::new(
        inset(insets.left),
        inset(insets.top),
        (size.x - inset(insets.left) - inset(insets.right)).max(1.0),
        (size.y - inset(insets.top) - inset(insets.bottom)).max(1.0),
    );
    let in_pixels = |rect: Rect| Rect::from_pos_size(rect.position() * ratio, rect.size() * ratio);

    let (room, placed) = match controls {
        None => (safe, Vec::new()),
        Some((controls, style)) => {
            let clusters = Clusters::of(controls, style);
            let fitted = |room: Rect| (room.width / design.x).min(room.height / design.y);
            let columns = clusters.in_columns(safe, design);
            let strip = clusters.in_strip(safe);
            if fitted(columns.0) >= fitted(strip.0) { columns } else { strip }
        }
    };
    let presentation = Presentation::fit(surface.size, in_pixels(room), design);
    let controls = placed
        .into_iter()
        .map(|control| Control { bounds: presentation.to_design(in_pixels(control.bounds)), ..control })
        .collect();
    let units_per_point = ratio / presentation.scale();
    Placement { presentation, controls, menu_scale: units_per_point.max(1.0), units_per_point }
}

/// The controls as groups a thumb reaches, before they have a place.
struct Clusters {
    /// The left thumb's pad.
    pad: ControlKind,
    /// The right thumb's pad, where the layout has one.
    aim: Option<ControlKind>,
    buttons: Vec<ControlKind>,
}

type Arrangement = (Rect, Vec<Control>);

impl Clusters {
    fn of(controls: &TouchControls, style: TouchStyle) -> Self {
        let bits = |actions: [GameAction; 4]| actions.map(|action| remote_action_bit(action).unwrap_or(0));
        let movement = bits([GameAction::MoveLeft, GameAction::MoveRight, GameAction::MoveDown, GameAction::MoveUp]);
        let use_sticks = style == TouchStyle::Sticks
            && matches!(controls.layout, TouchLayout::MoveAimAction | TouchLayout::DpadAction);
        let pad = if style == TouchStyle::Swipes && controls.layout == TouchLayout::DpadAction {
            ControlKind::Swipe
        } else if use_sticks {
            ControlKind::Stick { role: StickRole::Move }
        } else {
            let reach = match controls.layout {
                TouchLayout::DpadAction => PadReach::Four,
                TouchLayout::HorizontalPaddle => PadReach::Horizontal,
                TouchLayout::RotateThrustFire => PadReach::Turn,
                TouchLayout::VerticalPaddle => PadReach::Vertical,
                TouchLayout::MoveAimAction => PadReach::Eight,
            };
            ControlKind::Pad { bits: movement, reach }
        };
        let aim = (controls.layout == TouchLayout::MoveAimAction).then(|| {
            if use_sticks {
                let engage_bit = if controls.aim_stick_engages_hold {
                    REMOTE_ACTION_AIM_HOLD
                } else {
                    0
                };
                ControlKind::Stick { role: StickRole::Aim { engage_bit } }
            } else {
                ControlKind::Pad { bits: bits([0, 1, 2, 3].map(GameAction::Custom)), reach: PadReach::Eight }
            }
        });
        let buttons = controls
            .buttons
            .iter()
            .map(|button| ControlKind::Button {
                bit: remote_action_bit(button.action).unwrap_or(0),
                label: button.label.clone(),
            })
            .collect();
        Self { pad, aim, buttons }
    }

    fn menu() -> ControlKind {
        ControlKind::Button {
            bit: remote_action_bit(GameAction::Menu).unwrap_or(0),
            label: "Menu".to_string(),
        }
    }

    /// The height `count` stacked buttons take.
    fn stack_height(count: usize) -> f32 {
        count as f32 * BUTTON_HEIGHT + count.saturating_sub(1) as f32 * GAP
    }

    /// The buttons filling `area` from top to bottom.
    fn stack(&self, area: Rect) -> impl Iterator<Item = Control> + '_ {
        let count = self.buttons.len().max(1) as f32;
        let height = (area.height - (count - 1.0) * GAP) / count;
        self.buttons.iter().enumerate().map(move |(index, kind)| Control {
            kind: kind.clone(),
            bounds: Rect::new(area.x, area.y + index as f32 * (height + GAP), area.width, height),
        })
    }

    /// A column each side: the menu above the left pad, the buttons on the right, above
    /// the aim pad where there is one. Everything sits low, where thumbs are.
    fn in_columns(&self, safe: Rect, design: Vec2) -> Arrangement {
        let beside_a_full_height_picture = (safe.width - safe.height * design.x / design.y) / 2.0;
        let column = beside_a_full_height_picture
            .clamp(PAD_SIDE + 2.0 * MARGIN, PAD_SIDE + 8.0 * MARGIN)
            .min(safe.width * 0.3);
        let bottom = safe.y + safe.height - MARGIN;
        let room_above = (safe.height - 2.0 * MARGIN).max(1.0);
        // Both columns shrink together on a surface too short for the taller one.
        let left_height = PAD_SIDE + GAP + MENU_HEIGHT;
        let buttons_height = Self::stack_height(self.buttons.len());
        let right_height = if self.aim.is_some() { PAD_SIDE + GAP + buttons_height } else { buttons_height.max(PAD_SIDE) };
        let shrink = (room_above / left_height.max(right_height)).min(1.0);
        let pad = (PAD_SIDE * shrink).min(column - 2.0 * MARGIN);
        let left = Rect::new(safe.x + MARGIN, bottom - pad, pad, pad);
        let right = Rect::new(safe.x + safe.width - MARGIN - pad, bottom - pad, pad, pad);

        let mut controls = vec![
            Control { kind: self.pad.clone(), bounds: left },
            Control {
                kind: Self::menu(),
                bounds: Rect::new(left.x, safe.y + MARGIN, MENU_WIDTH.min(pad), MENU_HEIGHT * shrink),
            },
        ];
        let stack_height = buttons_height * shrink;
        match &self.aim {
            Some(aim) => {
                controls.push(Control { kind: aim.clone(), bounds: right });
                let top = right.y - GAP * shrink - stack_height;
                controls.extend(self.stack(Rect::new(right.x, top, pad, stack_height)));
            }
            None => {
                let height = stack_height.max(pad);
                controls.extend(self.stack(Rect::new(right.x, bottom - height, pad, height)));
            }
        }
        (Rect::new(safe.x + column, safe.y, safe.width - 2.0 * column, safe.height), controls)
    }

    /// A strip below: pad, menu, then the buttons — or the aim pad, with the buttons over
    /// the menu between the two.
    fn in_strip(&self, safe: Rect) -> Arrangement {
        let across = safe.width - 2.0 * MARGIN - 2.0 * GAP;
        let pad = PAD_SIDE.min((across - MENU_WIDTH) / 2.0).max(1.0);
        let middle = Rect::new(safe.x + MARGIN + pad + GAP, 0.0, across - 2.0 * pad, 0.0);
        let menu_width = MENU_WIDTH.max(middle.width.min(MENU_WIDTH * 1.5));
        let stack_height = Self::stack_height(self.buttons.len());
        let height = match self.aim {
            Some(_) => pad.max(stack_height + GAP + MENU_HEIGHT),
            None => pad.max(stack_height),
        };
        let bottom = safe.y + safe.height - MARGIN;
        let top = bottom - height;
        let right = Rect::new(safe.x + safe.width - MARGIN - pad, bottom - pad, pad, pad);
        let menu_x = middle.x + (middle.width - menu_width.min(middle.width)) / 2.0;
        let menu_width = menu_width.min(middle.width);

        let mut controls = vec![
            Control { kind: self.pad.clone(), bounds: Rect::new(safe.x + MARGIN, bottom - pad, pad, pad) },
            Control { kind: Self::menu(), bounds: Rect::new(menu_x, bottom - MENU_HEIGHT, menu_width, MENU_HEIGHT) },
        ];
        match &self.aim {
            Some(aim) => {
                controls.push(Control { kind: aim.clone(), bounds: right });
                let above_menu = height - GAP - MENU_HEIGHT;
                controls.extend(self.stack(Rect::new(menu_x, top, menu_width, above_menu)));
            }
            None => controls.extend(self.stack(Rect::new(right.x, top, pad, height))),
        }
        (Rect::new(safe.x, safe.y, safe.width, (top - MARGIN - safe.y).max(1.0)), controls)
    }
}

#[cfg(test)]
#[path = "placement_tests.rs"]
mod tests;
