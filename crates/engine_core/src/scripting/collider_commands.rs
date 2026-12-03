//! The capsule-collider script command: its Rhai input, its bounds, and the
//! shape-only write it makes to a `Collider`.
//!
//! A script names each capsule by the two centres of its end caps and the cap
//! radius, in the collider's own frame (pixels, `Transform2D.scale` ignored —
//! the frame `ColliderShape` already uses). One capsule replaces the shape
//! with a single [`ColliderShape::Capsule`]; several replace it with a
//! flattened [`ColliderShape::Compound`]. Every other authored field of the
//! collider is left alone.

use std::rc::Rc;

use glam::Vec2;
use rhai::{Dynamic, Engine, EvalAltResult, ImmutableString};

use ecs::{EntityId, World};
use physics::{Collider, ColliderShape};

use super::commands::{ScriptCommand, ScriptCommandsHandle, Target};
use super::view::SelfView;

/// Most capsules one call may carry: a compound of them is one collider, and
/// rapier's broad phase pays for every part on every step.
const MAX_CAPSULES_PER_CALL: usize = 64;
/// Largest absolute x or y a cap centre may have, in pixels.
const MAX_ABSOLUTE_COORDINATE: f32 = 16_384.0;
/// Smallest cap radius accepted, in pixels.
const MIN_CAPSULE_RADIUS: f32 = 0.001;
/// Largest cap radius accepted, in pixels.
const MAX_CAPSULE_RADIUS: f32 = 4_096.0;
/// Smallest distance between the cap centres, in pixels: shorter than this is
/// a degenerate segment rapier derives no direction from.
const MIN_SEGMENT_LENGTH: f32 = 0.001;

/// One capsule of a [`ScriptCommand::SetCapsuleCollider`], validated where the
/// script hands it in: finite cap centres within ±16,384 pixels, a radius in
/// 0.001..=4,096 pixels, and centres at least 0.001 pixel apart.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScriptCapsule {
    /// Centre of the first end cap, in the collider's frame.
    pub start: Vec2,
    /// Centre of the second end cap, in the collider's frame.
    pub end: Vec2,
    /// Radius of both caps, in pixels.
    pub radius: f32,
}

/// Parse a script's array of capsules, refusing the whole call on the first
/// entry that breaks a rule. Nothing is returned unless every entry passed,
/// so a rejected call reaches no command queue.
fn parse_capsules(capsules: rhai::Array) -> Result<Vec<ScriptCapsule>, Box<EvalAltResult>> {
    if capsules.is_empty() {
        return Err("set_capsule_collider needs at least one capsule".into());
    }
    if capsules.len() > MAX_CAPSULES_PER_CALL {
        return Err(format!(
            "set_capsule_collider takes at most {MAX_CAPSULES_PER_CALL} capsules; got {}",
            capsules.len()
        )
        .into());
    }
    capsules
        .into_iter()
        .enumerate()
        .map(|(index, entry)| parse_capsule(index, entry))
        .collect()
}

fn parse_capsule(index: usize, entry: Dynamic) -> Result<ScriptCapsule, Box<EvalAltResult>> {
    let Some(fields) = entry.try_cast::<rhai::Array>() else {
        return Err(format!(
            "capsule {index}: expected [start: Vec2, end: Vec2, radius: number]"
        )
        .into());
    };
    if fields.len() != 3 {
        return Err(format!(
            "capsule {index}: expected [start: Vec2, end: Vec2, radius: number]; got {} elements",
            fields.len()
        )
        .into());
    }
    let mut fields = fields.into_iter();
    let start = vector_field(index, "start", fields.next())?;
    let end = vector_field(index, "end", fields.next())?;
    let radius = number_field(index, "radius", fields.next())?;
    validate_capsule(index, ScriptCapsule { start, end, radius })
}

fn vector_field(
    index: usize,
    name: &str,
    value: Option<Dynamic>,
) -> Result<Vec2, Box<EvalAltResult>> {
    value
        .and_then(|value| value.try_cast::<Vec2>())
        .ok_or_else(|| format!("capsule {index}: {name} must be a Vec2").into())
}

/// A radius may be written as an integer or a float; either way it is checked
/// as the f32 the shape will carry, not as the number the script typed.
fn number_field(
    index: usize,
    name: &str,
    value: Option<Dynamic>,
) -> Result<f32, Box<EvalAltResult>> {
    let Some(value) = value else {
        return Err(format!("capsule {index}: {name} is missing").into());
    };
    if let Some(float) = value.clone().try_cast::<f32>() {
        return Ok(float);
    }
    if let Some(integer) = value.try_cast::<i64>() {
        return Ok(integer as f32);
    }
    Err(format!("capsule {index}: {name} must be a number").into())
}

