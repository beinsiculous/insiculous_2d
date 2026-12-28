//! Scene-component construction: `ComponentData` -> ECS components.
//!
//! Split from `scene_loader.rs` (file size); this is the loader half of the
//! scene schema. The inverse (World -> `ComponentData`) is the extractor table
//! in `scene_serializer/components.rs` — a new component type needs an arm
//! here, an extractor and a table row there, and the drift test proves the row.

use glam::Vec2;

use ecs::sprite_components::{AnimationClip, Camera, Sprite, SpriteAnimation, Transform2D};
use ecs::{EntityId, World};

use crate::scene_data::{ClipData, ComponentData, GridData, SceneLoadError};
#[cfg(feature = "physics")]
use crate::scene_data::{ColliderShapeData, RigidBodyTypeData};
use crate::texture_ref::TextureResolver;

use crate::scene_loader::SceneLoader;

/// Near clipping plane distance covering the entire 2D depth range a scene may use.
const CAMERA_NEAR: f32 = -1000.0;

/// Far clipping plane distance covering the entire 2D depth range a scene may use.
const CAMERA_FAR: f32 = 1000.0;

impl SceneLoader {
    /// Get a simple type name for component matching.
    ///
    /// This is an exhaustive match over every [`ComponentData`] variant; when adding
    /// a new variant here, the serializer table in `scene_serializer/components.rs`
    /// is the next required edit.
    pub(crate) fn component_type_name(component: &ComponentData) -> &str {
        match component {
            ComponentData::Transform2D { .. } => "Transform2D",
            ComponentData::Sprite { .. } => "Sprite",
            ComponentData::SpriteTiling { .. } => "SpriteTiling",
            ComponentData::Camera2D { .. } => "Camera2D",
            ComponentData::Tilemap { .. } => "Tilemap",
            ComponentData::GridBackdrop { .. } => "GridBackdrop",
            ComponentData::SpriteAnimation { .. } => "SpriteAnimation",
            ComponentData::ClipStateMachine { .. } => "ClipStateMachine",
            ComponentData::SoundEmitter { .. } => "SoundEmitter",
            ComponentData::RigidBody { .. } => "RigidBody",
            ComponentData::Collider { .. } => "Collider",
            ComponentData::UiLabel { .. } => "UiLabel",
            ComponentData::UiPanel { .. } => "UiPanel",
            ComponentData::UiButton { .. } => "UiButton",
            ComponentData::Behavior(_) => "Behavior",
            ComponentData::Scripts(_) => "Scripts",
            ComponentData::EntityTag { .. } => "EntityTag",
            ComponentData::Dynamic { component_type, .. } => component_type.as_str(),
        }
    }

