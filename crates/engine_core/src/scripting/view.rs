//! Read-only snapshots handed to scripts each phase.

use std::collections::{BTreeMap, HashSet};

use glam::Vec2;

use common::Transform2D;
use ecs::clip_state_machine::ClipStateMachine;
use ecs::script::ScriptValue;
use ecs::sprite_components::SpriteAnimation;
use ecs::{EntityId, World};
use input::{GameAction, InputHandler, InputSettings, PlayerId};

/// Both slots' movement as one person's: what a one-player mode moves by.
pub(super) fn solo_axes(players: &InputSettings, input: &InputHandler) -> Vec2 {
    let bindings = players.solo();
    let slot = |player| Vec2::new(bindings.move_x(player, input), bindings.move_y(player, input));
    (slot(PlayerId::P1) + slot(PlayerId::P2)).clamp(Vec2::NEG_ONE, Vec2::ONE)
}

/// Every action a script can ask about, by the name it asks with.
const ACTION_NAMES: [(&str, GameAction); 11] = [
    ("action1", GameAction::Action1),
    ("action2", GameAction::Action2),
    ("action3", GameAction::Action3),
    ("action4", GameAction::Action4),
    ("moveup", GameAction::MoveUp),
    ("movedown", GameAction::MoveDown),
    ("moveleft", GameAction::MoveLeft),
    ("moveright", GameAction::MoveRight),
    ("menu", GameAction::Menu),
    ("cancel", GameAction::Cancel),
    ("select", GameAction::Select),
];

/// The actions any of `slots` holds, and those one of them pressed this frame.
pub(super) fn action_names(
    players: &InputSettings,
    slots: &[PlayerId],
    input: &InputHandler,
) -> (HashSet<String>, HashSet<String>) {
    let named = |asked: &dyn Fn(PlayerId, GameAction) -> bool| {
        ACTION_NAMES
            .iter()
            .filter(|(_, action)| slots.iter().any(|&slot| asked(slot, *action)))
            .map(|(name, _)| name.to_string())
            .collect()
    };
    (
        named(&|slot, action| players.is_active(slot, action, input)),
        named(&|slot, action| players.just_activated(slot, action, input)),
    )
}

/// Per-instance view handed to scripts as `me`.
#[derive(Debug, Clone)]
pub struct SelfView {
    /// Entity owning this script instance.
    pub entity: EntityId,
    /// Name component value if attached to this entity.
    pub name: Option<String>,
    /// Pre-step (early update) or post-step (update) transform.
    pub transform: Transform2D,
    /// Current linear velocity.
    pub velocity: Vec2,
}

impl SelfView {
    /// Create a new self view.
    pub fn new(
        entity: EntityId,
        name: Option<String>,
        transform: Transform2D,
        velocity: Vec2,
    ) -> Self {
        Self {
            entity,
            name,
            transform,
            velocity,
        }
    }

    /// Entity ID of this instance.
    pub fn entity(&self) -> EntityId {
        self.entity
    }

    /// Entity name if present.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Entity transform.
    pub fn transform(&self) -> Transform2D {
        self.transform
    }

    /// Entity position.
    pub fn position(&self) -> Vec2 {
        self.transform.position
    }

    /// Entity rotation in radians.
    pub fn rotation(&self) -> f32 {
        self.transform.rotation
    }

    /// Entity linear velocity.
    pub fn velocity(&self) -> Vec2 {
        self.velocity
    }
}

/// World-space contact point and unit surface normal for a started collision.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScriptContact {
    /// Contact point in world space (pixels).
    pub point: Vec2,
    /// Unit-length surface normal pointing from the first entity toward the second.
    pub normal: Vec2,
}

/// Recorded contact/collision between two entities during a physics phase.
#[derive(Debug, Clone)]
pub struct ScriptCollision {
    pub entity_a: EntityId,
    pub entity_b: EntityId,
    pub name_a: Option<String>,
    pub name_b: Option<String>,
    pub started: bool,
    pub stopped: bool,
    /// Representative solid contact oriented from `entity_a` toward `entity_b`,
    /// present only on started collisions with active contact points (absent on
    /// sensors and stopped events).
    pub contact: Option<ScriptContact>,
}

/// Transform and velocity for one named entity in the scene.
#[derive(Debug, Clone, Copy)]
pub struct EntityState {
    pub entity: EntityId,
    pub transform: Transform2D,
    pub velocity: Vec2,
}

