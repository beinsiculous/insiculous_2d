use super::*;
use input::{REMOTE_ACTION_MOVE_DOWN, REMOTE_ACTION_MOVE_LEFT, REMOTE_ACTION_MOVE_RIGHT, REMOTE_ACTION_MOVE_UP};

/// WCAG 2.2's least target size, in CSS pixels.
const LEAST_TARGET: f32 = 24.0;

fn every_layout() -> Vec<TouchControls> {
    let one = |layout| TouchControls::new(layout).with_button(GameAction::Action1, "Go");
    vec![
        one(TouchLayout::DpadAction),
        one(TouchLayout::VerticalPaddle),
        one(TouchLayout::MoveAimAction),
        one(TouchLayout::HorizontalPaddle),
        TouchControls::new(TouchLayout::RotateThrustFire)
            .with_button(GameAction::MoveUp, "Thrust")
            .with_button(GameAction::Action1, "Fire"),
        TouchControls::new(TouchLayout::HorizontalPaddle)
            .with_button(GameAction::MoveUp, "Bite")
            .with_button(GameAction::MoveDown, "Open")
            .with_button(GameAction::Action1, "Launch"),
    ]
}

fn overlap(first: Rect, second: Rect) -> bool {
    let slack = 0.01;
    first.x + first.width > second.x + slack
        && second.x + second.width > first.x + slack
        && first.y + first.height > second.y + slack
        && second.y + second.height > first.y + slack
}