    /// Add a component to an entity based on ComponentData
    pub(crate) fn add_component_to_entity(
        entity_id: EntityId,
        component: &ComponentData,
        world: &mut World,
        assets: &mut impl TextureResolver,
    ) -> Result<(), SceneLoadError> {
        match component {
            ComponentData::Transform2D {
                position,
                rotation,
                scale,
            } => {
                let transform = Transform2D {
                    position: Vec2::new(position.0, position.1),
                    rotation: *rotation,
                    scale: Vec2::new(scale.0, scale.1),
                };
                Self::add_component_logged(world, entity_id, transform);
            }

            ComponentData::Sprite {
                texture,
                offset,
                rotation,
                scale,
                color,
                depth,
                emissive,
                alpha_cutoff,
                tex_region,
                first_cell,
                visible,
            } => {
                let texture_handle = assets.resolve_texture(texture)?;
                let mut sprite = Sprite {
                    texture_handle: texture_handle.id,
                    offset: Vec2::new(offset.0, offset.1),
                    rotation: *rotation,
                    scale: Vec2::new(scale.0, scale.1),
                    color: (*color).into(),
                    depth: *depth,
                    visible: *visible,
                    emissive: *emissive,
                    alpha_cutoff: *alpha_cutoff,
                    tex_region: [tex_region.0, tex_region.1, tex_region.2, tex_region.3],
                    master_first_cell: None,
                };
                // A master saves its first cell as the whole texture. A PNG saves the cell beside
                // the region, because the whole texture is a region a scene can mean.
                let is_master = common::asset_path::is_aseprite_path(std::path::Path::new(texture));
                let shows_first_cell = if is_master {
                    *tex_region == crate::scene_data::default_tex_region()
                } else {
                    *first_cell == Some(*tex_region)
                };
                if shows_first_cell {
                    if let Some(sheet) = assets.sheet_for(texture) {
                        sprite.use_master_first_cell(sheet.grid.uv_rect(0));
                    } else if !is_master {
                        // A sheet file broken today may be repaired: keep the cut, and that it is a default.
                        sprite.use_master_first_cell(sprite.tex_region);
                    }
                }
                Self::add_component_logged(world, entity_id, sprite);
            }

            ComponentData::SpriteTiling { source_size, borders } => {
                let tiling = ecs::SpriteTiling {
                    source_size: (*source_size).into(),
                    borders: (*borders).into(),
                };
                if !tiling.is_valid() {
                    return Err(SceneLoadError::ComponentError(
                        "SpriteTiling needs finite source dimensions and nonnegative borders leaving at least one interior pixel per axis".into(),
                    ));
                }
                Self::add_component_logged(world, entity_id, tiling);
            }

            ComponentData::Camera2D {
                position,
                rotation,
                zoom,
                viewport_size,
                is_main_camera,
            } => {
                let camera = Camera {
                    position: Vec2::new(position.0, position.1),
                    rotation: *rotation,
                    zoom: *zoom,
                    viewport_size: Vec2::new(viewport_size.0, viewport_size.1),
                    is_main_camera: *is_main_camera,
                    near: CAMERA_NEAR,
                    far: CAMERA_FAR,
                };
                Self::add_component_logged(world, entity_id, camera);
            }

            ComponentData::Tilemap {
                tileset,
                width,
                height,
                tile_size,
                tiles,
                tile_uv_size,
                depth,
            } => {
                let texture_handle = assets.resolve_texture(tileset)?;
                let tilemap = ecs::Tilemap {
                    width: *width,
                    height: *height,
                    tile_size: *tile_size,
                    tileset: texture_handle.id,
                    tiles: tiles.clone(),
                    tile_uv_size: Vec2::new(tile_uv_size.0, tile_uv_size.1),
                    depth: *depth,
                };
                Self::add_component_logged(world, entity_id, tilemap);
            }

            ComponentData::GridBackdrop {
                topology,
                draw_order,
                cols,
                rows,
                spacing,
                color,
                emissive,
                visible,
                stiffness,
                damping,
                rest_pull,
                rest_alpha_fraction,
                activity_attack,
                activity_release,
                activity_displacement_ref,
                activity_velocity_ref,
            } => {
                let backdrop = ecs::GridBackdrop {
                    topology: *topology,
                    draw_order: *draw_order,
                    cols: *cols,
                    rows: *rows,
                    spacing: *spacing,
                    color: (*color).into(),
                    emissive: *emissive,
                    visible: *visible,
                    stiffness: *stiffness,
                    damping: *damping,
                    rest_pull: *rest_pull,
                    rest_alpha_fraction: *rest_alpha_fraction,
                    activity_attack: *activity_attack,
                    activity_release: *activity_release,
                    activity_displacement_ref: *activity_displacement_ref,
                    activity_velocity_ref: *activity_velocity_ref,
                };
                Self::add_component_logged(world, entity_id, backdrop);
            }

            ComponentData::SpriteAnimation {
                sheet,
                grid,
                clips,
                autoplay,
            } => {
                let animation =
                    Self::build_sprite_animation(sheet.as_deref(), *grid, clips, autoplay.as_deref(), assets);
                warn_if_inert(&animation, entity_id);
                Self::add_component_logged(world, entity_id, animation);
            }

            ComponentData::ClipStateMachine { initial, states } => {
                let machine = ecs::ClipStateMachine::new(initial.clone(), states.clone());
                warn_if_stateless(&machine, entity_id);
                Self::add_component_logged(world, entity_id, machine);
            }

            ComponentData::SoundEmitter {
                sound,
                volume,
                play_on_spawn,
                looping,
                spatial,
            } => {
                let emitter = checked_sound_emitter(ecs::SoundEmitter {
                    sound: sound.clone(),
                    volume: *volume,
                    play_on_spawn: *play_on_spawn,
                    looping: *looping,
                    spatial: *spatial,
                })?;
                Self::add_component_logged(world, entity_id, emitter);
            }

            #[cfg(feature = "physics")]
            ComponentData::RigidBody {
                body_type,
                velocity,
                angular_velocity,
                gravity_scale,
                linear_damping,
                angular_damping,
                can_rotate,
                ccd_enabled,
            } => {
                let mut rigid_body = rigid_body_of_type(*body_type);
                rigid_body.velocity = Vec2::new(velocity.0, velocity.1);
                rigid_body.angular_velocity = *angular_velocity;
                rigid_body.gravity_scale = *gravity_scale;
                rigid_body.linear_damping = *linear_damping;
                rigid_body.angular_damping = *angular_damping;
                rigid_body.can_rotate = *can_rotate;
                rigid_body.ccd_enabled = *ccd_enabled;

                Self::add_component_logged(world, entity_id, rigid_body);
            }

            #[cfg(not(feature = "physics"))]
            ComponentData::RigidBody { .. } => {
                log::warn!("RigidBody component in scene but physics feature is disabled");
            }

            #[cfg(feature = "physics")]
            ComponentData::Collider {
                shape,
                offset,
                is_sensor,
                friction,
                restitution,
            } => {
                use physics::components::Collider;

                let collider_shape = collider_shape_from_data(shape)?;
                let mut collider = Collider::new(collider_shape);
                collider.offset = Vec2::new(offset.0, offset.1);
                collider.is_sensor = *is_sensor;
                collider.friction = *friction;
                collider.restitution = *restitution;
                collider
                    .validate()
                    .map_err(|problem| SceneLoadError::ComponentError(format!("component 'Collider': {problem}")))?;

                Self::add_component_logged(world, entity_id, collider);
            }

            #[cfg(not(feature = "physics"))]
            ComponentData::Collider { .. } => {
                log::warn!("Collider component in scene but physics feature is disabled");
            }

            ComponentData::UiLabel { text, anchor, offset, font_size, color, visible } => {
                let label = ecs::UiLabel {
                    text: text.clone(),
                    anchor: *anchor,
                    offset: Vec2::new(offset.0, offset.1),
                    font_size: *font_size,
                    color: (*color).into(),
                    visible: *visible,
                };
                Self::add_component_logged(world, entity_id, label);
            }

            ComponentData::UiPanel {
                anchor,
                offset,
                size,
                background,
                border,
                border_width,
                visible,
            } => {
                let panel = ecs::UiPanel {
                    anchor: *anchor,
                    offset: Vec2::new(offset.0, offset.1),
                    size: Vec2::new(size.0, size.1),
                    background: (*background).into(),
                    border: (*border).into(),
                    border_width: *border_width,
                    visible: *visible,
                };
                Self::add_component_logged(world, entity_id, panel);
            }

            ComponentData::UiButton { text, id, anchor, offset, size, visible } => {
                let button = ecs::UiButton {
                    text: text.clone(),
                    id: id.clone(),
                    anchor: *anchor,
                    offset: Vec2::new(offset.0, offset.1),
                    size: Vec2::new(size.0, size.1),
                    visible: *visible,
                };
                Self::add_component_logged(world, entity_id, button);
            }

            ComponentData::Behavior(behavior) => {
                Self::add_component_logged(world, entity_id, behavior.clone());
            }

            ComponentData::EntityTag { tag } => {
                Self::add_component_logged(world, entity_id, ecs::behavior::EntityTag::new(tag.clone()));
            }

            ComponentData::Scripts(refs) => {
                let scripts = build_scripts(refs, entity_id, world);
                Self::add_component_logged(world, entity_id, scripts);
            }

            ComponentData::Dynamic { component_type, data } => {
                insert_dynamic_component(world, entity_id, component_type, data)?;
            }
        }

        Ok(())
    }

