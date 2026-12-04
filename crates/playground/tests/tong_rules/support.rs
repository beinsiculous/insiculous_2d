//! Shared fixtures for the Tong rules tests: the real bundled project, loaded
//! through the engine's own scene pipeline, and the two phase drivers the
//! documented host order uses.

use std::path::{Path, PathBuf};

use common::Transform2D;
use ecs::blackboard::Blackboard;
use ecs::script::ScriptValue;
use ecs::sprite_components::SpriteAnimation;
use ecs::World;
use engine_core::prelude::*;
use engine_core::test_support::frame;
use engine_core::ScriptRunner;
use input::{InputEvent, InputHandler, InputSettings};

/// The bundled project's root (`assets/` sits directly under it).
pub fn project_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/projects/tong")
}

pub fn assets_root() -> PathBuf {
    project_root().join("assets")
}

pub fn asset_base() -> String {
    assets_root().to_string_lossy().into_owned()
}

pub fn scene_path() -> PathBuf {
    assets_root().join("scenes/tong.scene.ron")
}

/// The real asset manager, headless: sheets decode and validate against their
/// sidecars without a GPU.
pub fn headless_assets() -> AssetManager {
    AssetManager::headless(AssetConfig {
        base_path: asset_base(),
        ..AssetConfig::default()
    })
}

/// Load the bundled Tong scene into a fresh world and start its scripts.
pub struct Loaded {
    pub world: World,
    pub instance: SceneInstance,
    pub runner: ScriptRunner,
    pub input: InputHandler,
    pub players: InputSettings,
    /// Present when a test needs the real bodies and the contacts between them.
    pub physics: Option<PhysicsSystem>,
}

impl Loaded {
    pub fn new() -> Self {
        let mut assets = headless_assets();
        let mut world = World::new();
        let instance = SceneLoader::load_and_instantiate(scene_path(), &mut world, &mut assets)
            .expect("tong.scene.ron loads through its sidecars");
        if let Some(settings) = instance.physics.clone() {
            world.insert_resource(settings);
        }
        let mut runner = ScriptRunner::new();
        runner.reset(&mut world, &asset_base());
        Self {
            world,
            instance,
            runner,
            input: InputHandler::new(),
            players: InputSettings::default(),
            physics: None,
        }
    }

    /// The same scene with the real `PhysicsSystem` the host builds from the
    /// scene's settings, synced once so every body exists before the first step.
    pub fn with_physics() -> Self {
        let mut loaded = Self::new();
        let settings = loaded
            .instance
            .physics
            .clone()
            .expect("the Tong scene declares physics");
        let config = PhysicsConfig::new(Vec2::new(settings.gravity.0, settings.gravity.1))
            .with_scale(settings.pixels_per_meter);
        let mut physics = PhysicsSystem::with_config(config);
        physics.update(&mut loaded.world, 0.0);
        loaded.physics = Some(physics);
        loaded
    }

    pub fn physics(&self) -> &PhysicsSystem {
        self.physics.as_ref().expect("this fixture owns a physics system")
    }

    pub fn physics_mut(&mut self) -> &mut PhysicsSystem {
        self.physics.as_mut().expect("this fixture owns a physics system")
    }

    /// Put a body at `position` with zero velocity.
    pub fn place_body(&mut self, name: &str, position: Vec2) {
        let entity = self.entity(name);
        self.physics_mut().reset_body(entity, position);
        if let Some(transform) = self.world.get_mut::<Transform2D>(entity) {
            transform.position = position;
        }
    }

    pub fn set_body_velocity(&mut self, name: &str, velocity: Vec2) {
        let entity = self.entity(name);
        self.physics_mut().set_velocity(entity, velocity, 0.0);
    }

    /// The meatball as a CPU-only test sees it: a position and a velocity the
    /// script view reads without a physics step being involved.
    pub fn set_ball_state(&mut self, position: Vec2, velocity: Vec2) {
        let entity = self.entity("Ball");
        self.world
            .get_mut::<Transform2D>(entity)
            .expect("a ball transform")
            .position = position;
        self.world
            .get_mut::<RigidBody>(entity)
            .expect("a ball body")
            .velocity = velocity;
    }

    pub fn entity(&self, name: &str) -> EntityId {
        self.instance.named_entities[name]
    }

    /// One input frame, as the window delivers it.
    pub fn input_frame(&mut self, events: &[InputEvent]) {
        frame(&mut self.input, events);
    }

    /// The pre-physics script phase alone, as the host runs it.
    pub fn early(&mut self, delta_time: f32) {
        self.runner.early_update(
            &mut self.world,
            &self.input,
            &self.players,
            delta_time,
            self.physics.as_mut(),
        );
    }

    /// The post-physics script phase alone, with the frame's drained contacts.
    pub fn update(&mut self, delta_time: f32, collisions: &[CollisionData]) {
        self.runner.update(
            &mut self.world,
            &self.input,
            &self.players,
            delta_time,
            collisions,
            self.physics.as_mut(),
        );
    }