#[test]
fn on_any_screen_controls_are_big_enough_apart_and_clear_of_the_picture() {
    let sizes = [
        (320.0, 480.0), (360.0, 640.0), (390.0, 700.0), (430.0, 932.0), (768.0, 1024.0), (320.0, 320.0),
        (480.0, 300.0), (568.0, 256.0), (667.0, 375.0), (844.0, 390.0), (932.0, 430.0), (1366.0, 1024.0), (800.0, 600.0),
    ];
    let insets = [
        SafeInsets::default(),
        SafeInsets { left: 20.0, top: 10.0, right: 20.0, bottom: 14.0 },
    ];
    for controls in every_layout() {
        for style in [TouchStyle::Dpads, TouchStyle::Sticks, TouchStyle::Swipes] {
            for (width, height) in sizes {
                for inset in insets {
                    for design in [Vec2::new(800.0, 600.0), Vec2::new(720.0, 768.0)] {
                        let surface = Surface { size: Vec2::new(width, height) * 2.0, pixels_per_point: 2.0, insets: inset };
                        let placement = place(&surface, design, Some((&controls, style)));
                        let context = format!("{:?} {style:?} {width}x{height} {inset:?} {design}", controls.layout);
                        let picture = Rect::from_pos_size(Vec2::ZERO, design);
                        let safe = Rect::new(
                            inset.left,
                            inset.top,
                            surface.size.x - inset.left - inset.right,
                            surface.size.y - inset.top - inset.bottom,
                        );
                        assert_eq!(placement.controls.len(), controls.buttons.len() + if controls.layout == TouchLayout::MoveAimAction { 3 } else { 2 });
                        for (index, control) in placement.controls.iter().enumerate() {
                            let shown = placement.presentation.to_surface(control.bounds);
                            let points = shown.size() / 2.0;
                            // A pad is a target per direction, a third of its side each.
                            let target = match control.kind {
                                ControlKind::Pad { .. } | ControlKind::Stick { .. } => points / 3.0,
                                ControlKind::Button { .. } | ControlKind::Swipe => points,
                            };
                            assert!(target.min_element() >= LEAST_TARGET, "{context}: {:?} is {points}", control.kind);
                            assert!(!overlap(control.bounds, picture), "{context}: {:?} covers the picture", control.kind);
                            assert!(
                                shown.x >= safe.x - 0.1 && shown.y >= safe.y - 0.1
                                    && shown.x + shown.width <= safe.x + safe.width + 0.1
                                    && shown.y + shown.height <= safe.y + safe.height + 0.1,
                                "{context}: {:?} leaves the safe area", control.kind
                            );
                            for other in &placement.controls[index + 1..] {
                                assert!(!overlap(control.bounds, other.bounds), "{context}: {:?} on {:?}", control.kind, other.kind);
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn a_tall_screen_puts_the_controls_below_and_a_wide_one_beside() {
    let controls = &every_layout()[0];
    let design = Vec2::new(800.0, 600.0);
    let surface = |width, height| Surface { size: Vec2::new(width, height), pixels_per_point: 1.0, insets: SafeInsets::default() };

    let tall = place(&surface(390.0, 700.0), design, Some((controls, TouchStyle::Dpads)));
    assert!((tall.presentation.picture().width - 390.0).abs() < 0.01, "the picture takes the whole width");
    assert!(tall.controls.iter().all(|control| control.bounds.y >= design.y));
    assert!((tall.menu_scale - 800.0 / 390.0).abs() < 0.01, "menus show at the size they were designed");

    let wide = place(&surface(844.0, 390.0), design, Some((controls, TouchStyle::Dpads)));
    assert!((wide.presentation.picture().height - 390.0).abs() < 0.01, "the picture takes the whole height");
    assert!(wide.controls.iter().all(|control| control.bounds.x >= design.x || control.bounds.x + control.bounds.width <= 0.0));

    let bare = place(&surface(800.0, 600.0), design, None);
    assert!(bare.controls.is_empty());
    assert_eq!(bare.menu_scale, 1.0);
}

#[test]
fn a_pad_reads_its_directions() {
    let pad = |reach| Control {
        kind: ControlKind::Pad {
            bits: [REMOTE_ACTION_MOVE_LEFT, REMOTE_ACTION_MOVE_RIGHT, REMOTE_ACTION_MOVE_DOWN, REMOTE_ACTION_MOVE_UP],
            reach,
        },
        bounds: Rect::new(0.0, 0.0, 100.0, 100.0),
    };
    let up_and_right = Vec2::new(85.0, 20.0);
    for (reach, position, held) in [
        (PadReach::Four, Vec2::new(50.0, 5.0), REMOTE_ACTION_MOVE_UP),
        (PadReach::Four, up_and_right, REMOTE_ACTION_MOVE_RIGHT),
        (PadReach::Eight, up_and_right, REMOTE_ACTION_MOVE_RIGHT | REMOTE_ACTION_MOVE_UP),
        (PadReach::Eight, Vec2::new(95.0, 45.0), REMOTE_ACTION_MOVE_RIGHT),
        (PadReach::Horizontal, Vec2::new(20.0, 95.0), REMOTE_ACTION_MOVE_LEFT),
        (PadReach::Vertical, Vec2::new(20.0, 95.0), REMOTE_ACTION_MOVE_DOWN),
        (PadReach::Four, Vec2::new(50.0, 51.0), 0),
    ] {
        assert_eq!(pad(reach).held_by(position), held, "{reach:?} at {position}");
    }
}

#[test]
fn what_covers_the_edges_is_measured_from_the_clear_part() {
    let notch_left_and_bar_below = SafeInsets { left: 90.0, top: 0.0, right: 0.0, bottom: 48.0 };
    assert_eq!(SafeInsets::around((2400, 1080), (90, 0, 2400, 1032)), notch_left_and_bar_below);
    assert_eq!(SafeInsets::around((2400, 1080), (0, 0, 0, 0)), SafeInsets::default(), "not measured yet");
}

#[test]
fn a_turn_slide_can_thrust_straight_without_sending_menu_up() {
    #[derive(serde::Deserialize)]
    struct Sample {
        across: f32,
        climb: f32,
        ordinary: u32,
        expected: u32,
    }
    let pad = Control {
        kind: ControlKind::Pad {
            bits: [REMOTE_ACTION_MOVE_LEFT, REMOTE_ACTION_MOVE_RIGHT, REMOTE_ACTION_MOVE_DOWN, REMOTE_ACTION_MOVE_UP],
            reach: PadReach::Turn,
        },
        bounds: Rect::new(0.0, 0.0, 132.0, 132.0),
    };
    let samples: Vec<Sample> = serde_json::from_str(include_str!("../../fixtures/touch-stick-v1/turn-slide.json")).unwrap();
    let mut held = 0;
    for sample in samples {
        let point = pad.bounds.center() + Vec2::new(sample.across * pad.bounds.width, -sample.climb);
        assert_eq!(pad.held_by(point), sample.ordinary);
        held = pad.slide(point, sample.climb, held);
        assert_eq!(held, sample.expected);
    }
}