    /// Build a [`SpriteAnimation`] using the sheet's grid and clips when available.
    /// The scene's baked values still play when the metadata cannot be read.
    pub(crate) fn build_sprite_animation(
        sheet: Option<&str>,
        grid: GridData,
        clips: &[(String, ClipData)],
        autoplay: Option<&str>,
        assets: &mut impl TextureResolver,
    ) -> SpriteAnimation {
        let prepared = sheet.and_then(|path| assets.sheet_for(path));
        let (grid, clips) = match prepared {
            Some(data) => (data.grid, data.clips),
            None => (
                grid.into(),
                clips
                    .iter()
                    .map(|(name, clip)| (name.clone(), AnimationClip::from(clip.clone())))
                    .collect(),
            ),
        };

        let mut animation = SpriteAnimation {
            grid,
            clips,
            sheet: sheet.map(str::to_string),
            ..SpriteAnimation::default()
        };

        if let Some(name) = autoplay {
            if animation.has_clip(name) {
                let _ = animation.play(name);
            } else {
                if sheet.is_some_and(|path| common::asset_path::is_aseprite_path(std::path::Path::new(path))) {
                    animation.current_clip = Some(name.to_string());
                }
                log::warn!(
                    "Scene load: autoplay clip '{}' does not exist for sheet {:?}; leaving the animation stopped",
                    name,
                    sheet.unwrap_or("<none>")
                );
            }
        }

        animation
    }
}

