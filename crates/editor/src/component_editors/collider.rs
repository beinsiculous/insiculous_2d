//! The `Collider` editor: its shape, or each part of a compound one, then what every shape has.

use physics::components::{Collider, ColliderShape};

use super::{ranges, ComponentEdit};
use crate::editable_inspector::{EditResult, EditableInspector};
use crate::physical_floors::{clamp_shape, CAPSULE_HALF_HEIGHT_FLOOR, COLLIDER_EXTENT_FLOOR};

/// How many variants a compound's part cycles through: every one but `Compound`, which is last.
const LEAF_VARIANTS: usize = ColliderShape::VARIANT_NAMES.len() - 1;

/// The shape a new part starts as. A capsule is the one leaf that says where it sits.
const NEW_PART_VARIANT: usize = 4;

/// Edit a Collider component.
pub fn edit_collider(
    inspector: &mut EditableInspector<'_>,
    collider: &Collider,
    _extras: &mut crate::InspectorExtras<'_>,
) -> Option<ComponentEdit<Collider>> {
    let mut new = collider.clone();
    let mut hint = None;

    inspector.header("Collider");

    // A changed shape returns at once: rendering the OLD variant's fields against the new shape
    // the same frame would show stale rows. Sizes are absolute pixels, since physics ignores
    // `Transform2D.scale`.
    if let Some(shape) = edit_variant(inspector, "Shape", &collider.shape, ColliderShape::VARIANT_NAMES.len()) {
        new.shape = shape;
        return Some(ComponentEdit { new_value: new, field_hint: "shape" });
    }

    let edited = match &collider.shape {
        compound @ ColliderShape::Compound(_) => edit_parts(inspector, &compound.flattened()),
        leaf => edit_leaf(inspector, leaf),
    };
    if let Some((shape, field_hint)) = edited {
        new.shape = shape;
        hint = Some(field_hint);
    }

    inspector.vec2("Offset", collider.offset, ranges::OFFSET).assign(&mut new.offset, &mut hint, "offset");
    inspector.bool("Is Sensor", collider.is_sensor).assign(&mut new.is_sensor, &mut hint, "is_sensor");
    inspector.advanced(|inspector| {
        if let EditResult::Changed(v) = inspector.f32("Friction", collider.friction, ranges::FRICTION) {
            new.friction = v.max(0.0);
            hint = Some("friction");
        }
        if let EditResult::Changed(v) = inspector.f32("Restitution", collider.restitution, ranges::RESTITUTION) {
            new.restitution = v.max(0.0);
            hint = Some("restitution");
        }

        // Collision groups/filter (read-only)
        inspector.u32("Groups", collider.collision_groups);
        inspector.u32("Filter", collider.collision_filter);
    });

    hint.map(|field_hint| ComponentEdit { new_value: new, field_hint })
}

/// The row that cycles `shape` through the first `count` variants. A cycled shape keeps its
/// footprint as far as the new variant can hold it, above the physical floors, and each cycle is
/// one undo entry.
fn edit_variant(
    inspector: &mut EditableInspector<'_>,
    label: &str,
    shape: &ColliderShape,
    count: usize,
) -> Option<ColliderShape> {
    match inspector.cycle(label, shape.variant_name(), shape.variant_index(), count) {
        EditResult::Changed(variant) => Some(clamp_shape(shape.variant_with_carried_dimensions(variant))),
        EditResult::Unchanged => None,
    }
}

