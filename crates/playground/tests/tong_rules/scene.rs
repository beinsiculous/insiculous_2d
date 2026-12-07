//! The bundled Tong project's art and authored scene: every sheet cuts into the
//! grid the match assumes, every machine state names a real clip, and every
//! measured component is the native court's.

use ecs::clip_state_machine::ClipStateMachine;
use ecs::sprite_components::{Camera, Sprite};
use ecs::ui_components::{UiAnchor, UiLabel};
use ecs::Tilemap;
use engine_core::prelude::*;

use crate::support::{headless_assets, Loaded};

const SHEETS: [(&str, (u32, u32)); 7] = [
    ("sprites/ai_tong_left.png", (4, 7)),
    ("sprites/ai_tong_right.png", (4, 7)),
    ("sprites/ai_tong_meatball.png", (4, 3)),
    ("sprites/ai_tong_grill_left_96x192.png", (4, 2)),
    ("sprites/ai_tong_grill_right_96x192.png", (4, 2)),
    ("sprites/ai_tong_court_edge_64x16.png", (1, 1)),
    ("sprites/ai_tong_court_64x64.png", (1, 1)),
];

#[test]
fn every_synced_sheet_loads_into_the_grid_the_match_measures() {
    let mut assets = headless_assets();
    for (path, expected) in SHEETS {
        let sheet = assets
            .load_sprite_sheet(path)
            .unwrap_or_else(|error| panic!("{path} loads through its sidecar: {error}"));
        assert_eq!(
            (sheet.grid.cols, sheet.grid.rows),
            expected,
            "{path}: the sidecar's cell does not cut the PNG into {expected:?}"
        );
        assert!(!sheet.clips.is_empty(), "{path} declares its clips");
    }
}

#[test]
fn every_machine_state_plays_a_clip_its_sheet_has() {
    let loaded = Loaded::new();
    for (name, initial) in [
        ("Left Tong", "open_up"),
        ("Right Tong", "open_down"),
        ("Ball", "idle"),
        ("Left Grill", "idle"),
        ("Right Grill", "idle"),
    ] {
        let entity = loaded.entity(name);
        let machine = loaded
            .world
            .get::<ClipStateMachine>(entity)
            .unwrap_or_else(|| panic!("{name} carries a machine"));
        let clips: Vec<&str> = loaded
            .animation(name)
            .clips
            .iter()
            .map(|(clip, _)| clip.as_str())
            .collect();
        assert_eq!(machine.initial(), initial, "{name} starts at its rest state");
        for (state, row) in machine.states() {
            assert!(
                clips.contains(&row.clip.as_str()),
                "{name}: state '{state}' plays '{}', which its sheet does not have ({clips:?})",
                row.clip
            );
        }
    }
}

#[test]
fn the_court_is_the_measured_800_by_600_grid() {
    let loaded = Loaded::new();
    let court = loaded.entity("Court");
    let map = loaded.world.get::<Tilemap>(court).expect("the court is a tilemap");
    assert_eq!((map.width, map.height), (13, 10));
    assert_eq!(map.tile_size, 64.0);
    assert_eq!(map.tile_uv_size, Vec2::ONE);
    assert_eq!(map.depth, -2.0);
    assert_eq!(map.tiles.len(), 13 * 10);
    assert!(map.tiles.iter().all(|&tile| tile == 1), "every court cell is the tile");
    assert_eq!(loaded.position("Court"), Vec2::new(-384.0, 288.0));

    let camera = loaded
        .world
        .get::<Camera>(loaded.entity("Camera"))
        .expect("the scene has a camera");
    assert!(camera.is_main_camera);
    assert_eq!(camera.viewport_size, Vec2::new(800.0, 600.0));
    assert_eq!(loaded.position("Camera"), Vec2::ZERO);
}

#[test]
fn the_walls_are_one_continuous_collider_under_thirteen_drawn_strips() {
    let loaded = Loaded::new();
    for (prefix, y) in [("Top Wall Strip", 290.0), ("Bottom Wall Strip", -290.0)] {
        for index in 0..13 {
            let name = format!("{prefix} {index}");
            let position = loaded.position(&name);
            assert_eq!(position.x, -384.0 + index as f32 * 64.0, "{name}");
            assert_eq!(position.y, y, "{name}");
            let sprite = loaded.world.get::<Sprite>(loaded.entity(&name)).expect("a strip sprite");
            assert_eq!(sprite.depth, -1.0, "{name}");
        }
    }

    for name in ["Top Wall", "Bottom Wall"] {
        let entity = loaded.entity(name);
        let body = loaded.world.get::<RigidBody>(entity).expect("a wall body");
        assert_eq!(body.body_type, RigidBodyType::Static);
        let collider = loaded.world.get::<Collider>(entity).expect("a wall collider");
        let ColliderShape::Box { half_extents } = collider.shape else {
            panic!("{name} is one continuous box");
        };
        assert_eq!(half_extents, Vec2::new(400.0, 10.0));
        assert_eq!(collider.friction, 0.0);
        assert_eq!(collider.restitution, 1.0);
        let expected_y = if name == "Top Wall" { 290.0 } else { -290.0 };
        // The collider is centred on the wall's transform; no offset moves it.
        assert_eq!(collider.offset, Vec2::ZERO);
        assert_eq!(loaded.position(name).y, expected_y);
    }
}