/// Convert scene collider shape data into an engine physics `ColliderShape`.
///
/// An empty compound is refused here rather than at build time: a scene
/// authored with a jaw that has no arms is a defect the file's author can
/// fix, and a load that names it beats a step that silently collides with
/// nothing.
#[cfg(feature = "physics")]
fn collider_shape_from_data(
    shape: &ColliderShapeData,
) -> Result<physics::components::ColliderShape, SceneLoadError> {
    let shape = convert_collider_shape(shape);
    if shape.is_empty_compound() {
        return Err(SceneLoadError::EmptyCompoundCollider);
    }
    Ok(shape)
}

/// Convert the entire shape before validating: an empty nested part adds
/// no leaves, but does not invalidate its nonempty siblings.
#[cfg(feature = "physics")]
fn convert_collider_shape(shape: &ColliderShapeData) -> physics::components::ColliderShape {
    use physics::components::ColliderShape;

    match shape {
        ColliderShapeData::Box { half_extents } => ColliderShape::Box {
            half_extents: Vec2::new(half_extents.0, half_extents.1),
        },
        ColliderShapeData::Circle { radius } => ColliderShape::Circle { radius: *radius },
        ColliderShapeData::CapsuleY { half_height, radius } => ColliderShape::CapsuleY {
            half_height: *half_height,
            radius: *radius,
        },
        ColliderShapeData::CapsuleX { half_height, radius } => ColliderShape::CapsuleX {
            half_height: *half_height,
            radius: *radius,
        },
        ColliderShapeData::Capsule { a, b, radius } => ColliderShape::Capsule {
            a: Vec2::new(a.0, a.1),
            b: Vec2::new(b.0, b.1),
            radius: *radius,
        },
        ColliderShapeData::Compound(parts) => {
            ColliderShape::compound(parts.iter().map(convert_collider_shape).collect())
        }
    }
}

/// Create a new physics `RigidBody` matching the serialized body type.
#[cfg(feature = "physics")]
fn rigid_body_of_type(body_type: RigidBodyTypeData) -> physics::components::RigidBody {
    use physics::components::RigidBody;

    match body_type {
        RigidBodyTypeData::Dynamic => RigidBody::new_dynamic(),
        RigidBodyTypeData::Static => RigidBody::new_static(),
        RigidBodyTypeData::Kinematic => RigidBody::new_kinematic(),
    }
}

/// Build an [`ecs::Scripts`] component from serialized script references.
///
/// Entity params defer to a post-instantiate pass because target entities may
/// not exist yet. The pending target list is stored in a scene-load-scoped
/// World resource that `resolve_pending_script_targets` drains.
fn build_scripts(
    refs: &[crate::script_data::ScriptRefData],
    entity_id: EntityId,
    world: &mut World,
) -> ecs::Scripts {
    let mut pending = world
        .remove_resource::<crate::script_data::PendingScriptTargets>()
        .unwrap_or_default();
    let scripts = ecs::Scripts(
        refs.iter()
            .enumerate()
            .map(|(index, data)| {
                crate::script_data::script_ref_from_data(data, entity_id, index, &mut pending)
            })
            .collect(),
    );
    world.insert_resource(pending);
    scripts
}