/// Clip and animation-state names of one entity, as the phase started.
#[derive(Debug, Clone, Default)]
pub struct ClipSnapshot {
    /// The clip the entity's `SpriteAnimation` is showing, if it has one.
    pub current_clip: Option<String>,
    /// Clip-relative, zero-based frame of that clip. Present exactly when
    /// `current_clip` is, so a one-shot stopped on its final frame keeps it.
    pub current_frame: Option<u32>,
    /// Whether a one-shot clip has finished and stopped.
    pub finished: bool,
    /// The entity's `ClipStateMachine` state, if it has one.
    pub state: Option<String>,
}

/// The clip and animation-state names of `entity`, or `None` when it carries
/// neither a `SpriteAnimation` nor a `ClipStateMachine`.
///
/// Read when a phase's view is built — before that phase's commands apply —
/// so a script observes a completion, or the state a completion moved to, on
/// the frame after it happened.
pub(crate) fn clip_snapshot(world: &World, entity: EntityId) -> Option<ClipSnapshot> {
    let animation = world.get::<SpriteAnimation>(entity);
    let machine = world.get::<ClipStateMachine>(entity);
    if animation.is_none() && machine.is_none() {
        return None;
    }
    let active = animation.filter(|animation| animation.active_clip().is_some());
    Some(ClipSnapshot {
        current_clip: active.and_then(|animation| animation.current_clip.clone()),
        current_frame: active.and_then(|animation| u32::try_from(animation.current_frame).ok()),
        finished: active.is_some_and(SpriteAnimation::is_finished),
        state: machine.map(|machine| machine.state().to_string()),
    })
}

/// Phase-shared view accessible by every script running in that phase.
#[derive(Debug, Clone, Default)]
pub struct ScriptView {
    pub delta_time: f32,
    pub frame: u32,
    pub blackboard: BTreeMap<String, ScriptValue>,
    pub entities: BTreeMap<String, EntityState>,
    pub collisions: Vec<ScriptCollision>,
    pub player_axes: Vec<Vec2>,
    /// Both slots' movement as one person's, without keys a swap left on the other slot.
    pub solo_axes: Vec2,
    pub player_actions_active: Vec<HashSet<String>>,
    pub player_actions_just_activated: Vec<HashSet<String>>,
    /// Both slots' actions as one person's, by the same rule as `solo_axes`.
    pub solo_actions_active: HashSet<String>,
    pub solo_actions_just_activated: HashSet<String>,
    /// Keyed by entity id; a lookup by name goes through `entities`.
    pub clip_snapshots: BTreeMap<EntityId, ClipSnapshot>,
}

impl ScriptView {
    /// Delta time in seconds for this frame.
    pub fn delta_time(&self) -> f32 {
        self.delta_time
    }

    /// Running frame counter.
    pub fn frame(&self) -> u32 {
        self.frame
    }

    /// Check if a named entity exists in the view.
    pub fn has_entity(&self, name: &str) -> bool {
        self.entities.contains_key(name)
    }

    /// Transform of a named entity.
    pub fn transform(&self, name: &str) -> Option<Transform2D> {
        self.entities.get(name).map(|s| s.transform)
    }

    /// Position of a named entity.
    pub fn position(&self, name: &str) -> Option<Vec2> {
        self.entities.get(name).map(|s| s.transform.position)
    }

    /// Linear velocity of a named entity.
    pub fn velocity(&self, name: &str) -> Option<Vec2> {
        self.entities.get(name).map(|s| s.velocity)
    }

    /// Read a boolean from the blackboard with fallback default.
    pub fn blackboard_bool(&self, key: &str, default: bool) -> bool {
        match self.blackboard.get(key) {
            Some(ScriptValue::Bool(b)) => *b,
            _ => default,
        }
    }

    /// Read an integer from the blackboard with fallback default.
    pub fn blackboard_int(&self, key: &str, default: i32) -> i32 {
        match self.blackboard.get(key) {
            Some(ScriptValue::I32(i)) => *i,
            Some(ScriptValue::F32(f)) => *f as i32,
            _ => default,
        }
    }

    /// Read a float from the blackboard with fallback default.
    pub fn blackboard_float(&self, key: &str, default: f32) -> f32 {
        match self.blackboard.get(key) {
            Some(ScriptValue::F32(f)) => *f,
            Some(ScriptValue::I32(i)) => *i as f32,
            _ => default,
        }
    }

    /// Read a string from the blackboard with fallback default.
    pub fn blackboard_str(&self, key: &str, default: &str) -> String {
        match self.blackboard.get(key) {
            Some(ScriptValue::Str(s)) => s.clone(),
            _ => default.to_string(),
        }
    }

    /// Horizontal movement input for player (0-indexed).
    pub fn move_x(&self, player: usize) -> f32 {
        self.player_axes.get(player).map(|v| v.x).unwrap_or(0.0)
    }