/// Check the derived values rapier will compute from, not just the literals:
/// a finite pair of centres and a finite radius still have to produce a
/// finite length and finite bounds.
fn validate_capsule(
    index: usize,
    capsule: ScriptCapsule,
) -> Result<ScriptCapsule, Box<EvalAltResult>> {
    for (name, coordinate) in [
        ("start.x", capsule.start.x),
        ("start.y", capsule.start.y),
        ("end.x", capsule.end.x),
        ("end.y", capsule.end.y),
    ] {
        if !coordinate.is_finite() {
            return Err(format!("capsule {index}: {name} is not finite").into());
        }
        if coordinate.abs() > MAX_ABSOLUTE_COORDINATE {
            return Err(format!(
                "capsule {index}: {name} = {coordinate} is outside \
                 -{MAX_ABSOLUTE_COORDINATE}..={MAX_ABSOLUTE_COORDINATE} pixels"
            )
            .into());
        }
    }
    if !capsule.radius.is_finite() {
        return Err(format!("capsule {index}: radius is not finite").into());
    }
    if !(MIN_CAPSULE_RADIUS..=MAX_CAPSULE_RADIUS).contains(&capsule.radius) {
        return Err(format!(
            "capsule {index}: radius = {} is outside {MIN_CAPSULE_RADIUS}..={MAX_CAPSULE_RADIUS} \
             pixels",
            capsule.radius
        )
        .into());
    }
    let length_squared = (capsule.end - capsule.start).length_squared();
    if !length_squared.is_finite() {
        return Err(format!("capsule {index}: the segment's squared length is not finite").into());
    }
    if length_squared.sqrt() < MIN_SEGMENT_LENGTH {
        return Err(format!(
            "capsule {index}: the cap centres are less than {MIN_SEGMENT_LENGTH} pixel apart"
        )
        .into());
    }
    let bounds = capsule.start.abs().max(capsule.end.abs()) + Vec2::splat(capsule.radius);
    if !bounds.is_finite() {
        return Err(format!("capsule {index}: the derived bounds are not finite").into());
    }
    Ok(capsule)
}

/// The shape a command's capsules build: one capsule is a capsule, several a
/// flattened compound. `None` for an empty list, which no script can send.
fn capsule_shape(capsules: &[ScriptCapsule]) -> Option<ColliderShape> {
    match capsules {
        [one] => Some(ColliderShape::capsule(one.start, one.end, one.radius)),
        many if !many.is_empty() => Some(ColliderShape::compound(
            many.iter()
                .map(|capsule| ColliderShape::capsule(capsule.start, capsule.end, capsule.radius))
                .collect(),
        )),
        _ => None,
    }
}

/// Replace `entity`'s collider shape with the command's capsules, preserving
/// every other authored field. A missing `Collider` is a warned no-op, and a
/// shape equal to the current one is not written, so the physics system's
/// value compare sees no edit and rebuilds nothing.
pub(super) fn apply_capsule_collider(
    world: &mut World,
    entity: EntityId,
    capsules: &[ScriptCapsule],
) {
    let Some(shape) = capsule_shape(capsules) else {
        log::warn!("script capsule command on {entity:?} ignored: no capsules");
        return;
    };
    let Some(collider) = world.get_mut::<Collider>(entity) else {
        log::warn!("script capsule command on {entity:?} ignored: the entity has no Collider");
        return;
    };
    if collider.shape == shape {
        return;
    }
    collider.shape = shape;
}

/// Register `cmd.set_capsule_collider` for `me`, a `&str` name and an
/// `ImmutableString` name. A call the command cannot take is an ordinary Rhai
/// error naming the capsule and the broken rule.
pub(super) fn register_capsule_commands(engine: &mut Engine) {
    engine.register_fn(
        "set_capsule_collider",
        |out: &mut ScriptCommandsHandle,
         me: Rc<SelfView>,
         capsules: rhai::Array|
         -> Result<(), Box<EvalAltResult>> {
            let capsules = parse_capsules(capsules)?;
            out.push(ScriptCommand::SetCapsuleCollider {
                target: Target::Entity(me.entity),
                capsules,
            });
            Ok(())
        },
    );
    engine.register_fn(
        "set_capsule_collider",
        |out: &mut ScriptCommandsHandle,
         name: &str,
         capsules: rhai::Array|
         -> Result<(), Box<EvalAltResult>> {
            let capsules = parse_capsules(capsules)?;
            out.push(ScriptCommand::SetCapsuleCollider {
                target: Target::Named(name.to_string()),
                capsules,
            });
            Ok(())
        },
    );
    engine.register_fn(
        "set_capsule_collider",
        |out: &mut ScriptCommandsHandle,
         name: ImmutableString,
         capsules: rhai::Array|
         -> Result<(), Box<EvalAltResult>> {
            let capsules = parse_capsules(capsules)?;
            out.push(ScriptCommand::SetCapsuleCollider {
                target: Target::Named(name.to_string()),
                capsules,
            });
            Ok(())
        },
    );
}