/// A scene's `SoundEmitter` as the engine will play it, or why it cannot be: a binding
/// plays a part on the beat grid, so it neither follows the camera nor loops, and a
/// volume must be a level. `max_distance` is floored rather than refused, as the
/// inspector floors it; a binding's `volume` is kept as harmless data. The caller names
/// the entity.
fn checked_sound_emitter(mut emitter: ecs::SoundEmitter) -> Result<ecs::SoundEmitter, SceneLoadError> {
    let refuse = |problem: &str| {
        Err(SceneLoadError::ComponentError(format!("component 'SoundEmitter': {problem}")))
    };
    if emitter.sound.is_binding() && emitter.spatial.is_some() {
        return refuse("a binding emitter cannot be spatial: the song's voices are musical, not positional");
    }
    if emitter.sound.is_binding() && emitter.looping {
        return refuse("a binding emitter cannot loop: the binding plays its part, and the song has no loop for it");
    }
    if !emitter.volume.is_finite() || emitter.volume < 0.0 {
        return refuse(&format!("volume {} is not a level of 0 or more", emitter.volume));
    }
    if let Some(spatial) = emitter.spatial.as_mut() {
        // `max` keeps the floor when the authored value is NaN.
        spatial.max_distance = spatial.max_distance.max(ecs::Spatial::MIN_MAX_DISTANCE);
    }
    Ok(emitter)
}

/// Deserialize and attach a dynamic component through the global ECS component registry.
///
/// An unregistered component name is a hard load error: fail loud rather than
/// silently dropping authored data. Game-specific components require the game's
/// own binary (which registers them at startup); the standalone editor refuses
/// such scenes instead of corrupting them on re-save.
fn insert_dynamic_component(
    world: &mut World,
    entity_id: EntityId,
    component_type: &str,
    data: &serde_json::Value,
) -> Result<(), SceneLoadError> {
    ecs::with_global_registry(|registry| {
        if !registry.is_registered(component_type) {
            return Err(SceneLoadError::ComponentError(format!(
                "Unknown dynamic component '{}' — not registered. Game components \
                 are only editable from the game's own binary (which registers \
                 them at startup).",
                component_type
            )));
        }
        if !registry.is_persisted(component_type) {
            return Err(SceneLoadError::ComponentError(format!(
                "Component '{component_type}' is worked out while the game runs and is never saved, so a scene cannot hold it"
            )));
        }
        registry
            .insert_component(world, entity_id, component_type, data.clone())
            .map_err(|error| {
                SceneLoadError::ComponentError(format!(
                    "Failed to load dynamic component '{}': {}",
                    component_type, error
                ))
            })
    })
}

/// Warn if a loaded [`SpriteAnimation`] has neither a sheet nor clips.
///
/// Warn if a loaded [`ecs::ClipStateMachine`] starts in a state it has no row
/// for.
///
/// Such a machine can never select a clip — the state is the row's key — so
/// the authored table means nothing and the load says so rather than leaving
/// a component that silently does nothing.
fn warn_if_stateless(machine: &ecs::ClipStateMachine, entity_id: EntityId) {
    if !machine.has_state(machine.initial()) {
        log::warn!(
            "Scene load: ClipStateMachine on entity {entity_id:?} starts in '{}', which has no \
             row ({} row(s) in the table); it will play no clip",
            machine.initial(),
            machine.states().len()
        );
    }
}

/// A component with no sheet and no clips can never animate. Old-format scene
/// data (the pre-named-clip schema) parses successfully into this inert shape
/// because fields default — warn instead of silently loading a no-op component.
fn warn_if_inert(animation: &SpriteAnimation, entity_id: EntityId) {
    if animation.sheet.is_none() && animation.clips.is_empty() {
        log::warn!(
            "Scene load: SpriteAnimation on entity {entity_id:?} has no sheet and no \
             clips — it will never animate. Old-format scene data parses to this \
             inert default; re-author the component with clips or a sheet reference."
        );
    }
}
