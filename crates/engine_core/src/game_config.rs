//! Game configuration structures and builders.
//!
//! This module provides configuration for game window and engine settings.

use renderer::TextureFilter;
use input::PlayerBindings;
use serde::{Deserialize, Serialize};

use crate::chaos_mode::ChaosMode;

fn default_vsync() -> bool {
    true
}

fn default_true() -> bool {
    true
}

fn default_locale() -> String {
    "en".to_string()
}

fn default_locales_dir() -> String {
    "locales".to_string()
}

/// The directory assets are read from when a config names none.
pub const DEFAULT_ASSET_BASE: &str = "assets";

fn default_pixel_snap() -> bool {
    false
}

/// Configuration for the game window and engine.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameConfig {
    /// Window title
    pub title: String,
    /// Window width in pixels
    pub width: u32,
    /// Window height in pixels
    pub height: u32,
    /// Optional minimum inner size `(width, height)` for native desktop windows
    /// (default `None`). Opt-in for fixed-playfield games so resizing cannot
    /// crop paddles or board edges; clamped to the monitor on smaller displays
    /// and ignored on the web and in the editor.
    #[serde(default)]
    pub min_size: Option<(u32, u32)>,
    /// Target frames per second (0 = unlimited)
    pub target_fps: u32,
    /// Background clear color (RGBA)
    pub clear_color: [f32; 4],
    /// Whether the window is resizable
    pub resizable: bool,
    /// Present frames with vsync. `true` (default) never tears and caps at
    /// the display refresh rate; `false` requests the lowest-latency present
    /// mode the platform offers.
    #[serde(default = "default_vsync")]
    pub vsync: bool,
    /// Project-wide gameplay intensity theme. Each game decides what a given
    /// variant means; the engine just carries the selection.
    #[serde(default)]
    pub chaos_mode: ChaosMode,
    /// Optional path to persist achievement unlock state (JSON). When set, the
    /// engine creates the `AchievementManager` with this save path so unlocks
    /// survive restarts. When `None`, achievements are in-memory only.
    #[serde(default)]
    pub achievement_save_path: Option<String>,
    /// Optional path to persist high scores (JSON). When set, the engine
    /// creates [`crate::scores::Scores`] with this save path so top scores
    /// survive restarts. When `None`, scores are in-memory only.
    #[serde(default)]
    pub score_save_path: Option<String>,
    /// Base directory for asset loading. Relative asset paths passed to
    /// `GameContext::assets` are resolved against this. When `None`, the
    /// default is `assets` relative to the current working directory.
    #[serde(default)]
    pub asset_base_path: Option<String>,
    /// Optional path to persist player input bindings (JSON). When set, the
    /// engine loads bindings from this file at startup (writing the defaults
    /// if it doesn't exist — the file is hand-editable) and saves on exit.
    /// When `None`, the default two-player bindings are used in memory only.
    #[serde(default)]
    pub input_settings_path: Option<String>,
    /// Optional path (natively) or `localStorage` key (wasm) for studio-wide
    /// audio, visual, window, and locale preferences. Defaults to `None` so
    /// tests, examples, manifest exports, and editor sessions stay in memory.
    #[serde(default)]
    pub studio_settings_path: Option<String>,
    /// Optional path (natively) or `localStorage` key (wasm) for per-game
    /// sparse A/V overrides and custom gameplay preferences. Defaults to `None`.
    #[serde(default)]
    pub game_settings_path: Option<String>,
    /// Whether native window settings (Fullscreen, VSync) may be shown and
    /// applied at runtime. Defaults to `true`; cleared by the editor host so
    /// an inner game cannot fullscreen or reconfigure the editor window.
    #[serde(default = "default_true")]
    pub allow_window_settings: bool,
    /// Whether bloom post-processing may be enabled via user settings.
    #[serde(default = "default_true")]
    pub allow_bloom: bool,
    /// Where a renamed game saved its achievements before the rename. Read at
    /// startup and unioned into `achievement_save_path`'s document so players
    /// keep their unlocks; never written. Only consulted beside a save path.
    #[serde(default)]
    pub former_achievement_save_path: Option<String>,
    /// Where a renamed game saved its high scores before the rename. Read at
    /// startup and merged into `score_save_path`'s lists; never written.
    #[serde(default)]
    pub former_score_save_path: Option<String>,
    /// Where a renamed game saved its input bindings before the rename. Read
    /// only when `input_settings_path` holds nothing yet, and then copied
    /// there; never written.
    #[serde(default)]
    pub former_input_settings_path: Option<String>,
    /// Each player's controls where no saved ones can be read, for a game whose defaults are not
    /// the engine's. Code only, like the controls themselves.
    #[serde(skip)]
    pub default_bindings: Vec<PlayerBindings>,
    /// Starting locale id (default `"en"`). Lookup falls back to `"en"`,
    /// then to the key itself, so an unknown id is harmless.
    #[serde(default = "default_locale")]
    pub locale: String,
    /// Directory containing `*.ron` locale files, relative to the asset
    /// base path (default `"locales"` → `assets/locales/`).
    #[serde(default = "default_locales_dir")]
    pub locales_dir: String,
    /// Default sampling filter for textures loaded through
    /// `GameContext::assets` (default [`TextureFilter::Linear`]). Pixel-art
    /// projects set [`TextureFilter::Nearest`] so texel edges stay hard.
    #[serde(default, with = "crate::texture_filter_serde")]
    pub texture_filter: TextureFilter,
    /// Move every game sprite's origin onto a whole device pixel after the
    /// camera transform (default `false`). Snapping is what keeps pixel art
    /// crisp at an integer world→device factor; at a fractional one it would
    /// seam a tilemap, so there it is a no-op and origins stay as authored.
    /// The 1× re-skins turn it on.
    #[serde(default = "default_pixel_snap")]
    pub pixel_snap: bool,
    /// On the web, whether the drawn surface follows the canvas's shown CSS
    /// box (default `false`). A game keeps the surface at the configured
    /// size and the page scales the canvas, because a fixed 800×600 world
    /// shown through the 324×243 surface a phone's box gives is a centre
    /// crop with both paddles outside it; the editor turns this on, since
    /// its panels lay out in the box and a scaled panel is unreadable.
    /// Either way the pointer, which the browser reports in the box's
    /// pixels, reaches the game in the surface's.
    #[serde(default)]
    pub surface_follows_web_box: bool,
    /// The cards shown before the game starts, in order — asset paths resolved
    /// against the asset base like any texture (default: none). While one shows
    /// the game is neither initialized, updated nor drawn; a key, mouse button or
    /// pad button skips to the next once the card has faded in. The engine
    /// carries no cards of its own: a game supplies them.
    #[serde(default)]
    pub startup_splashes: Vec<String>,
    /// A PNG for the native window's icon, resolved against the asset base
    /// (default: none). The web has the page's favicon instead, and macOS and
    /// Wayland ignore a window icon.
    #[serde(default)]
    pub window_icon: Option<String>,
    /// The on-screen controls a touch screen shows (default: none, and touches are
    /// ignored).
    #[serde(default)]
    pub touch_controls: Option<crate::touch::TouchControls>,
}

