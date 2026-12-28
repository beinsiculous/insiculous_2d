//! Scene data structures for RON serialization
//!
//! This module defines the data structures used to serialize and deserialize
//! scene files in RON (Rusty Object Notation) format.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// `GridBackdrop` wire defaults, hoisted for file size.
mod grid_defaults;

/// The row-shaped wire types, hoisted for file size and re-exported below.
mod wire;

pub use wire::{ClipData, GridData};

/// `ecs::Behavior` IS the wire schema for behaviors: it carries the serde defaults
/// old scene files rely on. Adding a variant or field there changes scene files.
pub type BehaviorData = ecs::behavior::Behavior;
// ScriptRefData/ScriptValueData (+ their Scripts conversions) live in
// `script_data.rs`; re-exported so `scene_data::ScriptRefData`
// stays the canonical import path.
pub use crate::script_data::{ScriptRefData, ScriptValueData};
pub use crate::scene_override::OverrideData;

/// Editor-specific settings persisted with the scene
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct EditorSettings {
    /// Camera position when scene was last saved
    #[serde(default)]
    pub camera_position: (f32, f32),
    /// Camera zoom level when scene was last saved
    #[serde(default = "default_zoom")]
    pub camera_zoom: f32,
}

/// Root structure for a scene file
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SceneData {
    /// Scene name
    pub name: String,
    /// Physics settings for this scene
    #[serde(default)]
    pub physics: Option<PhysicsSettings>,
    /// Editor settings (camera position, zoom) - optional for backward compatibility
    #[serde(default)]
    pub editor: Option<EditorSettings>,
    /// Prefab definitions (reusable entity templates)
    #[serde(default, serialize_with = "sorted_by_name")]
    pub prefabs: HashMap<String, PrefabData>,
    /// Entity instances
    #[serde(default)]
    pub entities: Vec<EntityData>,
}

impl Default for SceneData {
    fn default() -> Self {
        Self {
            name: "Untitled".to_string(),
            physics: None,
            editor: None,
            prefabs: HashMap::new(),
            entities: Vec::new(),
        }
    }
}

/// Physics world settings
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhysicsSettings {
    /// Gravity vector (default: (0.0, -980.0) for platformer)
    #[serde(default = "default_gravity")]
    pub gravity: (f32, f32),
    /// Pixels per meter scale (default: 100.0)
    #[serde(default = "default_pixels_per_meter")]
    pub pixels_per_meter: f32,
    /// Physics timestep in seconds (default: 1/60)
    #[serde(default = "default_timestep")]
    pub timestep: f32,
}

fn default_gravity() -> (f32, f32) {
    (0.0, -980.0)
}

fn default_pixels_per_meter() -> f32 {
    100.0
}

fn default_timestep() -> f32 {
    1.0 / 60.0
}

impl Default for PhysicsSettings {
    fn default() -> Self {
        Self {
            gravity: default_gravity(),
            pixels_per_meter: default_pixels_per_meter(),
            timestep: default_timestep(),
        }
    }
}

/// The loaded scene's prefab table as a world resource, which a save writes back.
///
/// [`SceneLoader::instantiate`](crate::scene_loader::SceneLoader::instantiate) replaces it on
/// every load. Whoever moves a scene's entities into another world moves this with them.
#[derive(Debug, Clone, Default)]
pub struct ScenePrefabs(pub HashMap<String, PrefabData>);

/// A map iterates in a different order every run, and an unchanged scene must save the same bytes.
fn sorted_by_name<S: serde::Serializer>(
    prefabs: &HashMap<String, PrefabData>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.collect_map(prefabs.iter().collect::<std::collections::BTreeMap<_, _>>())
}

/// Prefab definition - a reusable entity template
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrefabData {
    /// Components that make up this prefab
    pub components: Vec<ComponentData>,
}

/// Entity instance in a scene
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EntityData {
    /// Optional name for this entity (for lookup)
    #[serde(default)]
    pub name: Option<String>,
    /// Optional prefab to instantiate
    #[serde(default)]
    pub prefab: Option<String>,
    /// Optional parent entity name (for hierarchy)
    ///
    /// The parent must be defined earlier in the entities list so it exists
    /// when this entity is created. Use the parent entity's `name` field.
    #[serde(default)]
    pub parent: Option<String>,
    /// Component overrides on top of the prefab. Each names only the fields
    /// it changes, and the rest stay the prefab's, an explicit default
    /// included; `Behavior` and `Scripts` replace whole. A named field the
    /// component lacks is a load error. An override of a component the
    /// prefab lacks, or on an entity with no prefab, is added whole. Two
    /// overrides of one type apply in order, each its own fields.
    #[serde(default)]
    pub overrides: Vec<OverrideData>,
    /// Inline components (if no prefab is used)
    #[serde(default)]
    pub components: Vec<ComponentData>,
    /// Child entities (alternative to using parent field - creates hierarchy inline)
    #[serde(default)]
    pub children: Vec<EntityData>,
}

