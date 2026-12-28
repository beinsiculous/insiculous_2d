//! Prelude re-exporting the most commonly used engine_core types.

pub use crate::{
    // Simple game API (recommended)
    game::{Game, run_game, append_tiled_sprite},
    contexts::{GameContext, RenderContext, GlyphCacheKey},
    game_config::GameConfig,
    chaos_mode::ChaosMode,
    chaos_theme::ChaosTheme,
    achievements::{Achievement, AchievementManager, AchievementError},
    scores::{ScoreEntry, Scores, ScoresError, MAX_SCORES_PER_MODE},
    // Asset management
    assets::{AssetManager, AssetConfig, AssetError, ImageBackdrop},
    // Sprite sheets (`load_sprite_sheet` + the `.sheet.ron` schema)
    assets::sprite_sheet::SpriteSheet,
    // A game's measured contract with one sheet: scale and offset derived from the art
    assets::sheet_spec::SheetSpec,
    sheet_file::SheetFile,
    // Scene serialization
    scene_data::{SceneData, PhysicsSettings, PrefabData, EntityData, OverrideData, ComponentData, BehaviorData, SceneLoadError},
    scene_loader::{SceneLoader, SceneInstance},

    // Particle system (CPU pool; spawn bursts or attach a ParticleEmitter)
    particles::{Particle, ParticleConfig, ParticleEmitter, ParticleManager, ParticleSystem},
    // Spring-mass grid (Geometry-Wars style deforming background)
    grid::{
        default_playfield_grid, request_backdrop_reset, ripple, step_and_emit_grid, GridImpulse,
        GridMesh,
    },
    // Localization
    localization::{LocaleFile, Strings},
    // Data-driven UI elements
    ui_element_system::{UiButtonPressed, UiElementsHidden},
    // Shared arcade scaffolding
    menu_input::MenuInput,
    menu_panel::{MenuMouse, MenuPanel, MenuStyle},
    touch::{TouchControls, TouchLayout, TouchStyle, TouchView},
    title_art::{draw_title_art, title_layout, TitleArt, TitleLayout, TitleMenu},
    pause::{PauseAction, PauseMenu, PauseMenuLabels},
    settings_menu::{
        ActionLabel, CustomSettingKind, CustomSettingOption, CustomSettingSpec, FixedControl, SettingsDescriptor,
        SettingsLayout, SettingsMenu, SettingsMenuUpdate, SettingsTab,
    },
    user_settings::{
        CombinedSaveStatus, EffectiveSettings, GameSettingValue, GameSettingsOverride, LoadStatus,
        ScreenShakeLevel, SettingsManager, StudioSettings,
    },
    party_seats::{badge_size, draw_party_lobby, draw_seat_badge, watching_cues, window_above_party_lobby, PartyResult, PartySeats, SeatBadge, CLASSIC_SEATS, MAX_PARTY_SEATS, PARTY_SEAT_GRACE_SECONDS},
    players::{PlayerColor, SeatIdentities},
    room_cue::{emit_room_cue, RoomCue, RoomCueKind, ROOM_CUE_EVENT, ROOM_PROTOCOL_VERSION},
    spawn_helpers::spawn_background,
    RENDER_UNIT,
    // Debug-draw helpers (collider outlines, etc.)
    debug,
    init,
    scene::Scene,
    EngineError,
};

// Re-export common types (Color, Transform2D, Camera2D, Rect)
pub use common::{Color, Transform2D, Camera, Rect};
pub use common::{hash_f32, hash_u32, rgb};

// Re-export commonly used types from dependencies
pub use glam::{Vec2, Vec4};

// Re-export ECS types
pub use ecs::{EntityId, World};
// The script blackboard: a game reads what its scripts wrote without depending on `ecs`.
pub use ecs::{Blackboard, ScriptValue};
pub use ecs::sprite_components::{
    set_sprites_visible, AnimationClip, Name, SheetGrid, Sprite, SpriteAnimation,
};
pub use ecs::Tilemap;
pub use ecs::{SpriteTiling, WornSprite, WornSprites};
// Animation state as data and the scene-authored spring grid: a game declares both without
// depending on `ecs`, the way it does `Lifetime` and `SpriteAnimation`.
pub use ecs::clip_state_machine::{
    set_clip_state, ClipState, ClipStateMachine, ClipStateMachineSystem, OnFinished,
};
pub use ecs::grid_backdrop::{GridBackdrop, GridDrawOrder, GridTopology};
pub use ecs::hierarchy_system::{
    request_transform_hierarchy_reset, TransformHierarchyReset, TransformHierarchySystem,
};
pub use ecs::lifetime::{Lifetime, LifetimeSystem};
pub use ecs::WorldHierarchyExt;
pub use ecs::System;
pub use ecs::behavior::{Behavior, EntityTag};
pub use ecs::{StateMachine, EventBus, ResourceStorage};

// Re-export input types (KeyCode/MouseButton re-exported through input crate, not directly from winit)
pub use input::prelude::{
    remote_action_bit, AxisDirection, GameAction, GamepadAxis, GamepadButton, InputSettings, PressOwner,
    KeyCode, MouseButton, PlayerId, PlayerBindings, PlayerSource, RemotePlayerManager, RemotePlayerState,
    DEFAULT_REMOTE_INPUT_TIMEOUT_SECONDS, REMOTE_ACTION_1, REMOTE_ACTION_2, REMOTE_ACTION_3,
    REMOTE_ACTION_4, REMOTE_ACTION_AIM_HOLD, REMOTE_ACTION_CANCEL, REMOTE_ACTION_CUSTOM, REMOTE_ACTION_KNOWN_MASK, REMOTE_ACTION_MENU,
    REMOTE_ACTION_MOVE_DOWN, REMOTE_ACTION_MOVE_LEFT, REMOTE_ACTION_MOVE_RIGHT,
    REMOTE_ACTION_MOVE_UP, REMOTE_ACTION_SELECT, TouchEvent, TouchPhase,
};

// Re-export renderer types
pub use renderer::{TextureFilter, TextureHandle, TextureLoadConfig};
pub use renderer::line_pipeline::LineVertex;

// Re-export audio types
pub use audio::{
    AudioManager, Bus, SongReplacement, SoundHandle, SoundSettings, SourceId, Subdivision,
    SONG_SAMPLE_RATE,
};
pub use crate::sound_emitters::SoundEmitters;
pub use crate::sound_sources::SoundSources;
pub use crate::game_music::{BeatPulse, GameMusic};

// Re-export UI types (UIRect and UIColor are aliases to common types for backwards compatibility)
pub use ui::{FontHandle, ImageRotation, TextAlign, UIContext, Theme as UITheme, WidgetId};
pub use common::Rect as UIRect;
pub use common::Color as UIColor;

// Re-export physics types when the physics feature is enabled
#[cfg(feature = "physics")]
pub use physics::{
    Collider, ColliderShape, CollisionData, CollisionEvent, ContactPoint,
    PhysicsConfig, PhysicsSystem, RigidBody, RigidBodyType,
};

// Generic pickup/collectible tracking (built on physics collision events)
#[cfg(feature = "physics")]
pub use crate::pickups::{EffectTimer, Pickup, Pickups};

// Behavior system (requires physics)
#[cfg(feature = "physics")]
pub use crate::behavior_runner::{BehaviorRunner, EntityCollected};