/// A compound's parts, each with its variant, its dimensions and its own removal, then a row to
/// add one. The last part has no removal: a compound of nothing collides with nothing, and the
/// scene loader refuses it. `compound` is flattened, so that every part counted is a shape.
fn edit_parts(inspector: &mut EditableInspector<'_>, compound: &ColliderShape) -> Option<(ColliderShape, &'static str)> {
    let ColliderShape::Compound(parts) = compound else { return None };
    let mut edited = None;
    for (index, part) in parts.iter().enumerate() {
        inspector.nested(index, |inspector| {
            let number = index + 1;
            let mut with_part = |shape: Option<ColliderShape>, hint| {
                let mut parts = parts.to_vec();
                match shape {
                    Some(shape) => parts[index] = shape,
                    None => drop(parts.remove(index)),
                }
                edited = Some((ColliderShape::Compound(parts), hint));
            };
            if let Some(shape) = edit_variant(inspector, &format!("Part {number}"), part, LEAF_VARIANTS) {
                with_part(Some(shape), "part_shape");
            }
            if let Some((shape, hint)) = edit_leaf(inspector, part) {
                with_part(Some(shape), hint);
            }
            if parts.len() > 1 && inspector.action_button(&format!("- Remove Part {number}")) {
                with_part(None, "parts");
            }
        });
    }
    if inspector.action_button("+ Add Part") {
        let added = ColliderShape::default().variant_with_carried_dimensions(NEW_PART_VARIANT);
        let parts = parts.iter().cloned().chain([added]).collect();
        edited = Some((ColliderShape::Compound(parts), "parts"));
    }
    edited
}

/// The dimension rows of a shape that is not a compound. An edited size is held at its physical
/// floor, since rapier cannot build a zero-extent collider; the sizes beside it are left alone.
fn edit_leaf(inspector: &mut EditableInspector<'_>, shape: &ColliderShape) -> Option<(ColliderShape, &'static str)> {
    let mut new = shape.clone();
    let mut hint = None;
    match &mut new {
        ColliderShape::Box { half_extents } => {
            if let EditResult::Changed(edited) = inspector.vec2("Half Extents", *half_extents, ranges::COLLIDER_EXTENT) {
                *half_extents = edited.max(glam::Vec2::splat(COLLIDER_EXTENT_FLOOR));
                hint = Some("half_extents");
            }
        }
        ColliderShape::Circle { radius } => {
            size_row(inspector, "Radius", radius, COLLIDER_EXTENT_FLOOR, &mut hint, "radius");
        }
        ColliderShape::CapsuleY { half_height, radius } => {
            size_row(inspector, "Half Height", half_height, CAPSULE_HALF_HEIGHT_FLOOR, &mut hint, "half_height");
            size_row(inspector, "Cap Radius", radius, COLLIDER_EXTENT_FLOOR, &mut hint, "radius");
        }
        ColliderShape::CapsuleX { half_height, radius } => {
            size_row(inspector, "Half Width", half_height, CAPSULE_HALF_HEIGHT_FLOOR, &mut hint, "half_height");
            size_row(inspector, "Cap Radius", radius, COLLIDER_EXTENT_FLOOR, &mut hint, "radius");
        }
        ColliderShape::Capsule { a, b, radius } => {
            // The ends are positions in the collider's frame, so they take the offset's soft
            // range and no floor: a zero-length segment is a ball, not a degenerate shape.
            inspector.vec2("A", *a, ranges::OFFSET).assign(a, &mut hint, "a");
            inspector.vec2("B", *b, ranges::OFFSET).assign(b, &mut hint, "b");
            size_row(inspector, "Radius", radius, COLLIDER_EXTENT_FLOOR, &mut hint, "radius");
        }
        // Its parts are edited one by one, each as a leaf.
        ColliderShape::Compound(_) => {}
    }
    hint.map(|hint| (new, hint))
}

/// One size of a shape, never below `floor`.
fn size_row(
    inspector: &mut EditableInspector<'_>,
    label: &str,
    size: &mut f32,
    floor: f32,
    hint: &mut Option<&'static str>,
    name: &'static str,
) {
    if let EditResult::Changed(edited) = inspector.f32(label, *size, ranges::COLLIDER_EXTENT) {
        *size = edited.max(floor);
        *hint = Some(name);
    }
}

#[cfg(test)]
mod tests;