/// Component data variants for serialization
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ComponentData {
    /// Transform component
    Transform2D {
        #[serde(default)]
        position: (f32, f32),
        #[serde(default)]
        rotation: f32,
        #[serde(default = "default_scale")]
        scale: (f32, f32),
    },
    /// Sprite component
    Sprite {
        /// Texture reference: "#white", "#solid:RRGGBB", or file path
        #[serde(default = "default_texture")]
        texture: String,
        #[serde(default)]
        offset: (f32, f32),
        #[serde(default)]
        rotation: f32,
        #[serde(default = "default_scale")]
        scale: (f32, f32),
        #[serde(default = "default_color")]
        color: (f32, f32, f32, f32),
        #[serde(default)]
        depth: f32,
        /// Emissive strength for bloom (0.0 = no glow)
        #[serde(default)]
        emissive: f32,
        /// Discard texture alpha below this setting before tint (0.0 = no cutoff).
        #[serde(default)]
        alpha_cutoff: f32,
        /// Texture sub-region (x, y, w, h) in normalized [0, 1] coordinates.
        /// Defaults to the full texture. For an Aseprite master, that value
        /// starts on the first cell. A selected animation clip supplies its
        /// own frame region once resolved.
        #[serde(default = "default_tex_region")]
        tex_region: (f32, f32, f32, f32),
        /// The first cell of a PNG sheet when the sprite was saved. While it equals `tex_region`
        /// the region is the sheet's default and follows a recut, so the sheet is asked again on
        /// load. Any other region is an authored crop.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        first_cell: Option<(f32, f32, f32, f32)>,
        /// Omitted means visible: a plain serde default would silently hide
        /// every sprite in scenes written before this field existed.
        #[serde(default = "default_true")]
        visible: bool,
    },
    /// Camera component
    Camera2D {
        #[serde(default)]
        position: (f32, f32),
        #[serde(default)]
        rotation: f32,
        #[serde(default = "default_zoom")]
        zoom: f32,
        #[serde(default = "default_viewport")]
        viewport_size: (f32, f32),
        #[serde(default)]
        is_main_camera: bool,
    },
    /// Named-clip sprite animation over a sheet.
    ///
    /// `sheet` names an Aseprite master or a PNG with a same-stem
    /// `.sheet.ron` sidecar. A usable sheet supplies the grid and clips.
    /// The inline values are a baked snapshot used when the source is unavailable.
    ///
    /// Playback position is deliberately not serialized: `current_frame` and
    /// `time_accumulator` are runtime state, and `autoplay` — the clip to
    /// start on load — is written for a playing animation. A master also
    /// retains an unavailable clip name so the binding can resolve later.
    SpriteAnimation {
        #[serde(default)]
        sheet: Option<String>,
        #[serde(default)]
        grid: GridData,
        #[serde(default)]
        clips: Vec<(String, ClipData)>,
        #[serde(default)]
        autoplay: Option<String>,
    },
    /// Rigid body component
    RigidBody {
        #[serde(default)]
        body_type: RigidBodyTypeData,
        #[serde(default)]
        velocity: (f32, f32),
        #[serde(default)]
        angular_velocity: f32,
        #[serde(default = "default_gravity_scale")]
        gravity_scale: f32,
        #[serde(default)]
        linear_damping: f32,
        #[serde(default)]
        angular_damping: f32,
        #[serde(default = "default_true")]
        can_rotate: bool,
        #[serde(default)]
        ccd_enabled: bool,
    },
    /// Collider component
    Collider {
        #[serde(default)]
        shape: ColliderShapeData,
        #[serde(default)]
        offset: (f32, f32),
        #[serde(default)]
        is_sensor: bool,
        #[serde(default = "default_friction")]
        friction: f32,
        #[serde(default)]
        restitution: f32,
    },
    /// Native-size repetition within the Sprite's current animation frame.
    SpriteTiling {
        #[serde(default = "default_sprite_tiling_source_size")]
        source_size: (f32, f32),
        /// Fixed source margins, ordered left, top, right, bottom.
        #[serde(default)]
        borders: (f32, f32, f32, f32),
    },

    /// Tilemap component - grid of tile indices drawn from a tileset
    Tilemap {
        /// Tileset texture reference: "#white", "#solid:RRGGBB", or file path
        #[serde(default = "default_texture")]
        tileset: String,
        #[serde(default)]
        width: u32,
        #[serde(default)]
        height: u32,
        #[serde(default = "default_tile_size")]
        tile_size: f32,
        /// Row-major tile values, 0 = empty
        #[serde(default)]
        tiles: Vec<u32>,
        /// Fraction of the tileset per tile, e.g. (0.25, 0.25) for 4x4
        #[serde(default = "default_scale")]
        tile_uv_size: (f32, f32),
        #[serde(default = "default_tilemap_depth")]
        depth: f32,
    },
    /// Spring-grid backdrop the engine simulates and draws beneath the
    /// game's lines. `GridBackdrop()` = the arcade playfield preset;
    /// the entity's `Transform2D.position` is the grid's center.
    GridBackdrop {
        #[serde(default)]
        topology: ecs::GridTopology,
        #[serde(default)]
        draw_order: ecs::GridDrawOrder,
        #[serde(default = "grid_defaults::default_grid_cols")]
        cols: u32,
        #[serde(default = "grid_defaults::default_grid_rows")]
        rows: u32,
        #[serde(default = "grid_defaults::default_grid_spacing")]
        spacing: f32,
        #[serde(default = "grid_defaults::default_grid_color")]
        color: (f32, f32, f32, f32),
        #[serde(default = "grid_defaults::default_grid_emissive")]
        emissive: f32,
        #[serde(default = "default_true")]
        visible: bool,
        #[serde(default = "grid_defaults::default_grid_stiffness")]
        stiffness: f32,
        #[serde(default = "grid_defaults::default_grid_damping")]
        damping: f32,
        #[serde(default = "grid_defaults::default_grid_rest_pull")]
        rest_pull: f32,
        #[serde(default = "grid_defaults::default_grid_rest_alpha_fraction")]
        rest_alpha_fraction: f32,
        #[serde(default = "grid_defaults::default_grid_activity_attack")]
        activity_attack: f32,
        #[serde(default = "grid_defaults::default_grid_activity_release")]
        activity_release: f32,
        #[serde(default = "grid_defaults::default_grid_activity_displacement_ref")]
        activity_displacement_ref: f32,
        #[serde(default = "grid_defaults::default_grid_activity_velocity_ref")]
        activity_velocity_ref: f32,
    },
    /// Named state machine over `SpriteAnimation` clips: each state names the
    /// clip it plays and what finishing that clip does. `initial` is the
    /// state the machine starts in — the table is the whole wire form, since
    /// playback position is runtime state that loading re-enters.
    ///
    /// The rows are [`ecs::ClipState`]s: the engine type is the wire form,
    /// the way `BehaviorData` is `ecs::Behavior`.
    ClipStateMachine {
        #[serde(default)]
        initial: String,
        #[serde(default)]
        states: Vec<(String, ecs::ClipState)>,
    },
    /// A sound named on the entity (`ecs::SoundEmitter`): a recorded file by path,
    /// relative to the asset base like a texture, or a song binding by name. Typed for the
    /// load-time checks — `spatial` or `looping` on a binding, a negative or non-finite
    /// `volume` — and resolved lazily the first time it plays: nothing at load touches
    /// audio.
    SoundEmitter {
        #[serde(default)]
        sound: ecs::SoundRef,
        #[serde(default = "default_volume")]
        volume: f32,
        #[serde(default)]
        play_on_spawn: bool,
        #[serde(default)]
        looping: bool,
        #[serde(default)]
        spatial: Option<ecs::Spatial>,
    },
    /// Screen-space text label (data-driven UI; `@key` text localizes)
    UiLabel {
        #[serde(default)]
        text: String,
        #[serde(default)]
        anchor: ecs::UiAnchor,
        #[serde(default)]
        offset: (f32, f32),
        #[serde(default = "default_ui_font_size")]
        font_size: f32,
        #[serde(default = "default_color")]
        color: (f32, f32, f32, f32),
        #[serde(default = "default_true")]
        visible: bool,
    },
    /// Screen-space colored panel (data-driven UI)
    UiPanel {
        #[serde(default)]
        anchor: ecs::UiAnchor,
        #[serde(default)]
        offset: (f32, f32),
        #[serde(default = "default_ui_panel_size")]
        size: (f32, f32),
        #[serde(default = "default_ui_panel_background")]
        background: (f32, f32, f32, f32),
        #[serde(default = "default_color")]
        border: (f32, f32, f32, f32),
        #[serde(default = "default_ui_border_width")]
        border_width: f32,
        #[serde(default = "default_true")]
        visible: bool,
    },
    /// Screen-space clickable button (data-driven UI; presses surface as
    /// `UiButtonPressed` events carrying `id`)
    UiButton {
        #[serde(default)]
        text: String,
        #[serde(default)]
        id: String,
        #[serde(default)]
        anchor: ecs::UiAnchor,
        #[serde(default)]
        offset: (f32, f32),
        #[serde(default = "default_ui_button_size")]
        size: (f32, f32),
        #[serde(default = "default_true")]
        visible: bool,
    },
    /// Behavior component - defines how an entity responds to input/events
    Behavior(BehaviorData),
    /// The scripting seam Stage 1: inert, editor-editable
    /// script bindings. Entity params persist by NAME (`ScriptValueData`).
    Scripts(Vec<ScriptRefData>),
    /// Tag component for entity identification (targeted by behaviors)
    EntityTag {
        #[serde(default = "default_player_tag")]
        tag: String,
    },
    /// Dynamic component: any type registered in the ecs `ComponentRegistry`
    /// that has no concrete variant above. This is how
    /// game-defined components reach scene files.
    ///
    /// Concrete variants remain reserved for types with load-time resolve
    /// logic (texture references, `.sheet.ron` sidecars, physics shape
    /// enums) — a pure serde path cannot express that resolution.
    ///
    /// Loading a `Dynamic` whose name is not registered is a HARD error —
    /// authored data is never silently dropped. The one exception is a name
    /// the engine has retired (`AudioSource`, `AudioListener`,
    /// `PlaySoundEffect`): the loader drops that entry with a warning naming
    /// the entity, and the scene loads. The payload is plain JSON
    /// (serde_json::Value round-trips through RON as a map; deliberately
    /// NOT `#[serde(flatten)]`, which is fragile through RON's enum
    /// representation).
    Dynamic {
        /// Component type name (must match registry)
        #[serde(rename = "type")]
        component_type: String,
        /// Component data as JSON
        data: serde_json::Value,
    },
}

