//! The editor's component registry — the single source of truth for every
//! component type the editor can capture, restore, add, remove, and inspect.
//!
//! All per-component dispatch (undo/redo capture, add-component popup,
//! inspector blocks) is generated from ONE `editor_component_registry!`
//! invocation below. **To make a new component editor-visible, add one line
//! to that invocation** — no match statements elsewhere need to change.

use ecs::behavior::{Behavior, BehaviorState, EntityTag};
use ecs::clip_state_machine::ClipStateMachine;
use ecs::grid_backdrop::GridBackdrop;
use ecs::hierarchy::GlobalTransform2D;
use ecs::sound_emitter::SoundEmitter;
use ecs::sprite_components::{Name, Sprite, SpriteAnimation};
use ecs::SpriteTiling;
use ecs::tilemap::Tilemap;
use ecs::ui_components::{UiButton, UiLabel, UiPanel};
use ecs::{EntityId, World};
use physics::components::{Collider, RigidBody};

pub mod component_ref;
pub use component_ref::ComponentRef;
pub mod ops;
pub use ops::{apply_component_menu_action, validate_component_write, ComponentActionOutcome};

use crate::behavior_editor::edit_behavior;
use crate::commands::{CommandHistory, RemoveComponentCommand};
use crate::component_editors::{
    edit_collider, edit_entity_tag, edit_grid_backdrop, edit_name,
    edit_rigid_body, edit_sound_emitter, edit_sprite, edit_sprite_animation, edit_sprite_tiling, edit_transform2d,
};
use crate::script_editor::edit_scripts;
use crate::ui_component_editors::{edit_ui_button, edit_ui_label, edit_ui_panel};
use crate::inspector::inspect_component;
use crate::{EditableInspector, InspectorFrame};