    /// Vertical movement input for player (0-indexed).
    pub fn move_y(&self, player: usize) -> f32 {
        self.player_axes.get(player).map(|v| v.y).unwrap_or(0.0)
    }

    /// Horizontal movement in a one-player mode: both slots' controls, clamped.
    pub fn solo_move_x(&self) -> f32 {
        self.solo_axes.x
    }

    /// Vertical movement in a one-player mode: both slots' controls, clamped.
    pub fn solo_move_y(&self) -> f32 {
        self.solo_axes.y
    }

    /// Check if action is currently active for player.
    pub fn is_active(&self, player: usize, action: &str) -> bool {
        self.player_actions_active
            .get(player)
            .map(|set| set.contains(&action.to_ascii_lowercase()))
            .unwrap_or(false)
    }

    /// Check if action was just activated this frame for player.
    pub fn just_activated(&self, player: usize, action: &str) -> bool {
        self.player_actions_just_activated
            .get(player)
            .map(|set| set.contains(&action.to_ascii_lowercase()))
            .unwrap_or(false)
    }

    /// Whether an action is held in a one-player mode, on either slot's controls.
    pub fn solo_is_active(&self, action: &str) -> bool {
        self.solo_actions_active.contains(&action.to_ascii_lowercase())
    }

    /// Whether an action was pressed this frame in a one-player mode, on either slot's controls.
    pub fn solo_just_activated(&self, action: &str) -> bool {
        self.solo_actions_just_activated.contains(&action.to_ascii_lowercase())
    }

    /// Whether a contact between two named entities STARTED this frame. The view carries
    /// start and stop events, never ongoing contact: a ground check polled here is true
    /// for exactly one frame.
    pub fn has_collision(&self, a: &str, b: &str) -> bool {
        self.has_collision_started(a, b)
    }

    /// Check if a collision started between two named entities.
    pub fn has_collision_started(&self, a: &str, b: &str) -> bool {
        self.collisions.iter().any(|c| {
            if !c.started {
                return false;
            }
            match (&c.name_a, &c.name_b) {
                (Some(na), Some(nb)) => (na == a && nb == b) || (na == b && nb == a),
                _ => false,
            }
        })
    }

    /// Check if a collision stopped between two named entities.
    pub fn has_collision_stopped(&self, a: &str, b: &str) -> bool {
        self.collisions.iter().any(|c| {
            if !c.stopped {
                return false;
            }
            match (&c.name_a, &c.name_b) {
                (Some(na), Some(nb)) => (na == a && nb == b) || (na == b && nb == a),
                _ => false,
            }
        })
    }

    /// Name of the clip a named entity is showing; empty when it has none.
    pub fn current_clip(&self, name: &str) -> String {
        self.snapshot_for_name(name)
            .and_then(|snapshot| snapshot.current_clip.clone())
            .unwrap_or_default()
    }

    /// Whether a one-shot clip on a named entity has finished and stopped.
    pub fn clip_finished(&self, name: &str) -> bool {
        self.snapshot_for_name(name).is_some_and(|snapshot| snapshot.finished)
    }

    /// Animation-state name of a named entity; empty when it has none.
    pub fn clip_state(&self, name: &str) -> String {
        self.snapshot_for_name(name)
            .and_then(|snapshot| snapshot.state.clone())
            .unwrap_or_default()
    }

    /// [`current_clip`](Self::current_clip) for the entity `me` stands for.
    pub fn current_clip_of(&self, me: &SelfView) -> String {
        self.clip_snapshots
            .get(&me.entity)
            .and_then(|snapshot| snapshot.current_clip.clone())
            .unwrap_or_default()
    }

    /// [`clip_finished`](Self::clip_finished) for the entity `me` stands for.
    pub fn clip_finished_of(&self, me: &SelfView) -> bool {
        self.clip_snapshots
            .get(&me.entity)
            .is_some_and(|snapshot| snapshot.finished)
    }

    /// [`clip_state`](Self::clip_state) for the entity `me` stands for.
    pub fn clip_state_of(&self, me: &SelfView) -> String {
        self.clip_snapshots
            .get(&me.entity)
            .and_then(|snapshot| snapshot.state.clone())
            .unwrap_or_default()
    }

    /// Clip-relative, zero-based frame of a named entity's selected clip;
    /// `None` when it has no clip. A finished one-shot keeps its final frame,
    /// and `clip_finished` remains the completion query.
    pub fn current_clip_frame(&self, name: &str) -> Option<i64> {
        self.snapshot_for_name(name)
            .and_then(|snapshot| snapshot.current_frame)
            .map(i64::from)
    }