fn default_sprite_tiling_source_size() -> (f32, f32) {
    ecs::SpriteTiling::default().source_size.into()
}

// Default value functions
fn default_scale() -> (f32, f32) {
    (1.0, 1.0)
}

fn default_texture() -> String {
    "#white".to_string()
}

fn default_color() -> (f32, f32, f32, f32) {
    (1.0, 1.0, 1.0, 1.0)
}

pub(crate) fn default_tex_region() -> (f32, f32, f32, f32) {
    (0.0, 0.0, 1.0, 1.0)
}

fn default_zoom() -> f32 {
    1.0
}

fn default_viewport() -> (f32, f32) {
    (800.0, 600.0)
}

fn default_ui_font_size() -> f32 {
    16.0
}

fn default_ui_panel_size() -> (f32, f32) {
    (200.0, 120.0)
}

fn default_ui_panel_background() -> (f32, f32, f32, f32) {
    (0.1, 0.1, 0.15, 0.85)
}

fn default_ui_border_width() -> f32 {
    1.0
}

fn default_ui_button_size() -> (f32, f32) {
    (120.0, 32.0)
}

fn default_tile_size() -> f32 {
    32.0
}

fn default_tilemap_depth() -> f32 {
    -1.0
}

fn default_volume() -> f32 {
    1.0
}

