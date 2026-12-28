//! Core functionality for the insiculous_2d game engine.
//!
//! This crate provides the game loop, timing, and scene graph management.
//!
//! # Quick Start
//!
//! The easiest way to create a game is using the `Game` trait:
//!
//! ```no_run
//! use engine_core::prelude::*;
//!
//! struct MyGame;
//!
//! impl Game for MyGame {
//!     fn update(&mut self, _ctx: &mut GameContext) {
//!         // Game logic here
//!     }
//! }
//!
//! fn main() {
//!     run_game(MyGame, GameConfig::default()).unwrap();
//! }
//! ```

#[cfg(feature = "physics")]
pub mod behavior_runner;
#[cfg(feature = "physics")]
pub mod scripting;
#[cfg(target_arch = "wasm32")]
pub mod web;
#[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
mod bookmarks;
mod game;
#[cfg(not(target_arch = "wasm32"))]
pub mod native;
#[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
mod scene_edit;
#[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
pub use scene_edit::SceneEdit;
mod glyph_texture_cache;
mod scene;
pub mod lifecycle;
pub mod assets;
pub mod chaos_theme;
pub mod script_data;
pub mod scene_data;
pub mod component_registration;
pub mod scene_loader;
mod scene_loader_components;
mod scene_loader_merge;
mod scene_override;
mod scene_retired_components;
pub mod scene_serializer;
mod texture_ref;
pub mod sheet_file;
pub mod aseprite;
pub(crate) mod texture_filter_serde;
mod tilemap_render;
pub mod render_manager;
pub mod window_manager;
pub mod game_loop_manager;
pub mod game_config;
pub mod gamepad_backend;
pub mod input_settings_io;
pub mod user_settings;
pub mod room_cue;
pub mod party_seats;
pub mod save_store;
#[cfg(not(target_arch = "wasm32"))]
mod manifest_flag;
pub mod scores;
pub mod sound_emitters;
pub mod sound_sources;
pub mod game_music;
mod deferred_assets;
#[cfg(any(target_arch = "wasm32", test))]
mod fetch_retry;
mod startup_splash;
pub mod contexts;
pub mod ui_integration;
pub mod chaos_mode;
pub mod achievements;
pub mod localization;
pub mod ui_element_system;
pub mod menu_input;
pub mod menu_panel;
pub mod title_art;
pub mod touch;
pub mod pause;
pub mod players;
#[cfg(feature = "player-menu")]
pub mod players_menu;
pub mod settings_menu;
pub mod spawn_helpers;
#[cfg(feature = "physics")]
pub mod pickups;
pub mod particles;
pub mod grid;
pub mod debug;
#[cfg(any(test, feature = "test-support"))]
pub mod test_support;

pub mod prelude;

// Re-export the public API surface explicitly (no globs) so the crate's
// top-level names are visible at a glance.
#[cfg(feature = "physics")]
pub use behavior_runner::{BehaviorRunner, EntityCollected};
#[cfg(feature = "physics")]
pub use scripting::{
    check_source, parse_param_header, ParamSpec, RhaiBackend, RhaiCompiledScript,
    ScriptBehavior, ScriptCapsule, ScriptCommand, ScriptCommands, ScriptCommandsHandle,
    ScriptDescriptor, ScriptError, ScriptErrorKind, ScriptErrors, ScriptRegistry, ScriptRunner,
    ScriptView, SelfView, Target,
};
#[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
/// Editor status permitted in an explicit development snapshot.
pub struct EditorInspection {
    pub playing: bool,
    pub paused: bool,
    pub dirty: bool,
    pub selected: usize,
    pub primary: Option<ecs::EntityId>,
}

