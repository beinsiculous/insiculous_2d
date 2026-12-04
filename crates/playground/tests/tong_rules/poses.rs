//! The collider a tong wears: the five measured poses in both facings, the
//! clip-relative frame each one is drawn on, and the shapes the script leaves
//! alone when it does not know the frame.

use ecs::sprite_components::SpriteAnimation;
use engine_core::prelude::*;

use crate::support::Loaded;

const DELTA: f32 = 0.1;

fn tip_distance(pose: &str) -> f32 {
    match pose {
        "Open" => 17.5,
        "Wide" => 14.5,
        "Narrow" => 10.5,
        "Twitch" => 7.5,
        other => panic!("no such jaw pose: {other}"),
    }
}

/// The native shapes for one pose, in the order the script writes them.
fn expected(pose: &str, facing: &str) -> Vec<(Vec2, Vec2, f32)> {
    if pose == "Closed" {
        return vec![(Vec2::new(0.0, -28.0), Vec2::new(0.0, 28.0), 11.0)];
    }
    let direction = if facing == "down" { -1.0 } else { 1.0 };
    let hinge = Vec2::new(0.0, -33.5 * direction);
    let tip = tip_distance(pose);
    let tip_y = 27.5 * direction;
    let pad_inner = 26.5 * direction;
    let pad_outer = 33.5 * direction;
    vec![
        (hinge, Vec2::new(tip, tip_y), 3.5),
        (Vec2::new(tip, pad_inner), Vec2::new(tip, pad_outer), 5.5),
        (hinge, Vec2::new(-tip, tip_y), 3.5),
        (Vec2::new(-tip, pad_inner), Vec2::new(-tip, pad_outer), 5.5),
    ]
}

fn assert_frames(loaded: &mut Loaded, name: &str, clip: &str, facing: &str, frames: Vec<&str>) {
    for (frame, pose) in frames.iter().enumerate() {
        loaded.set_drawn_frame(name, clip, frame);
        loaded.early(DELTA);
        assert_eq!(
            loaded.capsules(name),
            expected(pose, facing),
            "{name} {clip} frame {frame} wears the {pose} pose"
        );
    }
}

#[test]
fn the_left_tongs_five_up_poses_are_the_measured_shapes_frame_by_frame() {
    let mut loaded = Loaded::new();
    assert_frames(&mut loaded, "Left Tong", "open_up", "up", vec!["Open", "Open"]);
    assert_frames(&mut loaded, "Left Tong", "closing_up", "up", vec!["Wide", "Narrow", "Closed"]);
    assert_frames(&mut loaded, "Left Tong", "closed_up", "up", vec!["Closed", "Closed"]);
    assert_frames(&mut loaded, "Left Tong", "opening_up", "up", vec!["Narrow", "Wide", "Open"]);
    assert_frames(
        &mut loaded,
        "Left Tong",
        "scored_on_up",
        "up",
        vec!["Twitch", "Narrow", "Twitch", "Narrow"],
    );
}

#[test]
fn the_right_tong_wears_the_same_poses_mirrored_in_y() {
    let mut loaded = Loaded::new();
    assert_frames(&mut loaded, "Right Tong", "open_down", "down", vec!["Open", "Open"]);
    assert_frames(
        &mut loaded,
        "Right Tong",
        "closing_down",
        "down",
        vec!["Wide", "Narrow", "Closed"],
    );
    assert_frames(&mut loaded, "Right Tong", "closed_down", "down", vec!["Closed", "Closed"]);
    assert_frames(
        &mut loaded,
        "Right Tong",
        "opening_down",
        "down",
        vec!["Narrow", "Wide", "Open"],
    );
    assert_frames(
        &mut loaded,
        "Right Tong",
        "scored_on_down",
        "down",
        vec!["Twitch", "Narrow", "Twitch", "Narrow"],
    );
}

#[test]
fn the_closed_jaw_is_the_whole_measured_tong_as_one_capsule() {
    let mut loaded = Loaded::new();
    loaded.set_drawn_frame("Left Tong", "closed_up", 0);
    loaded.early(DELTA);
    let parts = loaded.capsules("Left Tong");
    assert_eq!(parts.len(), 1, "the flat returning face is one shape");
    let (start, end, radius) = parts[0];
    assert_eq!(start, Vec2::new(0.0, -28.0));
    assert_eq!(end, Vec2::new(0.0, 28.0));
    assert_eq!(radius, 11.0);
}

#[test]
fn a_frame_the_script_does_not_know_leaves_the_collider_alone() {
    let mut loaded = Loaded::new();
    loaded.set_drawn_frame("Left Tong", "open_up", 0);
    loaded.early(DELTA);
    let open = loaded.capsules("Left Tong");
    assert_eq!(open, expected("Open", "up"));

    // A frame past the clip's table.
    loaded.set_drawn_frame("Left Tong", "scored_on_up", 9);
    loaded.early(DELTA);
    assert_eq!(loaded.capsules("Left Tong"), open, "an unread frame invents no shape");

    // A clip the game has no poses for.
    let entity = loaded.entity("Left Tong");
    let animation = loaded
        .world
        .get_mut::<SpriteAnimation>(entity)
        .expect("a tong animation");
    animation.current_clip = Some("no_such_clip".to_string());
    animation.current_frame = 0;
    loaded.early(DELTA);
    assert_eq!(loaded.capsules("Left Tong"), open, "and an unknown clip holds the last outline");
}

#[test]
fn a_frame_is_clip_relative_not_a_sheet_cell() {
    let mut loaded = Loaded::new();
    // `scored_on_up` draws the sheet's cells 10-13: its first frame is Twitch,
    // where the sheet cell index alone would name nothing in the pose table.
    loaded.set_drawn_frame("Left Tong", "scored_on_up", 0);
    loaded.early(DELTA);
    assert_eq!(loaded.capsules("Left Tong"), expected("Twitch", "up"));

    // And `closed_up`'s frame 3 is past its two-frame table; the collider stays.
    loaded.set_drawn_frame("Left Tong", "closed_up", 1);
    loaded.early(DELTA);
    let closed = loaded.capsules("Left Tong");
    loaded.set_drawn_frame("Left Tong", "closed_up", 3);
    loaded.early(DELTA);
    assert_eq!(loaded.capsules("Left Tong"), closed);
}