    /// One physics step, handing back the contacts it drained. The caller
    /// shares that one list with every consumer, as the games do.
    pub fn physics_step(&mut self, delta_time: f32) -> Vec<CollisionData> {
        let physics = self
            .physics
            .as_mut()
            .expect("this fixture owns a physics system");
        physics.update(&mut self.world, delta_time);
        physics.take_collision_events()
    }

    /// One whole playing frame with the real bodies: scripts before the step,
    /// the step and its drained contacts, scripts after it, then the tail.
    pub fn step_with_physics(&mut self, delta_time: f32) {
        self.early(delta_time);
        let collisions = self.physics_step(delta_time);
        self.update(delta_time, &collisions);
        self.advance_tail(delta_time);
    }

    pub fn body_velocity(&self, name: &str) -> Vec2 {
        self.physics()
            .physics_world()
            .get_body_velocity(self.entity(name))
            .map(|(linear, _)| linear)
            .expect("an entity with a body")
    }

    /// One script frame without physics: both phases, no contacts.
    pub fn step(&mut self, delta_time: f32) {
        self.early(delta_time);
        self.update(delta_time, &[]);
    }

    pub fn position(&self, name: &str) -> Vec2 {
        self.world
            .get::<Transform2D>(self.entity(name))
            .expect("a scene entity has a transform")
            .position
    }

    pub fn blackboard(&self) -> &Blackboard {
        self.world.resource::<Blackboard>().expect("the scripts wrote a blackboard")
    }

    pub fn int(&self, key: &str, default: i32) -> i32 {
        match self.blackboard().get(key) {
            Some(ScriptValue::I32(value)) => *value,
            None => default,
            other => panic!("'{key}' is not an integer: {other:?}"),
        }
    }

    pub fn float(&self, key: &str, default: f32) -> f32 {
        match self.blackboard().get(key) {
            Some(ScriptValue::F32(value)) => *value,
            None => default,
            other => panic!("'{key}' is not a float: {other:?}"),
        }
    }

    pub fn boolean(&self, key: &str, default: bool) -> bool {
        match self.blackboard().get(key) {
            Some(ScriptValue::Bool(value)) => *value,
            None => default,
            other => panic!("'{key}' is not a boolean: {other:?}"),
        }
    }

    pub fn string(&self, key: &str, default: &str) -> String {
        match self.blackboard().get(key) {
            Some(ScriptValue::Str(value)) => value.clone(),
            None => default.to_string(),
            other => panic!("'{key}' is not a string: {other:?}"),
        }
    }

    pub fn set_blackboard(&mut self, key: &str, value: ScriptValue) {
        self.world
            .resource_mut::<Blackboard>()
            .expect("blackboard")
            .set(key, value);
    }

    pub fn animation(&self, name: &str) -> &SpriteAnimation {
        self.world
            .get::<SpriteAnimation>(self.entity(name))
            .expect("an animated scene entity has an animation")
    }

    pub fn clip(&self, name: &str) -> String {
        self.animation(name).current_clip.clone().unwrap_or_default()
    }

    /// Put a named entity's animation on a chosen clip and frame, as a drawn
    /// frame of that clip looks to the next script phase.
    pub fn set_drawn_frame(&mut self, name: &str, clip: &str, frame: usize) {
        let entity = self.entity(name);
        let animation = self
            .world
            .get_mut::<SpriteAnimation>(entity)
            .expect("an animated scene entity has an animation");
        assert!(
            animation.has_clip(clip),
            "'{clip}' is a clip of {name}: {:?}",
            animation.clips.iter().map(|(name, _)| name).collect::<Vec<_>>()
        );
        animation.current_clip = Some(clip.to_string());
        animation.current_frame = frame;
    }

    /// The capsule parts of a named entity's collider, in shape order. A single
    /// capsule reads as a one-part list.
    pub fn capsules(&self, name: &str) -> Vec<(Vec2, Vec2, f32)> {
        let collider = self
            .world
            .get::<Collider>(self.entity(name))
            .expect("a tongue or ball has a collider");
        match &collider.shape {
            ColliderShape::Compound(parts) => parts
                .iter()
                .map(|part| match part {
                    ColliderShape::Capsule { a, b, radius } => (*a, *b, *radius),
                    other => panic!("a jaw is made of capsules, not {other:?}"),
                })
                .collect(),
            ColliderShape::Capsule { a, b, radius } => vec![(*a, *b, *radius)],
            other => panic!("expected capsules, got {other:?}"),
        }
    }

    /// Advancing the engine's frame tail systems the way `frame_tail.rs` does,
    /// for a test that drives the scripts by hand.
    pub fn advance_tail(&mut self, delta_time: f32) {
        ecs::System::update(&mut ecs::SpriteAnimationSystem, &mut self.world, delta_time);
        ecs::System::update(&mut ecs::LifetimeSystem, &mut self.world, delta_time);
        ecs::System::update(&mut ecs::ClipStateMachineSystem, &mut self.world, delta_time);
    }
}