pub use game::{focused_control_to_json, run_game, sprite_draw_position, FocusedControlPayload, Game};
pub use scene::Scene;
pub use lifecycle::{Lifecycle, LifecycleManager, LifecycleState};
pub use assets::{
    sheet_spec::SheetSpec, sprite_sheet::SpriteSheet, AssetConfig, AssetError, AssetManager,
    ImageBackdrop,
};
pub use sheet_file::{sidecar_path_for, SheetFile, SHEET_FILE_VERSION};
pub use aseprite::{decode_aseprite, AsepriteError, AsepriteSheet};
pub use scene_data::{
    BehaviorData, ColliderShapeData, ComponentData, EditorSettings, EntityData, OverrideData,
    PhysicsSettings, PrefabData, RigidBodyTypeData, SceneData, SceneLoadError,
};
pub use chaos_theme::ChaosTheme;
pub use scene_loader::{SceneInstance, SceneLoader};
pub use texture_ref::{SheetData, TextureResolver};

/// The game's root directory for asset/save anchoring (exe dir when shipped
/// with an `assets/` folder beside it, the game crate's directory under
/// `cargo run`). Expands `CARGO_MANIFEST_DIR` at the CALL SITE, so it must
/// be a macro — a plain engine function would bake in the engine's own path.
#[macro_export]
macro_rules! game_root {
    () => {
        $crate::assets::game_root_from(env!("CARGO_MANIFEST_DIR"))
    };
}

/// The game's assets and saves directories ([`GamePlaces`](native::GamePlaces)) on a desktop
/// and an iPhone. A macro for the reason [`game_root!`] is one.
#[macro_export]
macro_rules! game_places {
    () => {
        $crate::native::GamePlaces::from_root($crate::game_root!())
    };
}
pub use scene_serializer::{save_scene_to_file, serialize_to_ron, world_to_scene_data};
pub use render_manager::{main_camera_pose, main_camera_position, RenderManager};
pub use window_manager::{WindowConfig, WindowManager};
pub use game_loop_manager::{GameLoopManager, MAX_DELTA_TIME};
pub use game_config::GameConfig;
pub use localization::{LocaleFile, Strings, FALLBACK_LOCALE};
pub use ui_element_system::{draw_ui_elements, UiButtonPressed, UiElementsHidden};
pub use menu_panel::{MenuMouse, MenuPanel, MenuStyle};
pub use touch::{TouchControls, TouchLayout, TouchView};
pub use title_art::{draw_title_art, title_layout, TitleArt, TitleLayout, TitleMenu};
pub use pause::{PauseAction, PauseMenu, PauseMenuLabels};
pub use settings_menu::{
    ActionLabel, CustomSettingKind, CustomSettingOption, CustomSettingSpec, FixedControl, SettingsDescriptor,
    SettingsLayout, SettingsMenu, SettingsMenuUpdate, SettingsTab,
};
pub use input_settings_io::{load_or_create as load_input_settings, save as save_input_settings, InputSettingsError};
pub use user_settings::{
    CombinedSaveStatus, EffectiveSettings, GameSettingValue, GameSettingsOverride, LoadStatus,
    ScreenShakeLevel, SettingsManager, StudioSettings,
};
pub use room_cue::{emit_room_cue, RoomCue, RoomCueKind, ROOM_CUE_EVENT, ROOM_PROTOCOL_VERSION};
pub use chaos_mode::ChaosMode;
pub use scores::{ScoreEntry, Scores, ScoresError, MAX_SCORES_PER_MODE};
pub use sound_emitters::{spatial_mix, SoundEmitters};
pub use sound_sources::SoundSources;
pub use achievements::{
    Achievement, AchievementError, AchievementManager, ToastStyle, DEFAULT_TOAST_DURATION,
};
pub use menu_input::MenuInput;
pub use spawn_helpers::spawn_background;

/// Pixels per world unit: the renderer draws a sprite at
/// `Transform2D.scale × RENDER_UNIT` pixels. Physics colliders are sized in
/// absolute pixels and IGNORE `Transform2D.scale`, so games size both from
/// the same pixel constants divided/multiplied by this.
pub const RENDER_UNIT: f32 = 80.0;

/// Initialize the engine core
pub fn init() -> Result<(), EngineError> {
    log::info!("Engine core initialized");
    Ok(())
}

/// Errors that can occur in the engine core
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("Failed to initialize engine: {0}")]
    InitializationError(String),

    #[error("Game loop error: {0}")]
    GameLoopError(String),
}
