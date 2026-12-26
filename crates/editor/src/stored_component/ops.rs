//! Per-component reset, copy, and paste validation and command execution.

use ecs::clip_state_machine::ClipStateMachine;
use ecs::sprite_components::SpriteAnimation;
use ecs::{EntityId, World};

use crate::commands::{
    script_references_resolve, AddComponentWithValueCommand, CommandHistory,
    SetComponentValueCommand,
};
use crate::context_menu::{ComponentMenuAction, ComponentMenuKind};
use crate::inspector_state::InspectorState;

use super::{
    capture_component_by_name, component_ref_by_name, default_stored_component, StoredComponent,
};

/// Clear non-portable runtime handles/state before storing a component on the clipboard.
pub(crate) fn strip_runtime_state(stored: StoredComponent) -> StoredComponent {
    match stored {
        StoredComponent::RigidBody(body) => {
            StoredComponent::RigidBody(body.without_runtime_handle())
        }
        StoredComponent::Collider(collider) => {
            StoredComponent::Collider(collider.without_runtime_handle())
        }
        StoredComponent::ClipStateMachine(machine) => StoredComponent::ClipStateMachine(
            ClipStateMachine::new(machine.initial(), machine.states().to_vec()),
        ),
        other => other,
    }
}

/// Keep the destination entity's live physics handles when replacing an existing component.
fn adopt_destination_runtime_handles(next: &mut StoredComponent, existing: &StoredComponent) {
    match (next, existing) {
        (StoredComponent::RigidBody(next_body), StoredComponent::RigidBody(old_body)) => {
            next_body.adopt_runtime_handle_from(old_body);
        }
        (
            StoredComponent::Collider(next_collider),
            StoredComponent::Collider(old_collider),
        ) => {
            next_collider.adopt_runtime_handle_from(old_collider);
        }
        _ => {}
    }
}

/// Result message produced by executing a component header operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ComponentActionOutcome {
    Notice(String),
    Error(String),
}

/// Validate component dependencies, clip references, script references, and
/// dynamic registration against `world` without needing texture path lookup.
/// Shared by `validate_component_write` and command rebase checks.
pub(crate) fn validate_component_world_state(
    world: &World,
    entity: EntityId,
    stored: &StoredComponent,
    verb: &str,
) -> Result<(), String> {
    if !world.entities().contains(&entity) {
        return Err(format!(
            "Cannot {verb} {}: entity no longer exists",
            stored.type_name()
        ));
    }
    match stored {
        StoredComponent::Name(_) => return Err(format!("Cannot {verb} Name")),
        StoredComponent::SpriteTiling(_) => {
            if world.get::<ecs::Sprite>(entity).is_none() {
                return Err(format!("Cannot {verb} SpriteTiling: entity has no Sprite"));
            }
        }
        StoredComponent::SpriteAnimation(animation) => {
            if world.get::<ecs::Sprite>(entity).is_none() {
                return Err(format!("Cannot {verb} SpriteAnimation: entity has no Sprite"));
            }
            if let Some(machine) = world.get::<ClipStateMachine>(entity) {
                validate_machine_clips(machine, animation, verb, "SpriteAnimation")?;
            }
        }
        StoredComponent::ClipStateMachine(machine) => {
            if world.get::<ecs::Sprite>(entity).is_none() {
                return Err(format!("Cannot {verb} ClipStateMachine: entity has no Sprite"));
            }
            let Some(animation) = world.get::<SpriteAnimation>(entity) else {
                return Err(format!(
                    "Cannot {verb} ClipStateMachine: entity has no SpriteAnimation"
                ));
            };
            validate_machine_clips(machine, animation, verb, "ClipStateMachine")?;
        }
        StoredComponent::Scripts(scripts) => {
            if !script_references_resolve(scripts, world) {
                return Err(format!(
                    "Cannot {verb} Scripts: one or more script or entity references do not resolve"
                ));
            }
        }
        StoredComponent::Dynamic { name, .. } => {
            if !ecs::with_global_registry(|registry| registry.is_registered(name)) {
                return Err(format!("Cannot {verb} {name}: component is not registered"));
            }
        }
        _ => {}
    }
    Ok(())
}

/// Validate whether writing `stored` onto `entity` preserves component
/// dependencies, sheet-path compatibility, clip references, script references,
/// and dynamic registration. Returns an actionable error without mutating the
/// world when incompatible.
pub fn validate_component_write(
    world: &World,
    entity: EntityId,
    stored: &StoredComponent,
    texture_path: &dyn Fn(u32) -> Option<String>,
    verb: &str,
) -> Result<(), String> {
    validate_component_world_state(world, entity, stored, verb)?;
    match stored {
        StoredComponent::SpriteAnimation(animation) => {
            if let (Some(sheet), Some(sprite)) = (animation.sheet.as_deref(), world.get::<ecs::Sprite>(entity)) {
                let sprite_path = texture_path(sprite.texture_handle);
                if sprite_path.as_deref() != Some(sheet) {
                    return Err(format!(
                        "Cannot {verb} SpriteAnimation: sheet '{sheet}' does not match Sprite texture '{}'",
                        sprite_path.as_deref().unwrap_or("(none)")
                    ));
                }
            }
        }
        StoredComponent::Sprite(new_sprite) => {
            if let Some(animation) = world.get::<SpriteAnimation>(entity) {
                if let Some(sheet) = animation.sheet.as_deref() {
                    let new_path = texture_path(new_sprite.texture_handle);
                    if new_path.as_deref() != Some(sheet) {
                        return Err(format!(
                            "Cannot {verb} Sprite: texture '{}' does not match SpriteAnimation sheet '{sheet}'",
                            new_path.as_deref().unwrap_or("(none)")
                        ));
                    }
                }
            }
        }
        _ => {}
    }
    Ok(())
}