/// Expands one component's editable-inspector block for
/// [`edit_all_components`] — dispatched on the edit spec written in the
/// registry: `{ edit <fn> => <SetCommand> }` renders field editors with
/// undo-recorded writeback, `{ readonly }` renders the registry header with
/// a remove button plus the serde-based read-only display.
macro_rules! registry_edit_block {
    (@command $ty:ty, $entity:expr, $old:expr, $new:expr, $hint:expr) => {
        Box::new(crate::commands::SetComponentCommand::<$ty>::new($entity, $old, $new, $hint))
    };
    (@command $ty:ty, $entity:expr, $old:expr, $new:expr, $hint:expr, $command:ident) => {
        Box::new(crate::commands::$command::new($entity, $old, $new, $hint))
    };
    // Editable, NOT removable (builtin): the editor fn renders its own header.
    (@fixed $name:ident, $ty:ty, (edit $edit_fn:ident),
     $frame:ident, $world:ident, $entity:ident, $history:ident, $y:ident,
     $idx:ident, $removals:ident, $extras:ident) => {
        if let Some(value) = $world.get::<$ty>($entity).cloned() {
            let can_reset = crate::component_header::supports_component_ops(stringify!($name));
            $y += $frame.section_gap;
            let mut inspector = EditableInspector::new($frame.ui, $frame.field_style, $frame.x, $y)
                .with_component_index($idx)
                .with_width($frame.width)
                .with_read_only($frame.read_only)
                .with_header_actions(false, can_reset)
                .with_collapsed($extras.inspector_state.is_collapsed(stringify!($name)))
                .with_advanced_open($extras.inspector_state.is_advanced_open(stringify!($name)))
                .with_color_editor(
                    $extras.inspector_state.color_editor_field($entity, stringify!($name)),
                    $extras.inspector_state.take_color_edit_for($entity, stringify!($name)),
                )
                .with_scroll_target($extras.scroll_target);
            let edit = $edit_fn(&mut inspector, &value, &mut *$extras);
            $extras.warnings.append(&mut inspector.take_warnings());
            if $extras.scroll_target_y.is_none() {
                $extras.scroll_target_y = inspector.scroll_target_y();
            }
            settle_inspector_toggles(&mut inspector, stringify!($name), $entity, can_reset, $extras.inspector_state);
            $y = inspector.y();
            crate::component_editors::apply_component_edit($world, $entity, &value, edit, $history, |e, old, new, hint| {
                Box::new(crate::commands::SetComponentCommand::<$ty>::new(e, old, new, hint))
            });
            $idx += 1;
        }
    };
    // Editable + removable: action buttons render inside the editor fn's header.
    (@removable $name:ident, $ty:ty, (edit $edit_fn:ident $(=> $command:ident)?),
     $frame:ident, $world:ident, $entity:ident, $history:ident, $y:ident,
     $idx:ident, $removals:ident, $extras:ident) => {
        if let Some(value) = $world.get::<$ty>($entity).cloned() {
            $y += $frame.section_gap;
            let mut inspector = EditableInspector::new($frame.ui, $frame.field_style, $frame.x, $y)
                .with_component_index($idx)
                .with_width($frame.width)
                .with_read_only($frame.read_only)
                .with_header_actions(true, true)
                .with_collapsed($extras.inspector_state.is_collapsed(stringify!($name)))
                .with_advanced_open($extras.inspector_state.is_advanced_open(stringify!($name)))
                .with_color_editor(
                    $extras.inspector_state.color_editor_field($entity, stringify!($name)),
                    $extras.inspector_state.take_color_edit_for($entity, stringify!($name)),
                )
                .with_scroll_target($extras.scroll_target);
            let edit = $edit_fn(&mut inspector, &value, &mut *$extras);
            $extras.warnings.append(&mut inspector.take_warnings());
            if $extras.scroll_target_y.is_none() {
                $extras.scroll_target_y = inspector.scroll_target_y();
            }
            if settle_inspector_toggles(&mut inspector, stringify!($name), $entity, true, $extras.inspector_state) {
                $removals.push(ComponentKind::$name);
            }
            $y = inspector.y();
            crate::component_editors::apply_component_edit($world, $entity, &value, edit, $history, |e, old, new, hint| {
                registry_edit_block!(@command $ty, e, old, new, hint $(, $command)?)
            });
            $idx += 1;
        }
    };
    // Read-only + removable: registry header with actions + serde inspection
    // (components without a field editor yet).
    (@removable $name:ident, $ty:ty, (readonly),
     $frame:ident, $world:ident, $entity:ident, $history:ident, $y:ident,
     $idx:ident, $removals:ident, $extras:ident) => {
        if $world.get::<$ty>($entity).is_some() {
            $y += $frame.section_gap;
            let mut inspector = EditableInspector::new($frame.ui, $frame.field_style, $frame.x, $y)
                .with_component_index($idx)
                .with_width($frame.width)
                .with_read_only($frame.read_only)
                .with_header_actions(true, true)
                .with_collapsed($extras.inspector_state.is_collapsed(stringify!($name)))
                .with_advanced_open($extras.inspector_state.is_advanced_open(stringify!($name)))
                .with_color_editor(
                    $extras.inspector_state.color_editor_field($entity, stringify!($name)),
                    $extras.inspector_state.take_color_edit_for($entity, stringify!($name)),
                )
                .with_scroll_target($extras.scroll_target);
            if inspector.header_with_remove(stringify!($name)) {
                $removals.push(ComponentKind::$name);
            }
            if $extras.scroll_target_y.is_none() {
                $extras.scroll_target_y = inspector.scroll_target_y();
            }
            settle_inspector_toggles(&mut inspector, stringify!($name), $entity, true, $extras.inspector_state);
            $y = inspector.y();
            if !$extras.inspector_state.is_collapsed(stringify!($name)) {
                if let Some(value) = $world.get::<$ty>($entity) {
                    $y = inspect_component($frame.ui, "", value, $frame.x + 16.0, $y, $frame.inspect_style);
                }
            }
            $idx += 1;
        }
    };
}

/// Drain one component block's header, action, disclosure and swatch clicks into
/// the inspector's view state. Returns `true` if the remove button was clicked.
fn settle_inspector_toggles(
    inspector: &mut EditableInspector<'_>,
    type_name: &str,
    entity: EntityId,
    can_reset: bool,
    state: &mut crate::InspectorState,
) -> bool {
    let toggles = inspector.take_toggles();
    if toggles.header {
        state.toggle_collapsed(type_name);
    }
    if toggles.reset_clicked {
        state.queue_component_action(crate::context_menu::ComponentMenuAction {
            entity,
            component: type_name.to_string(),
            kind: crate::context_menu::ComponentMenuKind::Reset,
        });
    }
    if let Some(anchor) = toggles.menu_request {
        state.request_component_menu(crate::inspector_state::ComponentMenuRequest {
            entity,
            component: type_name.to_string(),
            anchor,
            can_reset,
        });
    }
    if toggles.advanced {
        state.toggle_advanced(type_name);
    }
    if let Some(row) = toggles.color_row_seen {
        state.note_color_row(row.anchor, row.value);
    }
    if let Some(row) = toggles.open_color_editor {
        state.open_color_editor(
            crate::ColorEditorTarget {
                entity,
                component: type_name.to_string(),
                field_index: row.field_index,
            },
            row.anchor,
            row.value,
        );
    }
    toggles.remove_clicked
}

