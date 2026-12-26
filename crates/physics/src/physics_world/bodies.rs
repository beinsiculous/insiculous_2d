//! Body and collider management: add/remove and per-body accessors.

use glam::Vec2;
use rapier2d::prelude::*;

use ecs::EntityId;

use crate::components::{Collider, ColliderShape, RigidBody, RigidBodyType};

use super::{PhysicsWorld, SLEEP_THRESHOLD_METERS_PER_SECOND};

impl PhysicsWorld {
    /// Add a rigid body for an entity
    pub fn add_rigid_body(&mut self, entity: EntityId, body: &mut RigidBody, position: Vec2, rotation: f32) {
        // Remove existing body if any
        self.remove_rigid_body(entity);

        // Convert position from pixels to meters
        let position_meters = self.pixels_to_meters(position);
        let velocity_meters = self.pixels_to_meters(body.velocity);

        // Per-body-type builder setup; shared translation/rotation applied once below.
        let builder = match body.body_type {
            RigidBodyType::Dynamic => {
                RigidBodyBuilder::dynamic().linvel(velocity_meters).angvel(body.angular_velocity)
            }
            RigidBodyType::Static => RigidBodyBuilder::fixed(),
            // Note: no linvel/angvel here — rapier ignores velocities on
            // position-based kinematic bodies (move them via
            // `set_kinematic_target` instead).
            RigidBodyType::Kinematic => RigidBodyBuilder::kinematic_position_based(),
        };
        let rigid_body = builder
            .translation(position_meters)
            .rotation(rotation)
            .build();

        let handle = self.rigid_body_set.insert(rigid_body);
        body.handle = Some(handle);

        self.entity_to_body.insert(entity, handle);
        self.body_to_entity.insert(handle, entity);
        self.configure_rigid_body(entity, body);

        log::trace!("Added rigid body for entity {:?}", entity);
    }

    /// Give `entity`'s live body the type, gravity scale, damping, rotation lock and CCD of
    /// `body`, in place: its pose, its colliders and their contacts stay, and so does its
    /// velocity unless it becomes static; a body that may not rotate stops turning. `body`'s own velocities are not read.
    pub(crate) fn configure_rigid_body(&mut self, entity: EntityId, body: &RigidBody) {
        let Some(rigid_body) = self
            .entity_to_body
            .get(&entity)
            .and_then(|handle| self.rigid_body_set.get_mut(*handle))
        else {
            return;
        };
        let is_dynamic = body.body_type == RigidBodyType::Dynamic;
        let rapier_type = match body.body_type {
            RigidBodyType::Dynamic => rapier2d::prelude::RigidBodyType::Dynamic,
            RigidBodyType::Static => rapier2d::prelude::RigidBodyType::Fixed,
            RigidBodyType::Kinematic => rapier2d::prelude::RigidBodyType::KinematicPositionBased,
        };
        rigid_body.set_body_type(rapier_type, true);
        rigid_body.set_gravity_scale(body.gravity_scale, true);
        rigid_body.set_linear_damping(body.linear_damping);
        rigid_body.set_angular_damping(body.angular_damping);
        // A kinematic body turns to its target whatever `can_rotate` says.
        let is_locked = is_dynamic && !body.can_rotate;
        rigid_body.lock_rotations(is_locked, true);
        if is_locked {
            // The lock holds off torques; a spin the body already has would go on.
            rigid_body.set_angvel(0.0, true);
        }
        rigid_body.enable_ccd(body.ccd_enabled && body.body_type != RigidBodyType::Static);
        if is_dynamic {
            let mut activation = RigidBodyActivation::active();
            activation.normalized_linear_threshold = SLEEP_THRESHOLD_METERS_PER_SECOND;
            *rigid_body.activation_mut() =
                if self.config.allow_sleeping { activation } else { RigidBodyActivation::cannot_sleep() };
        }
    }