    /// [`current_clip_frame`](Self::current_clip_frame) for the entity `me`
    /// stands for.
    pub fn current_clip_frame_of(&self, me: &SelfView) -> Option<i64> {
        self.clip_snapshots
            .get(&me.entity)
            .and_then(|snapshot| snapshot.current_frame)
            .map(i64::from)
    }

    fn snapshot_for_name(&self, name: &str) -> Option<&ClipSnapshot> {
        let entity = self.entities.get(name)?.entity;
        self.clip_snapshots.get(&entity)
    }

    /// World-space contact point and unit normal for a collision that STARTED this
    /// frame, with `normal` oriented from `first_name` toward `second_name`.
    /// Returns `None` for ongoing contacts, stopped events, sensors, or absent pairs.
    pub fn contact(&self, first_name: &str, second_name: &str) -> Option<ScriptContact> {
        for collision in &self.collisions {
            if !collision.started {
                continue;
            }
            let Some(contact) = collision.contact else {
                continue;
            };
            let (Some(name_a), Some(name_b)) = (&collision.name_a, &collision.name_b) else {
                continue;
            };
            if name_a == first_name && name_b == second_name {
                return Some(contact);
            }
            if name_a == second_name && name_b == first_name {
                return Some(ScriptContact {
                    point: contact.point,
                    normal: -contact.normal,
                });
            }
        }
        None
    }

    /// Check if an instance entity collided with a named entity.
    pub fn has_collision_with(&self, me: &SelfView, other: &str) -> bool {
        self.collisions.iter().any(|c| {
            if !c.started {
                return false;
            }
            if c.entity_a == me.entity && c.name_b.as_deref() == Some(other) {
                return true;
            }
            if c.entity_b == me.entity && c.name_a.as_deref() == Some(other) {
                return true;
            }
            false
        })
    }

    /// World-space contact point and unit normal for a collision between `me` and
    /// `other_name` that STARTED this frame, with `normal` oriented from `me` toward
    /// `other_name`. Returns `None` for ongoing contacts, stopped events, or sensors.
    pub fn contact_with(&self, me: &SelfView, other_name: &str) -> Option<ScriptContact> {
        for collision in &self.collisions {
            if !collision.started {
                continue;
            }
            let Some(contact) = collision.contact else {
                continue;
            };
            if collision.entity_a == me.entity && collision.name_b.as_deref() == Some(other_name) {
                return Some(contact);
            }
            if collision.entity_b == me.entity && collision.name_a.as_deref() == Some(other_name) {
                return Some(ScriptContact {
                    point: contact.point,
                    normal: -contact.normal,
                });
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use input::{InputEvent, PlayerSource};
    use winit::keyboard::KeyCode;

    use super::*;

    fn axes_with(players: &InputSettings, keys: &[KeyCode]) -> Vec2 {
        let mut input = InputHandler::new();
        for &key in keys {
            input.queue_event(InputEvent::KeyPressed(key));
        }
        input.process_queued_events();
        solo_axes(players, &input)
    }

    /// A rebind that takes the other slot's fire key hands that slot the old one. One person
    /// alone must not find the key they gave up still firing.
    #[test]
    fn one_player_acts_by_either_slot_but_not_by_a_key_a_swap_left_there() {
        let fires = |players: &InputSettings, key: KeyCode| {
            let mut input = InputHandler::new();
            input.queue_event(InputEvent::KeyPressed(key));
            input.process_queued_events();
            let (active, just_activated) =
                action_names(&players.solo(), &[PlayerId::P1, PlayerId::P2], &input);
            assert_eq!(active, just_activated, "a key pressed this frame is both");
            active.contains("action1")
        };
        let mut players = InputSettings::default_two_player();
        assert!(fires(&players, KeyCode::Space) && fires(&players, KeyCode::Enter));
        players
            .rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::Keyboard(KeyCode::Enter))
            .expect("the swap is taken");
        assert!(fires(&players, KeyCode::Enter));
        assert!(!fires(&players, KeyCode::Space), "the key given up");
    }

    #[test]
    fn one_player_moves_by_either_slot_but_not_by_a_key_a_swap_left_there() {
        let mut players = InputSettings::default_two_player();
        assert_eq!(axes_with(&players, &[KeyCode::KeyA, KeyCode::ArrowLeft]), Vec2::NEG_X);
        players
            .rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::Keyboard(KeyCode::ArrowLeft))
            .expect("the swap is taken");
        assert_eq!(axes_with(&players, &[KeyCode::Space]), Vec2::ZERO);
        assert_eq!(axes_with(&players, &[KeyCode::KeyA]), Vec2::NEG_X);
    }
}