mod category;

pub use category::{categorized_components, ComponentCategory};

/// Generates the editor's component dispatch from a single component list.
///
/// Sections:
/// - `hidden`: captured for undo/redo only (always present on entities,
///   never inspected or removable) — e.g. `GlobalTransform2D`.
/// - `builtin`: captured AND inspected, but never addable/removable —
///   e.g. `Transform2D`.
/// - `removable`: full lifecycle (capture, inspect, add, remove), each
///   tagged with a `ComponentCategory` for the add-component popup.
macro_rules! editor_component_registry {
    (
        hidden:    [ $( $h:ident => $h_ty:ty ),+ $(,)? ],
        builtin:   [ $( $b:ident => $b_ty:ty { $($b_edit:tt)+ } ),+ $(,)? ],
        removable: [ $( $r:ident => $r_ty:ty : $cat:ident { $($r_edit:tt)+ } ),+ $(,)? ] $(,)?
    ) => {
        /// A captured component value for undo/redo storage.
        ///
        /// Typed variants store a cloned concrete component; `Dynamic` holds
        /// a registry-name + serde value for any component the dynamic tier
        /// covers (game-registered types).
        #[derive(Debug, Clone)]
        pub enum StoredComponent {
            $( $h($h_ty), )+
            $( $b($b_ty), )+
            $( $r($r_ty), )+
            /// A dynamic-tier component (registered in the ecs global
            /// registry, no typed editor entry): restored via the registry's
            /// insert fn pointer.
            Dynamic { name: String, value: serde_json::Value },
        }

        impl StoredComponent {
            /// Add this stored component to an entity in the world.
            pub fn apply_to(&self, world: &mut World, entity: EntityId) {
                match self {
                    $( Self::$h(c) => { world.add_component(&entity, Clone::clone(c)).ok(); } )+
                    $( Self::$b(c) => { world.add_component(&entity, Clone::clone(c)).ok(); } )+
                    $( Self::$r(c) => { world.add_component(&entity, Clone::clone(c)).ok(); } )+
                    Self::Dynamic { name, value } => dynamic::apply_dynamic(world, entity, name, value),
                }
            }
        }

        /// Capture all known component types from an entity into a `Vec<StoredComponent>`.
        ///
        /// Reads every TYPED registry component first, then every dynamic-tier
        /// component present on the entity (sorted by name). Hierarchy
        /// components (Parent, Children) are deliberately excluded —
        /// hierarchy is managed separately by the command implementations.
        pub fn capture_all_components(world: &World, entity: EntityId) -> Vec<StoredComponent> {
            let mut components = Vec::new();
            $( if let Some(c) = world.get::<$h_ty>(entity) {
                components.push(StoredComponent::$h(Clone::clone(c)));
            } )+
            $( if let Some(c) = world.get::<$b_ty>(entity) {
                components.push(StoredComponent::$b(Clone::clone(c)));
            } )+
            $( if let Some(c) = world.get::<$r_ty>(entity) {
                components.push(StoredComponent::$r(Clone::clone(c)));
            } )+
            dynamic::capture_dynamic_components(world, entity, &mut components);
            components
        }

        /// The `TypeId` of every TYPED registry component (macro entries
        /// only — the dynamic tier's ids come from the global registry).
        pub fn registered_typed_component_type_ids() -> Vec<std::any::TypeId> {
            vec![
                $( std::any::TypeId::of::<$h_ty>(), )+
                $( std::any::TypeId::of::<$b_ty>(), )+
                $( std::any::TypeId::of::<$r_ty>(), )+
            ]
        }

        /// The `TypeId` of every component type this registry captures and
        /// restores — typed entries PLUS the dynamic tier.
        /// Snapshot code diffs an entity's actual components
        /// (`World::component_types`) against this set to detect component
        /// types that would be silently lost by a capture/restore round-trip.
        ///
        /// Components that store `EntityId` references need snapshot-reference
        /// auditing (repair or exclusion) before being registered — restored
        /// references to entities that are not part of the same snapshot
        /// dangle. No registered component stores `EntityId` today; dynamic
        /// components are documented as forbidden from storing raw ids.
        pub fn registered_component_type_ids() -> Vec<std::any::TypeId> {
            let mut ids = registered_typed_component_type_ids();
            ids.extend(dynamic::dynamic_component_type_ids());
            ids
        }

        /// The component kinds that can be added to / removed from entities.
        ///
        /// This is THE editor-wide `ComponentKind` — commands, the inspector,
        /// and the add-component popup all share it.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum ComponentKind {
            $( $r, )+
        }

        impl ComponentKind {
            /// All removable component kinds, in registry order.
            pub const ALL: &'static [ComponentKind] = &[ $( ComponentKind::$r, )+ ];

            /// Human-readable display name (matches the type name).
            pub fn display_name(self) -> &'static str {
                match self { $( Self::$r => stringify!($r), )+ }
            }

            /// Category for the add-component popup.
            pub fn category(self) -> ComponentCategory {
                match self { $( Self::$r => ComponentCategory::$cat, )+ }
            }

            /// Add a default instance of this component to an entity.
            pub fn add_default(self, world: &mut World, entity: EntityId) {
                match self {
                    $( Self::$r => { world.add_component(&entity, <$r_ty>::default()).ok(); } )+
                }
            }

            /// Capture the current value of this component, if present.
            pub fn capture(self, world: &World, entity: EntityId) -> Option<StoredComponent> {
                match self {
                    $( Self::$r => world.get::<$r_ty>(entity)
                        .map(|c| StoredComponent::$r(Clone::clone(c))), )+
                }
            }

            /// Remove this component from an entity (no-op if absent).
            pub fn remove(self, world: &mut World, entity: EntityId) {
                match self {
                    $( Self::$r => { world.remove_component::<$r_ty>(&entity).ok(); } )+
                }
            }

            /// Whether the entity currently has this component.
            pub fn is_present(self, world: &World, entity: EntityId) -> bool {
                match self {
                    $( Self::$r => world.get::<$r_ty>(entity).is_some(), )+
                }
            }
        }

        /// Render the editable inspector for every present component
        /// (builtin + removable, in registry order): field editors with
        /// undo-recorded writeback via [`apply_component_edit`], remove [X]
        /// buttons (removals executed as commands), and a serde read-only
        /// display for components marked `readonly` in the registry.
        ///
        /// Returns `(next_y, component_count)` — the count feeds the
        /// add-component popup's widget-id offsets.
        pub fn edit_all_components(
            frame: &mut InspectorFrame<'_>,
            world: &mut World,
            entity: EntityId,
            history: &mut CommandHistory,
            mut y: f32,
            extras: &mut crate::InspectorExtras<'_>,
        ) -> (f32, usize) {
            let mut component_index: usize = 0;
            let mut removals: Vec<ComponentKind> = Vec::new();

            $( registry_edit_block!(@fixed $b, $b_ty, ($($b_edit)+),
                frame, world, entity, history, y, component_index, removals, extras); )+
            $( registry_edit_block!(@removable $r, $r_ty, ($($r_edit)+),
                frame, world, entity, history, y, component_index, removals, extras); )+

            // Dynamic-tier components render read-only (serde display) with
            // a remove [X] — typed field editors are the opt-in overlay this
            // registry provides, and game types don't have one.
            let mut dynamic_removals: Vec<String> = Vec::new();
            y = dynamic::render_dynamic_edit_blocks(
                frame, world, entity, y,
                &mut component_index, &mut dynamic_removals,
                extras.inspector_state,
            );

            for kind in &removals {
                let cmd = RemoveComponentCommand::new(entity, *kind);
                history.execute(Box::new(cmd), world);
                log::info!("Removed component: {}", kind.display_name());
            }
            for name in dynamic_removals {
                log::info!("Removed dynamic component: {}", name);
                let cmd = RemoveComponentCommand::dynamic(entity, name);
                history.execute(Box::new(cmd), world);
            }

            (y, component_index)
        }

        /// Names of every component the command API may `set` (builtin +
        /// removable in registry order, then dynamic-tier names sorted) —
        /// hidden entries excluded, and `Name` excluded too (it is set
        /// through the `rename` verb, which also covers entities without
        /// one). Typed names are borrowed; dynamic names are owned (F2).
        pub fn settable_component_names() -> Vec<std::borrow::Cow<'static, str>> {
            use std::borrow::Cow;
            let mut names: Vec<Cow<'static, str>> = Vec::new();
            $( if stringify!($b) != "Name" { names.push(Cow::Borrowed(stringify!($b))); } )+
            $( names.push(Cow::Borrowed(stringify!($r))); )+
            names.extend(dynamic::dynamic_component_names().into_iter().map(Cow::Owned));
            names
        }

        /// Deserialize a `StoredComponent` from a JSON value by registry
        /// type name — the write-path mirror of `capture_all_values`.
        /// Unknown typed names fall through to the dynamic tier.
        pub fn stored_component_from_json(
            name: &str,
            value: serde_json::Value,
        ) -> Result<StoredComponent, String> {
            match name {
                $( stringify!($b) => serde_json::from_value::<$b_ty>(value)
                    .map(StoredComponent::$b)
                    .map_err(|e| format!("bad {} value: {e}", stringify!($b))), )+
                $( stringify!($r) => serde_json::from_value::<$r_ty>(value)
                    .map(StoredComponent::$r)
                    .map_err(|e| format!("bad {} value: {e}", stringify!($r))), )+
                other => dynamic::stored_dynamic_from_json(other, value),
            }
        }

        /// Construct the default stored value for any resettable component.
        pub fn default_stored_component(name: &str) -> Result<StoredComponent, String> {
            match name {
                "Name" => Err("Name cannot be reset to a default".to_string()),
                $( stringify!($b) => Ok(StoredComponent::$b(<$b_ty>::default())), )+
                $( stringify!($r) => Ok(StoredComponent::$r(<$r_ty>::default())), )+
                other => dynamic::default_dynamic_component(other),
            }
        }

        /// Resolve an addable/removable component reference by registry name.
        pub fn component_ref_by_name(name: &str) -> Option<ComponentRef> {
            match name {
                $( stringify!($r) => Some(ComponentRef::Typed(ComponentKind::$r)), )+
                other if dynamic::is_dynamic_component(other) => {
                    Some(ComponentRef::Dynamic(other.to_string()))
                }
                _ => None,
            }
        }

        /// Capture one present component by registry type name (builtin +
        /// removable; `Ok(None)` = the entity doesn't carry it). Unknown
        /// typed names fall through to the dynamic tier.
        pub fn capture_component_by_name(
            world: &World,
            entity: EntityId,
            name: &str,
        ) -> Result<Option<StoredComponent>, String> {
            match name {
                $( stringify!($b) => Ok(world
                    .get::<$b_ty>(entity)
                    .cloned()
                    .map(StoredComponent::$b)), )+
                $( stringify!($r) => Ok(world
                    .get::<$r_ty>(entity)
                    .cloned()
                    .map(StoredComponent::$r)), )+
                other => dynamic::capture_dynamic_by_name(world, entity, other),
            }
        }

        impl StoredComponent {
            /// This stored value as serde JSON — the read half of the
            /// paused-edit rebase, paired with [`stored_component_from_json`].
            /// `None` when the component fails to serialize.
            pub fn value(&self) -> Option<serde_json::Value> {
                match self {
                    // Hidden entries are internal bookkeeping, not editable
                    // values — nothing rebases them.
                    $( Self::$h(_) => None, )+
                    $( Self::$b(c) => crate::inspector::component_value(c).ok(), )+
                    $( Self::$r(c) => crate::inspector::component_value(c).ok(), )+
                    Self::Dynamic { value, .. } => Some(value.clone()),
                }
            }

            /// The registry type name of this stored value (`&str`, not
            /// `&'static str` — dynamic names are owned).
            pub fn type_name(&self) -> &str {
                match self {
                    $( Self::$h(_) => stringify!($h), )+
                    $( Self::$b(_) => stringify!($b), )+
                    $( Self::$r(_) => stringify!($r), )+
                    Self::Dynamic { name, .. } => name.as_str(),
                }
            }
        }

        /// Capture every present inspectable component (builtin + removable
        /// in registry order, then dynamic-tier components sorted by name)
        /// as `(type_name, serde value)` pairs, consumed by the command
        /// API's `describe` query. A component that fails to serialize contributes
        /// an error string so the result stays total. Hidden registry
        /// entries (GlobalTransform2D, BehaviorState) are internal and not
        /// emitted. `Name` IS a registry component (editable) and
        /// appears here; the `describe` query filters it out because the API
        /// surfaces the name as a top-level entity field instead.
        pub fn capture_all_values(
            world: &World,
            entity: EntityId,
        ) -> Vec<(std::borrow::Cow<'static, str>, serde_json::Value)> {
            use std::borrow::Cow;
            let mut values: Vec<(Cow<'static, str>, serde_json::Value)> = Vec::new();
            $( if let Some(c) = world.get::<$b_ty>(entity) {
                values.push((Cow::Borrowed(stringify!($b)), match crate::inspector::component_value(c) {
                    Ok(v) => v,
                    Err(e) => serde_json::Value::String(format!("!serialize error: {e}")),
                }));
            } )+
            $( if let Some(c) = world.get::<$r_ty>(entity) {
                values.push((Cow::Borrowed(stringify!($r)), match crate::inspector::component_value(c) {
                    Ok(v) => v,
                    Err(e) => serde_json::Value::String(format!("!serialize error: {e}")),
                }));
            } )+
            for name in dynamic::dynamic_components_on(world, entity) {
                if let Some(value) = dynamic::dynamic_value(world, entity, &name) {
                    values.push((Cow::Owned(name), value));
                }
            }
            values
        }
    };
}