    /// Add a collider for an entity
    pub fn add_collider(
        &mut self,
        entity: EntityId,
        collider: &mut Collider,
        rigid_body: Option<&RigidBody>,
    ) {
        // Remove existing collider if any
        self.remove_collider(entity);

        // An invalid collider is a defect, and the only honest answer is to
        // collide with nothing: rapier panics on an empty compound, a NaN
        // spreads to every body touched, and a stand-in box would collide
        // where nothing is drawn. The refusal is logged once — `PhysicsSystem` records it in
        // the entity's baseline, so the sync does not retry it every frame.
        if let Err(reason) = collider.validate() {
            collider.handle = None;
            log::error!("Refusing to build a collider for entity {:?}: {reason}", entity);
            return;
        }

        // Create rapier shape (converting from pixels to meters)
        let shape: SharedShape = self.shared_shape_for(&collider.shape.flattened());

        // Build collider
        let offset = self.pixels_to_meters(collider.offset);
        let mut builder = ColliderBuilder::new(shape)
            .translation(offset)
            .friction(collider.friction)
            .restitution(collider.restitution)
            .sensor(collider.is_sensor)
            .active_events(ActiveEvents::COLLISION_EVENTS);

        // Set collision groups using InteractionGroups
        let groups = InteractionGroups::new(
            Group::from_bits_truncate(collider.collision_groups),
            Group::from_bits_truncate(collider.collision_filter),
            InteractionTestMode::And,
        );
        builder = builder.collision_groups(groups);

        let rapier_collider = builder.build();

        // Insert collider, attached to the entity's authoritative rigid body if tracked.
        let parent_handle = rigid_body
            .and_then(|body| self.entity_to_body.get(&entity).copied().or(body.handle));
        let handle = if let Some(body_handle) = parent_handle {
            self.collider_set.insert_with_parent(
                rapier_collider,
                body_handle,
                &mut self.rigid_body_set,
            )
        } else {
            self.collider_set.insert(rapier_collider)
        };

        collider.handle = Some(handle);
        self.entity_to_collider.insert(entity, handle);
        self.collider_to_entity.insert(handle, entity);

        log::trace!("Added collider for entity {:?}", entity);
    }

    /// The rapier shape for an ECS collider shape, in meters.
    ///
    /// A compound becomes one rapier compound whose parts all sit on the
    /// collider's frame — the parts are flattened leaves, since rapier
    /// panics on a compound passed as another compound's part.
    fn shared_shape_for(&self, shape: &ColliderShape) -> SharedShape {
        match shape {
            ColliderShape::Box { half_extents } => {
                let half_extents_meters = self.pixels_to_meters(*half_extents);
                SharedShape::cuboid(half_extents_meters.x, half_extents_meters.y)
            }
            ColliderShape::Circle { radius } => {
                SharedShape::ball(self.pixels_to_meters_scalar(*radius))
            }
            ColliderShape::CapsuleY { half_height, radius } => SharedShape::capsule_y(
                self.pixels_to_meters_scalar(*half_height),
                self.pixels_to_meters_scalar(*radius),
            ),
            ColliderShape::CapsuleX { half_height, radius } => SharedShape::capsule_x(
                self.pixels_to_meters_scalar(*half_height),
                self.pixels_to_meters_scalar(*radius),
            ),
            ColliderShape::Capsule { a, b, radius } => {
                let a_meters = self.pixels_to_meters(*a);
                let b_meters = self.pixels_to_meters(*b);
                SharedShape::capsule(
                    a_meters,
                    b_meters,
                    self.pixels_to_meters_scalar(*radius),
                )
            }
            ColliderShape::Compound(parts) => SharedShape::compound(
                parts
                    .iter()
                    .map(|part| (Pose::IDENTITY, self.shared_shape_for(part)))
                    .collect(),
            ),
        }
    }

    /// Remove a rigid body for an entity
    pub fn remove_rigid_body(&mut self, entity: EntityId) {
        if let Some(handle) = self.entity_to_body.remove(&entity) {
            self.body_to_entity.remove(&handle);
            self.rigid_body_set.remove(
                handle,
                &mut self.island_manager,
                &mut self.collider_set,
                &mut self.impulse_joint_set,
                &mut self.multibody_joint_set,
                &mut self.soft_body_set,
                true, // remove colliders attached to this body
            );
            log::trace!("Removed rigid body for entity {:?}", entity);
        }
    }

    /// Remove a collider for an entity
    pub fn remove_collider(&mut self, entity: EntityId) {
        if let Some(handle) = self.entity_to_collider.remove(&entity) {
            self.collider_to_entity.remove(&handle);
            self.collider_set.remove(
                handle,
                &mut self.island_manager,
                &mut self.rigid_body_set,
                &mut self.soft_body_set,
                true,
            );
            log::trace!("Removed collider for entity {:?}", entity);
        }
    }

    /// Remove all physics objects for an entity
    pub fn remove_entity(&mut self, entity: EntityId) {
        self.remove_rigid_body(entity);
        self.remove_collider(entity);
    }

    /// All entities that currently have a rigid body or collider here.
    ///
    /// Used by `PhysicsSystem` to garbage-collect physics state for entities
    /// that were removed from the ECS without going through `destroy_entity`.
    pub(crate) fn tracked_entities(&self) -> Vec<EntityId> {
        let mut entities: Vec<EntityId> = self.entity_to_body.keys().copied().collect();
        for entity in self.entity_to_collider.keys() {
            if !self.entity_to_body.contains_key(entity) {
                entities.push(*entity);
            }
        }
        entities.sort_unstable();
        entities
    }

