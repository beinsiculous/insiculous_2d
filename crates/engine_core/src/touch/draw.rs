//! The on-screen controls, drawn with the UI's own primitives in design coordinates, so
//! they go through the same frame as every other label. Arrows are strokes, not glyphs:
//! a game's font need not have them.

use common::Rect;
use glam::Vec2;
use ui::{Color, UIContext};

use super::placement::{Control, ControlKind, PadReach};
use super::stick::{self, StickVisual};
use super::TouchScreen;

const FILL: Color = Color::new(0.10, 0.12, 0.14, 1.0);
const FILL_HELD: Color = Color::new(0.92, 0.94, 0.96, 1.0);
/// Over 7:1 on the fill, and the fill's own edge against a black surface.
const INK: Color = Color::new(0.86, 0.89, 0.92, 1.0);
const INK_HELD: Color = Color::new(0.05, 0.06, 0.08, 1.0);

const CORNER_POINTS: f32 = 10.0;
const BORDER_POINTS: f32 = 1.5;
const LABEL_POINTS: f32 = 16.0;
const ARROW_POINTS: f32 = 8.0;

impl TouchScreen {
    /// Draw every control, the held ones lit.
    pub(crate) fn draw(&self, ui: &mut UIContext, strings: &crate::localization::Strings) {
        let point = self.units_per_point();
        for (control, held, stick_visual) in self.controls_with_holds() {
            match &control.kind {
                ControlKind::Swipe => {
                    let label = match held {
                        input::REMOTE_ACTION_MOVE_UP => "Up",
                        input::REMOTE_ACTION_MOVE_DOWN => "Down",
                        input::REMOTE_ACTION_MOVE_LEFT => "Left",
                        input::REMOTE_ACTION_MOVE_RIGHT => "Right",
                        _ => "Swipe",
                    };
                    draw_button(ui, control.bounds, label, held != 0, point);
                }
                ControlKind::Button { label, .. } => draw_button(ui, control.bounds, label, held != 0, point),
                ControlKind::Pad { bits, reach } => draw_pad(ui, control, bits.map(|bit| held & bit != 0), *reach, point),
                ControlKind::Stick { role } => {
                    let label = match role {
                        super::placement::StickRole::Move => strings.tr_or("touch.move", "Move"),
                        super::placement::StickRole::Aim { .. } => strings.tr_or("touch.aim", "Aim"),
                    };
                    draw_stick(ui, control.bounds, stick_visual, point, label);
                }
            }
        }
    }
}

fn draw_plate(ui: &mut UIContext, bounds: Rect, held: bool, point: f32) {
    ui.rect_rounded(bounds, if held { FILL_HELD } else { FILL }, CORNER_POINTS * point);
    ui.rect_border(bounds, INK, BORDER_POINTS * point, CORNER_POINTS * point);
}

fn draw_circle_plate(ui: &mut UIContext, center: Vec2, radius: f32, held: bool, point: f32) {
    let bounds = Rect::new(center.x - radius, center.y - radius, radius * 2.0, radius * 2.0);
    ui.rect_rounded(bounds, if held { FILL_HELD } else { FILL }, radius);
    ui.rect_border(bounds, INK, BORDER_POINTS * point, radius);
}

fn draw_stick(ui: &mut UIContext, bounds: Rect, visual: Option<StickVisual>, point: f32, label: &str) {
    let radii = stick::radii(bounds);
    let (anchor, puck, lit) = match visual {
        Some(visual) => (visual.anchor, visual.puck, visual.lit),
        None => {
            let center = bounds.center();
            (center, center, false)
        }
    };
    draw_circle_plate(ui, anchor, radii.ring, false, point);
    if puck.distance(anchor) > 0.5 * point {
        ui.line(anchor, puck, INK, 2.0 * point);
    }
    draw_circle_plate(ui, puck, radii.puck, lit, point);
    // Use the strip above the idle ring. A floating ring may occupy it during a drag.
    if visual.is_none() && bounds.height * 0.5 - radii.ring >= 15.0 * point {
        let size = 13.0 * point;
        let fitted = size * (bounds.width / ui.measure_text_styled(label, size).x.max(1.0)).min(1.0);
        ui.label_centered_styled(label, Vec2::new(anchor.x, bounds.y + size), INK, fitted);
    }
}

fn draw_button(ui: &mut UIContext, bounds: Rect, label: &str, held: bool, point: f32) {
    draw_plate(ui, bounds, held, point);
    let widest = bounds.width - 10.0 * point;
    let size = LABEL_POINTS * point;
    let fitted = size * (widest / ui.measure_text_styled(label, size).x.max(1.0)).min(1.0);
    // A label's y is its baseline; a third of its size below the middle centres capitals.
    let centre = bounds.position() + bounds.size() / 2.0 + Vec2::new(0.0, fitted * 0.35);
    ui.label_centered_styled(label, centre, if held { INK_HELD } else { INK }, fitted);
}

/// A pad's cells: two halves for one axis, else a cross in a three-by-three square.
fn draw_pad(ui: &mut UIContext, control: &Control, held: [bool; 4], reach: PadReach, point: f32) {
    let bounds = control.bounds;
    let gap = 2.0 * point;
    let cell = |column: f32, row: f32, columns: f32, rows: f32| {
        let size = Vec2::new(bounds.width / columns, bounds.height / rows);
        Rect::new(
            bounds.x + column * size.x + gap / 2.0,
            bounds.y + row * size.y + gap / 2.0,
            size.x - gap,
            size.y - gap,
        )
    };
    let [left, right, down, up] = held;
    let west = Vec2::new(-1.0, 0.0);
    let north = Vec2::new(0.0, -1.0);
    let arms: Vec<(Rect, bool, Vec2)> = match reach {
        PadReach::Horizontal | PadReach::Turn => vec![(cell(0.0, 0.0, 2.0, 1.0), left, west), (cell(1.0, 0.0, 2.0, 1.0), right, -west)],
        PadReach::Vertical => vec![(cell(0.0, 0.0, 1.0, 2.0), up, north), (cell(0.0, 1.0, 1.0, 2.0), down, -north)],
        PadReach::Four | PadReach::Eight => vec![
            (cell(0.0, 1.0, 3.0, 3.0), left, west),
            (cell(2.0, 1.0, 3.0, 3.0), right, -west),
            (cell(1.0, 2.0, 3.0, 3.0), down, -north),
            (cell(1.0, 0.0, 3.0, 3.0), up, north),
        ],
    };
    for (arm, is_held, towards) in arms {
        draw_plate(ui, arm, is_held, point);
        draw_arrow(ui, arm.position() + arm.size() / 2.0, towards, if is_held { INK_HELD } else { INK }, point);
    }
}

fn draw_arrow(ui: &mut UIContext, centre: Vec2, towards: Vec2, ink: Color, point: f32) {
    let reach = ARROW_POINTS * point;
    let tip = centre + towards * reach * 0.5;
    let back = centre - towards * reach * 0.5;
    let side = towards.perp() * reach;
    for end in [back + side, back - side] {
        ui.line(end, tip, ink, 2.5 * point);
    }
}