#[test]
fn the_goals_are_full_height_sensors_on_the_goal_lines() {
    let loaded = Loaded::new();
    for (name, x, side) in [
        ("Left Goal", -410.0, None),
        ("Right Goal", 410.0, Some("right")),
    ] {
        let entity = loaded.entity(name);
        let collider = loaded.world.get::<Collider>(entity).expect("a goal collider");
        assert!(collider.is_sensor, "{name} only scores");
        let ColliderShape::Box { half_extents } = collider.shape else {
            panic!("{name} is a box");
        };
        assert_eq!(half_extents, Vec2::new(10.0, 300.0));
        assert_eq!(loaded.position(name).x, x);
        assert_eq!(loaded.position(name).y, 0.0);
        let scripts = loaded.world.get::<ecs::script::Scripts>(entity).expect("a goal script");
        assert_eq!(scripts.0.len(), 1);
        assert_eq!(scripts.0[0].source_path, "scripts/goal.rhai");
        // The left sensor takes its `side` header's default; the right names its own.
        assert_eq!(
            scripts.0[0].params.get("side"),
            side.map(|side| ecs::script::ScriptValue::Str(side.to_string())).as_ref(),
            "{name} names the side it concedes"
        );
    }
}

#[test]
fn the_tongs_are_measured_kinematic_machines() {
    let loaded = Loaded::new();
    for (name, x, rest) in [
        ("Left Tong", -350.0, "open_up"),
        ("Right Tong", 350.0, "open_down"),
    ] {
        let entity = loaded.entity(name);
        let transform = loaded.world.get::<Transform2D>(entity).expect("a tong transform");
        assert_eq!(transform.position, Vec2::new(x, 0.0));
        assert_eq!(transform.scale, Vec2::new(0.8, 1.2), "one art pixel per pixel");
        let sprite = loaded.world.get::<Sprite>(entity).expect("a tong sprite");
        assert_eq!(sprite.offset, Vec2::ZERO);
        assert_eq!(sprite.color, Vec4::ONE, "{name} draws the art untinted");
        assert_eq!(sprite.emissive, 0.0);
        let body = loaded.world.get::<RigidBody>(entity).expect("a tong body");
        assert_eq!(body.body_type, RigidBodyType::Kinematic);
        assert!(!body.can_rotate);
        let collider = loaded.world.get::<Collider>(entity).expect("a tong collider");
        assert_eq!(collider.friction, 0.0);
        assert_eq!(collider.restitution, 1.0);
        let machine = loaded
            .world
            .get::<ClipStateMachine>(entity)
            .expect("a tong machine");
        assert_eq!(machine.initial(), rest);
        assert_eq!(machine.state(), rest, "{name} starts at its rest jaw");
    }
}

#[test]
fn the_meatball_is_the_measured_dynamic_circle() {
    let loaded = Loaded::new();
    let entity = loaded.entity("Ball");
    let transform = loaded.world.get::<Transform2D>(entity).expect("a ball transform");
    assert_eq!(transform.position, Vec2::ZERO);
    assert_eq!(transform.scale, Vec2::new(0.6, 0.8));
    let sprite = loaded.world.get::<Sprite>(entity).expect("a ball sprite");
    assert_eq!(sprite.offset, Vec2::new(-0.5, 10.5), "the body sits low in its cell");
    let body = loaded.world.get::<RigidBody>(entity).expect("a ball body");
    assert_eq!(body.body_type, RigidBodyType::Dynamic);
    assert_eq!(body.gravity_scale, 0.0);
    assert_eq!(body.linear_damping, 0.0);
    assert_eq!(body.angular_damping, 0.0);
    assert!(!body.can_rotate);
    assert!(body.ccd_enabled);
    let collider = loaded.world.get::<Collider>(entity).expect("a ball collider");
    let ColliderShape::Circle { radius } = collider.shape else {
        panic!("the meatball rolls as a circle");
    };
    assert_eq!(radius, 15.5);
    assert_eq!(collider.friction, 0.0);
    assert_eq!(collider.restitution, 1.0);
}

#[test]
fn the_grills_are_tiled_visuals_that_never_collide() {
    let loaded = Loaded::new();
    for (name, x, borders) in [
        ("Left Grill", -352.0, Vec4::new(48.0, 80.0, 16.0, 80.0)),
        ("Right Grill", 352.0, Vec4::new(16.0, 80.0, 48.0, 80.0)),
    ] {
        let entity = loaded.entity(name);
        let transform = loaded.world.get::<Transform2D>(entity).expect("a grill transform");
        assert_eq!(transform.position, Vec2::new(x, 0.0));
        assert_eq!(transform.scale, Vec2::new(1.2, 2.4));
        let sprite = loaded.world.get::<Sprite>(entity).expect("a grill sprite");
        assert_eq!(sprite.offset, Vec2::ZERO);
        assert_eq!(sprite.depth, -0.5);
        let tiling = loaded
            .world
            .get::<SpriteTiling>(entity)
            .expect("a grill repeats its grate");
        assert_eq!(tiling.source_size, Vec2::new(96.0, 192.0));
        assert_eq!(tiling.borders, borders);
        assert!(
            loaded.world.get::<Collider>(entity).is_none(),
            "{name} is a visual assembly; the goal sensor scores"
        );
    }
}

#[test]
fn the_scoreboard_starts_empty_at_the_top_of_the_court() {
    let loaded = Loaded::new();
    let label = loaded
        .world
        .get::<UiLabel>(loaded.entity("Scoreboard"))
        .expect("a scoreboard label");
    assert_eq!(label.text, "0 : 0");
    assert_eq!(label.anchor, UiAnchor::TopCenter);
    assert_eq!(label.offset, Vec2::new(0.0, 24.0));
    assert_eq!(label.font_size, 32.0);
}