fn default_true() -> bool {
    true
}

fn default_gravity_scale() -> f32 {
    1.0
}

fn default_friction() -> f32 {
    0.5
}

fn default_player_tag() -> String {
    "player".to_string()
}

/// Rigid body type for serialization
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum RigidBodyTypeData {
    #[default]
    Dynamic,
    Static,
    Kinematic,
}

/// Collider shape for serialization
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ColliderShapeData {
    Box { half_extents: (f32, f32) },
    Circle { radius: f32 },
    CapsuleY { half_height: f32, radius: f32 },
    CapsuleX { half_height: f32, radius: f32 },
    /// A capsule between two cap centres, in the collider's own frame.
    Capsule { a: (f32, f32), b: (f32, f32), radius: f32 },
    /// Several shapes in the collider's own frame. Saved scenes may retain
    /// nesting; loading flattens it before validating the complete collider.
    Compound(Vec<ColliderShapeData>),
}

impl Default for ColliderShapeData {
    fn default() -> Self {
        Self::Box {
            half_extents: (16.0, 16.0),
        }
    }
}

/// Error type for scene loading
#[derive(Debug, thiserror::Error)]
pub enum SceneLoadError {
    #[error("Failed to read scene file: {0}")]
    IoError(#[from] std::io::Error),

    #[error("Failed to parse RON: {0}")]
    RonError(#[from] ron::error::SpannedError),

    #[error("Prefab not found: {0}")]
    PrefabNotFound(String),

    #[error("Invalid texture reference: {0}")]
    InvalidTextureRef(String),

    #[error("Failed to load texture: {0}")]
    TextureLoadError(String),

    #[error("Component error: {0}")]
    ComponentError(String),

    #[error("Collider compound shape has no parts: a compound needs at least one shape to collide with")]
    EmptyCompoundCollider,
}