fn validate_machine_clips(
    machine: &ClipStateMachine,
    animation: &SpriteAnimation,
    verb: &str,
    subject: &str,
) -> Result<(), String> {
    for (state_name, row) in machine.states() {
        let found = animation
            .clips
            .iter()
            .any(|(clip_name, _)| clip_name == &row.clip);
        if !found {
            return Err(format!(
                "Cannot {verb} {subject}: ClipStateMachine state '{state_name}' references missing clip '{}'",
                row.clip
            ));
        }
    }
    Ok(())
}

/// Execute a queued Copy, Reset, or Paste component action against `world` and
/// `history`, leaving both untouched if validation refuses the write.
///
/// During a play session, `RigidBody.velocity` and `angular_velocity` remain
/// initial values read at body creation or after Stop — Rapier owns simulated
/// velocity on an already-tracked body. Replacing such a body updates its
/// configuration immediately while keeping the reset/pasted initial velocity
/// for Stop → Keep Edits, and surfaces a notice explaining that distinction.
pub fn apply_component_menu_action(
    action: &ComponentMenuAction,
    world: &mut World,
    history: &mut CommandHistory,
    state: &mut InspectorState,
    texture_path: &dyn Fn(u32) -> Option<String>,
) -> ComponentActionOutcome {
    match run_action(action, world, history, state, texture_path) {
        Ok(message) => ComponentActionOutcome::Notice(message),
        Err(error) => ComponentActionOutcome::Error(error),
    }
}

fn rigid_body_live_velocity_note(
    history: &CommandHistory,
    old: &StoredComponent,
    next: &StoredComponent,
) -> &'static str {
    let tracked_old = matches!(old, StoredComponent::RigidBody(body) if body.has_runtime_handle());
    let moving_next = matches!(
        next,
        StoredComponent::RigidBody(body)
            if body.body_type != physics::components::RigidBodyType::Static
    );
    if history.in_session() && tracked_old && moving_next {
        " (live velocity stays with simulation; initial velocity applies after Stop)"
    } else {
        ""
    }
}

fn run_action(
    action: &ComponentMenuAction,
    world: &mut World,
    history: &mut CommandHistory,
    state: &mut InspectorState,
    texture_path: &dyn Fn(u32) -> Option<String>,
) -> Result<String, String> {
    match action.kind {
        ComponentMenuKind::Copy => {
            let stored = capture_component_by_name(world, action.entity, &action.component)?
                .ok_or_else(|| {
                    format!(
                        "Cannot copy {}: entity does not carry it",
                        action.component
                    )
                })?;
            state.copy_component(stored);
            Ok(format!("Copied {}", action.component))
        }
        ComponentMenuKind::Reset => {
            let mut default = default_stored_component(&action.component)?;
            let old = capture_component_by_name(world, action.entity, &action.component)?
                .ok_or_else(|| {
                    format!(
                        "Cannot reset {}: entity does not carry it",
                        action.component
                    )
                })?;
            validate_component_write(world, action.entity, &default, texture_path, "reset")?;
            adopt_destination_runtime_handles(&mut default, &old);
            let note = rigid_body_live_velocity_note(history, &old, &default);
            let command = SetComponentValueCommand::with_label(
                action.entity,
                old,
                default,
                format!("Reset {} to Default", action.component),
            )
            .with_validated_sibling(world, action.entity);
            history.execute(Box::new(command), world);
            history.break_merge();
            Ok(format!("Reset {} to default{note}", action.component))
        }
        ComponentMenuKind::Paste => {
            let mut stored = state
                .copied_component()
                .cloned()
                .ok_or_else(|| "Nothing on component clipboard to paste".to_string())?;
            let name = stored.type_name().to_string();
            validate_component_write(world, action.entity, &stored, texture_path, "paste")?;
            let note = if let Some(old) = capture_component_by_name(world, action.entity, &name)? {
                adopt_destination_runtime_handles(&mut stored, &old);
                let note = rigid_body_live_velocity_note(history, &old, &stored);
                let command = SetComponentValueCommand::with_label(
                    action.entity,
                    old,
                    stored,
                    format!("Paste {name}"),
                )
                .with_validated_sibling(world, action.entity);
                history.execute(Box::new(command), world);
                note
            } else {
                let target = component_ref_by_name(&name)
                    .ok_or_else(|| format!("Cannot paste {name}: component cannot be added"))?;
                let command = AddComponentWithValueCommand::new(
                    action.entity,
                    target,
                    stored,
                    format!("Paste {name}"),
                )
                .with_validated_sibling(world, action.entity);
                history.execute(Box::new(command), world);
                ""
            };
            history.break_merge();
            Ok(format!("Pasted {name}{note}"))
        }
    }
}