    /// Look up the rapier body for an entity (entity map → body set).
    fn body(&self, entity: EntityId) -> Option<&rapier2d::dynamics::RigidBody> {
        let handle = self.entity_to_body.get(&entity)?;
        self.rigid_body_set.get(*handle)
    }

    /// Look up the rapier body for an entity, mutably (entity map → body set).
    fn body_mut(&mut self, entity: EntityId) -> Option<&mut rapier2d::dynamics::RigidBody> {
        let handle = *self.entity_to_body.get(&entity)?;
        self.rigid_body_set.get_mut(handle)
    }

    /// Get the position and rotation of a rigid body
    pub fn get_body_transform(&self, entity: EntityId) -> Option<(Vec2, f32)> {
        let body = self.body(entity)?;
        Some((self.meters_to_pixels(body.translation()), body.rotation().angle()))
    }

    /// Get the velocity of a rigid body
    pub fn get_body_velocity(&self, entity: EntityId) -> Option<(Vec2, f32)> {
        let body = self.body(entity)?;
        Some((self.meters_to_pixels(body.linvel()), body.angvel()))
    }

    /// Set the position and rotation of a rigid body
    pub(crate) fn set_body_transform(&mut self, entity: EntityId, position: Vec2, rotation: f32) {
        let position_meters = self.pixels_to_meters(position);

        if let Some(body) = self.body_mut(entity) {
            body.set_translation(position_meters, true);
            body.set_rotation(Rotation::new(rotation), true);
        }
    }

    /// Place a standalone (bodyless) rapier collider at the entity's world
    /// transform plus its rotated local offset.
    pub(crate) fn set_standalone_collider_transform(
        &mut self,
        entity: EntityId,
        position: Vec2,
        rotation: f32,
        offset: Vec2,
    ) {
        let Some(&handle) = self.entity_to_collider.get(&entity) else {
            return;
        };
        let (sin, cos) = rotation.sin_cos();
        let rotated_offset = Vec2::new(
            offset.x * cos - offset.y * sin,
            offset.x * sin + offset.y * cos,
        );
        let world_meters = self.pixels_to_meters(position + rotated_offset);
        if let Some(collider) = self.collider_set.get_mut(handle) {
            collider.set_translation(world_meters);
            collider.set_rotation(Rotation::new(rotation));
        }
    }

    /// Set the next kinematic position (for kinematic bodies)
    ///
    /// This is the proper way to move kinematic_position_based bodies.
    /// The body will move to this position during the next physics step,
    /// properly interacting with other bodies along the way.
    pub fn set_kinematic_target(&mut self, entity: EntityId, position: Vec2, rotation: f32) {
        let position_meters = self.pixels_to_meters(position);

        if let Some(body) = self.body_mut(entity) {
            body.set_next_kinematic_translation(position_meters);
            body.set_next_kinematic_rotation(Rotation::new(rotation));
        }
    }

    /// Set the velocity of a rigid body.
    ///
    /// Note: if the entity hasn't been synced to Rapier yet (e.g., just
    /// spawned this frame), this will silently no-op. Callers that need
    /// deferred-safe behavior should use [`PhysicsSystem::set_velocity`]
    /// instead, which buffers until the body is live.
    ///
    /// [`PhysicsSystem::set_velocity`]: crate::PhysicsSystem::set_velocity
    pub fn set_velocity(&mut self, entity: EntityId, linear: Vec2, angular: f32) {
        let velocity_meters = self.pixels_to_meters(linear);

        if let Some(body) = self.body_mut(entity) {
            body.set_linvel(velocity_meters, true);
            body.set_angvel(angular, true);
        }
    }

    /// Apply an impulse to a rigid body
    pub fn apply_impulse(&mut self, entity: EntityId, impulse: Vec2) {
        let impulse_meters = self.pixels_to_meters(impulse);

        if let Some(body) = self.body_mut(entity) {
            body.apply_impulse(impulse_meters, true);
        }
    }

    /// Return the authoritative rapier rigid body handle tracked for `entity`.
    pub(crate) fn rigid_body_handle(
        &self,
        entity: EntityId,
    ) -> Option<rapier2d::dynamics::RigidBodyHandle> {
        self.entity_to_body.get(&entity).copied()
    }

    /// Check if an entity has a rigid body
    pub fn has_rigid_body(&self, entity: EntityId) -> bool {
        self.entity_to_body.contains_key(&entity)
    }

    /// Check if an entity has a collider
    pub fn has_collider(&self, entity: EntityId) -> bool {
        self.entity_to_collider.contains_key(&entity)
    }

    /// Get the number of rigid bodies
    #[cfg(test)]
    pub fn rigid_body_count(&self) -> usize {
        self.rigid_body_set.len()
    }

    /// Get the number of colliders
    #[cfg(test)]
    pub fn collider_count(&self) -> usize {
        self.collider_set.len()
    }
}