editor_component_registry! {
    hidden: [
        GlobalTransform2D => GlobalTransform2D,
        BehaviorState     => BehaviorState,
        PrefabOrigin      => ecs::PrefabOrigin,
        WornSprite        => ecs::WornSprite,
        WornSprites       => ecs::WornSprites,
    ],
    builtin: [
        Name        => Name { edit edit_name },
        Transform2D => common::Transform2D { edit edit_transform2d },
    ],
    removable: [
        Camera          => common::Camera : Core { readonly },
        Sprite          => Sprite : Rendering { edit edit_sprite },
        SpriteTiling    => SpriteTiling : Rendering { edit edit_sprite_tiling },
        SpriteAnimation => SpriteAnimation : Rendering { edit edit_sprite_animation => SetSpriteAnimationCommand },
        ClipStateMachine => ClipStateMachine : Gameplay { readonly },
        Tilemap         => Tilemap : Rendering { readonly },
        GridBackdrop    => GridBackdrop : Rendering { edit edit_grid_backdrop },
        RigidBody       => RigidBody : Physics { edit edit_rigid_body },
        Collider        => Collider : Physics { edit edit_collider },
        Behavior        => Behavior : Gameplay { edit edit_behavior },
        Scripts         => ecs::script::Scripts : Gameplay { edit edit_scripts },
        EntityTag       => EntityTag : Gameplay { edit edit_entity_tag },
        UiLabel         => UiLabel : Ui { edit edit_ui_label },
        UiPanel         => UiPanel : Ui { edit edit_ui_panel },
        UiButton        => UiButton : Ui { edit edit_ui_button },
        SoundEmitter    => SoundEmitter : Audio { edit edit_sound_emitter },
    ],
}

pub mod dynamic;

pub use dynamic::available_dynamic_components;

/// Restore a set of stored components onto an entity.
pub fn restore_components(world: &mut World, entity: EntityId, components: &[StoredComponent]) {
    for component in components {
        component.apply_to(world, entity);
    }
}

/// Returns the component kinds that are NOT present on the entity
/// (the candidates for the add-component popup).
pub fn available_components(world: &World, entity: EntityId) -> Vec<ComponentKind> {
    ComponentKind::ALL
        .iter()
        .copied()
        .filter(|kind| !kind.is_present(world, entity))
        .collect()
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod dynamic_tests;

#[cfg(test)]
mod component_ops_tests;

#[cfg(test)]
mod component_ops_rebase_tests;