impl Default for GameConfig {
    fn default() -> Self {
        Self {
            title: "Insiculous 2D Game".to_string(),
            width: 800,
            height: 600,
            min_size: None,
            target_fps: 60,
            clear_color: [0.1, 0.1, 0.15, 1.0],
            resizable: true,
            vsync: true,
            chaos_mode: ChaosMode::Normal,
            achievement_save_path: None,
            score_save_path: None,
            asset_base_path: None,
            input_settings_path: None,
            studio_settings_path: None,
            game_settings_path: None,
            allow_window_settings: true,
            allow_bloom: true,
            former_achievement_save_path: None,
            former_score_save_path: None,
            former_input_settings_path: None,
            default_bindings: Vec::new(),
            locale: default_locale(),
            locales_dir: default_locales_dir(),
            texture_filter: TextureFilter::Linear,
            pixel_snap: false,
            surface_follows_web_box: false,
            startup_splashes: Vec::new(),
            window_icon: None,
            touch_controls: None,
        }
    }
}

impl GameConfig {
    /// Create a new game configuration with the given title
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            ..Default::default()
        }
    }

    /// Set the window size
    pub fn with_size(mut self, width: u32, height: u32) -> Self {
        self.width = width;
        self.height = height;
        self
    }

    /// Set a minimum inner size for native desktop windows (see `min_size`).
    pub fn with_min_size(mut self, width: u32, height: u32) -> Self {
        self.min_size = Some((width, height));
        self
    }

    /// Prevent a native desktop window from shrinking below the configured
    /// playfield size (`width`, `height`), clamping to the display when smaller.
    pub fn with_min_playfield_size(mut self) -> Self {
        self.min_size = Some((self.width, self.height));
        self
    }

    /// Set the clear color
    pub fn with_clear_color(mut self, r: f32, g: f32, b: f32, a: f32) -> Self {
        self.clear_color = [r, g, b, a];
        self
    }

    /// Set target FPS
    pub fn with_fps(mut self, fps: u32) -> Self {
        self.target_fps = fps;
        self
    }

    /// Enable or disable vsync (enabled by default)
    pub fn with_vsync(mut self, vsync: bool) -> Self {
        self.vsync = vsync;
        self
    }

    /// Set the starting chaos mode. Games that let the player pick at runtime
    /// typically leave this at the default and mutate their own field.
    pub fn with_chaos_mode(mut self, mode: ChaosMode) -> Self {
        self.chaos_mode = mode;
        self
    }

    /// Persist achievement unlocks to this JSON path so they survive restarts.
    /// Parent directories are created on first save.
    pub fn with_achievement_save_path(mut self, path: impl Into<String>) -> Self {
        self.achievement_save_path = Some(path.into());
        self
    }

    /// Persist high scores to this JSON path so they survive restarts.
    /// Parent directories are created on first save.
    pub fn with_score_save_path(mut self, path: impl Into<String>) -> Self {
        self.score_save_path = Some(path.into());
        self
    }

    /// Resolve relative asset paths against this directory instead of
    /// `assets/` under the current working directory. Use an absolute path
    /// so the game runs correctly regardless of where it's launched from.
    pub fn with_asset_base_path(mut self, path: impl Into<String>) -> Self {
        self.asset_base_path = Some(path.into());
        self
    }

    /// Persist player input bindings to this JSON path (loaded at startup,
    /// defaults written if missing, saved on exit). Parent directories are
    /// created on first save.
    pub fn with_input_settings_path(mut self, path: impl Into<String>) -> Self {
        self.input_settings_path = Some(path.into());
        self
    }

    /// Persist studio-wide audio/visual preferences to an explicit path (native)
    /// or `localStorage` key (wasm).
    pub fn with_studio_settings_path(mut self, path: impl Into<String>) -> Self {
        self.studio_settings_path = Some(path.into());
        self
    }

    /// Persist studio-wide audio/visual preferences to the standard OS config
    /// directory natively and `"beinsiculous.games.settings"` on `wasm32`.
    pub fn with_default_studio_settings(mut self) -> Self {
        self.studio_settings_path = Some(crate::user_settings::io::default_studio_settings_path());
        self
    }

    /// Persist per-game sparse overrides and custom gameplay preferences to an
    /// explicit path (native) or `localStorage` key (wasm).
    pub fn with_game_settings_path(mut self, path: impl Into<String>) -> Self {
        self.game_settings_path = Some(path.into());
        self
    }

    /// Persist per-game sparse overrides and custom gameplay preferences using
    /// the canonical site slug (`docs/WEB_SAVES.md`): OS config dir natively,
    /// `"beinsiculous.games.<site_slug>.settings"` on `wasm32`.
    pub fn with_default_game_settings(mut self, site_slug: &str) -> Self {
        self.game_settings_path = Some(crate::user_settings::io::default_game_settings_path(site_slug));
        self
    }

    /// Permit or hide native window/surface settings (`Fullscreen`, `VSync`).
    pub fn with_allow_window_settings(mut self, allow: bool) -> Self {
        self.allow_window_settings = allow;
        self
    }

    /// Permit or disable bloom tuning via user settings.
    pub fn with_allow_bloom(mut self, allow: bool) -> Self {
        self.allow_bloom = allow;
        self
    }

    /// Also load the achievements a renamed game saved at `path` before the
    /// rename, unioned with the current ones; the old location is never written.
    pub fn with_former_achievement_save_path(mut self, path: impl Into<String>) -> Self {
        self.former_achievement_save_path = Some(path.into());
        self
    }

    /// Also load the high scores a renamed game saved at `path` before the
    /// rename, merged with the current ones; the old location is never written.
    pub fn with_former_score_save_path(mut self, path: impl Into<String>) -> Self {
        self.former_score_save_path = Some(path.into());
        self
    }

    /// Take the input bindings a renamed game saved at `path` before the
    /// rename when the current location holds none yet; the old location is
    /// never written.
    pub fn with_former_input_settings_path(mut self, path: impl Into<String>) -> Self {
        self.former_input_settings_path = Some(path.into());
        self
    }

    /// Boot with a game's own default controls, one entry for each player, where no saved ones
    /// can be read. Starting there rather than editing them in afterwards keeps them from
    /// counting as the player's edits when an unreadable save comes back.
    pub fn with_default_bindings(mut self, defaults: Vec<PlayerBindings>) -> Self {
        self.default_bindings = defaults;
        self
    }

    /// Set the starting locale id (default `"en"`).
    pub fn with_locale(mut self, locale: impl Into<String>) -> Self {
        self.locale = locale.into();
        self
    }

    /// Set the locales directory, relative to the asset base path
    /// (default `"locales"`).
    pub fn with_locales_dir(mut self, dir: impl Into<String>) -> Self {
        self.locales_dir = dir.into();
        self
    }

    /// Sample textures loaded through the asset manager with this filter
    /// (default [`TextureFilter::Linear`]). Pixel-art games want
    /// [`TextureFilter::Nearest`].
    ///
    /// Applies to `AssetManager::load_texture` and
    /// `load_texture_from_bytes`. Solid-color, checkerboard and glyph
    /// textures stay Linear regardless; `create_texture_from_rgba` stays
    /// Nearest regardless.
    pub fn with_texture_filter(mut self, filter: TextureFilter) -> Self {
        self.texture_filter = filter;
        self
    }

    /// Snap every game sprite's origin to a whole device pixel after the
    /// camera transform (off by default). It snaps only while the
    /// world→device factor is whole — at a non-integer factor snapping two
    /// neighbours would open a seam between tiles, so there it does
    /// nothing — which makes it safe on for a game the editor zooms.
    pub fn with_pixel_snap(mut self, pixel_snap: bool) -> Self {
        self.pixel_snap = pixel_snap;
        self
    }

    /// Let the web surface follow the canvas's shown box instead of keeping
    /// the configured size (off by default; see the field).
    pub fn with_surface_follows_web_box(mut self, follows: bool) -> Self {
        self.surface_follows_web_box = follows;
        self
    }

    /// Show these cards, in order, before the game starts (see the field).
    pub fn with_startup_splashes<I, S>(mut self, paths: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.startup_splashes = paths.into_iter().map(Into::into).collect();
        self
    }

    /// Give the native window this PNG as its icon (see the field).
    pub fn with_window_icon(mut self, path: impl Into<String>) -> Self {
        self.window_icon = Some(path.into());
        self
    }

    /// Declare the controls a touch screen shows (see `touch_controls`). They hold player
    /// one's actions; the engine places them clear of the picture.
    pub fn with_touch_controls(mut self, controls: crate::touch::TouchControls) -> Self {
        self.touch_controls = Some(controls);
        self
    }

    /// The directory assets are read from: the configured base, or
    /// [`DEFAULT_ASSET_BASE`].
    pub fn asset_base(&self) -> &str {
        self.asset_base_path.as_deref().unwrap_or(DEFAULT_ASSET_BASE)
    }

    /// Where a relative asset path is read from: joined to the asset base, as
    /// `AssetManager` joins it. An absolute path is returned as it is.
    pub fn resolve_asset_path(&self, path: &str) -> std::path::PathBuf {
        let path = std::path::Path::new(path);
        if path.is_relative() {
            std::path::Path::new(self.asset_base()).join(path)
        } else {
            path.to_path_buf()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_game_config_locale_serde_defaults() {
        // A config JSON from before localization must still deserialize.
        let legacy = r#"{
            "title": "Old",
            "width": 800,
            "height": 600,
            "target_fps": 60,
            "clear_color": [0.0, 0.0, 0.0, 1.0],
            "resizable": true
        }"#;
        let config: GameConfig = serde_json::from_str(legacy).expect("legacy config parses");
        assert_eq!(config.locale, "en");
        assert_eq!(config.locales_dir, "locales");
        // Same for a config written before the texture-filter knob existed.
        assert_eq!(config.texture_filter, TextureFilter::Linear);
        // And before the score-save knob existed.
        assert_eq!(config.score_save_path, None);
        // And before the web surface could follow the canvas box: a game's
        // surface keeps its configured size.
        assert!(!config.surface_follows_web_box);
        // And before startup cards and window icons: none of either.
        assert!(config.startup_splashes.is_empty());
        assert_eq!(config.window_icon, None);
        // And before a renamed game could name its former save locations.
        assert_eq!(config.former_achievement_save_path, None);
        assert_eq!(config.former_score_save_path, None);
        assert_eq!(config.former_input_settings_path, None);
    }

    #[test]
    fn test_texture_filter_wire_format_is_stable() {
        let config = GameConfig::new("Test").with_texture_filter(TextureFilter::Nearest);

        let json = serde_json::to_string(&config).expect("config serializes");

        // Written as the variant name ...
        assert!(json.contains(r#""texture_filter":"Nearest""#), "got {json}");
        // ... read back unchanged ...
        let restored: GameConfig = serde_json::from_str(&json).expect("config parses");
        assert_eq!(restored.texture_filter, TextureFilter::Nearest);
        // ... a hand-edited lowercase alias is accepted ...
        let lowered = json.replace(r#""texture_filter":"Nearest""#, r#""texture_filter":"nearest""#);
        let restored: GameConfig = serde_json::from_str(&lowered).expect("lowercase alias parses");
        assert_eq!(restored.texture_filter, TextureFilter::Nearest);
        // ... and a typo fails loudly rather than coercing to Linear.
        let typo = json.replace(r#""texture_filter":"Nearest""#, r#""texture_filter":"Nearset""#);
        assert!(serde_json::from_str::<GameConfig>(&typo).is_err());
    }
}
