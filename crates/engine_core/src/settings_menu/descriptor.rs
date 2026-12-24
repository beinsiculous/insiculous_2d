//! Declarative game-specific descriptor for the shared [`SettingsMenu`](super::SettingsMenu).
//!
//! Each game builds a [`SettingsDescriptor`] declaring how many local players
//! it supports, which [`GameAction`]s are rebindable (with localization keys
//! and English fallbacks), whether per-game audio/visual overrides are shown,
//! and any optional game-specific Gameplay rows.

use input::{is_reserved_action, GameAction, PlayerBindings, PlayerSource};

/// The four top-level tabs of the shared Settings Menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SettingsTab {
    #[default]
    Audio,
    Visual,
    Controls,
    Gameplay,
}

impl SettingsTab {
    /// All tabs in display order.
    pub const ALL: [Self; 4] = [Self::Audio, Self::Visual, Self::Controls, Self::Gameplay];

    /// Zero-based index in [`Self::ALL`].
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Audio => 0,
            Self::Visual => 1,
            Self::Controls => 2,
            Self::Gameplay => 3,
        }
    }

    /// Cycle tabs by `delta` (`-1` or `+1`) with wraparound.
    #[must_use]
    pub const fn step(self, delta: i8) -> Self {
        let len = Self::ALL.len() as isize;
        let next = (self.index() as isize + delta as isize).rem_euclid(len) as usize;
        Self::ALL[next]
    }

    /// Localization key for the tab title.
    #[must_use]
    pub const fn title_key(self) -> &'static str {
        match self {
            Self::Audio => "settings.tab.audio",
            Self::Visual => "settings.tab.visual",
            Self::Controls => "settings.tab.controls",
            Self::Gameplay => "settings.tab.gameplay",
        }
    }

    /// English fallback title for the tab.
    #[must_use]
    pub const fn title_default(self) -> &'static str {
        match self {
            Self::Audio => "Audio",
            Self::Visual => "Visual",
            Self::Controls => "Controls",
            Self::Gameplay => "Gameplay",
        }
    }
}

/// One rebindable action row shown in the Controls tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionLabel {
    pub action: GameAction,
    pub label_key: String,
    pub default_label: String,
    /// When `true` (default for movement actions), analog trigger axes take
    /// capture precedence over their synthesized digital trigger buttons.
    pub prefer_analog_triggers: bool,
}

impl ActionLabel {
    /// Create an action label with default analog-trigger preference (`true`
    /// for movement directions, `false` for discrete actions).
    #[must_use]
    pub fn new(
        action: GameAction,
        label_key: impl Into<String>,
        default_label: impl Into<String>,
    ) -> Self {
        let prefer_analog_triggers = matches!(
            action,
            GameAction::MoveLeft
                | GameAction::MoveRight
                | GameAction::MoveUp
                | GameAction::MoveDown
        );
        Self {
            action,
            label_key: label_key.into(),
            default_label: default_label.into(),
            prefer_analog_triggers,
        }
    }

    /// Override whether analog trigger axes are preferred during capture.
    #[must_use]
    pub fn with_prefer_analog_triggers(mut self, prefer: bool) -> Self {
        self.prefer_analog_triggers = prefer;
        self
    }
}

/// One selectable choice inside a [`CustomSettingKind::Cycle`] row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomSettingOption {
    pub value: String,
    pub label_key: String,
    pub default_label: String,
}

impl CustomSettingOption {
    #[must_use]
    pub fn new(
        value: impl Into<String>,
        label_key: impl Into<String>,
        default_label: impl Into<String>,
    ) -> Self {
        Self {
            value: value.into(),
            label_key: label_key.into(),
            default_label: default_label.into(),
        }
    }
}

/// Control shape for a game-specific custom Gameplay setting row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CustomSettingKind {
    Toggle {
        default: bool,
    },
    IntRange {
        min: i64,
        max: i64,
        step: i64,
        default: i64,
    },
    Cycle {
        options: Vec<CustomSettingOption>,
        default: String,
    },
}

/// One persisted per-game custom row shown in the Gameplay tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomSettingSpec {
    pub key: String,
    pub label_key: String,
    pub default_label: String,
    pub kind: CustomSettingKind,
}

impl CustomSettingSpec {
    #[must_use]
    pub fn toggle(
        key: impl Into<String>,
        label_key: impl Into<String>,
        default_label: impl Into<String>,
        default: bool,
    ) -> Self {
        Self {
            key: key.into(),
            label_key: label_key.into(),
            default_label: default_label.into(),
            kind: CustomSettingKind::Toggle { default },
        }
    }

    #[must_use]
    pub fn int_range(
        key: impl Into<String>,
        label_key: impl Into<String>,
        default_label: impl Into<String>,
        min: i64,
        max: i64,
        step: i64,
        default: i64,
    ) -> Self {
        let clamped_max = max.max(min);
        let safe_step = step.max(1);
        let clamped_default = default.clamp(min, clamped_max);
        Self {
            key: key.into(),
            label_key: label_key.into(),
            default_label: default_label.into(),
            kind: CustomSettingKind::IntRange {
                min,
                max: clamped_max,
                step: safe_step,
                default: clamped_default,
            },
        }
    }

    #[must_use]
    pub fn cycle(
        key: impl Into<String>,
        label_key: impl Into<String>,
        default_label: impl Into<String>,
        options: Vec<CustomSettingOption>,
        default: impl Into<String>,
    ) -> Self {
        Self {
            key: key.into(),
            label_key: label_key.into(),
            default_label: default_label.into(),
            kind: CustomSettingKind::Cycle {
                options,
                default: default.into(),
            },
        }
    }
}

/// A control the game reads directly, which no action may be bound to here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixedControl {
    pub source: PlayerSource,
    /// Localization key of what the control does.
    pub label_key: String,
    pub default_label: String,
}

/// Game-provided configuration describing what the shared Settings Menu shows.
#[derive(Debug, Clone)]
pub struct SettingsDescriptor {
    /// Number of local player slots editable in the Controls tab (`1..=4`).
    pub player_count: usize,
    /// Whether to show the "Use per-game A/V overrides" toggle when a game
    /// settings slot is configured.
    pub allow_game_overrides: bool,
    /// Rebindable actions shown in the Controls tab (in display order).
    pub actions: Vec<ActionLabel>,
    /// Optional game-specific persisted settings shown in the Gameplay tab.
    pub custom_settings: Vec<CustomSettingSpec>,
    /// Controls the game reads directly, refused as a binding in the Controls tab.
    pub fixed_controls: Vec<FixedControl>,
    /// What each player's controls reset to, when the game's defaults are not the engine's.
    pub default_bindings: Vec<PlayerBindings>,
}

impl Default for SettingsDescriptor {
    fn default() -> Self {
        Self::new()
    }
}

impl SettingsDescriptor {
    /// Start an empty descriptor (`player_count = 1`, `allow_game_overrides = true`).
    #[must_use]
    pub fn new() -> Self {
        Self {
            player_count: 1,
            allow_game_overrides: true,
            actions: Vec::new(),
            custom_settings: Vec::new(),
            fixed_controls: Vec::new(),
            default_bindings: Vec::new(),
        }
    }

    /// Set how many local players (`1..=4`) appear in the Controls player selector.
    #[must_use]
    pub fn with_player_count(mut self, count: usize) -> Self {
        self.player_count = count.clamp(1, 4);
        self
    }

    /// Enable or hide the per-game audio/visual overrides toggle.
    #[must_use]
    pub fn with_allow_game_overrides(mut self, allow: bool) -> Self {
        self.allow_game_overrides = allow;
        self
    }

    /// Append one rebindable action label (reserved `GameAction::Menu` is ignored).
    #[must_use]
    pub fn with_action(mut self, label: ActionLabel) -> Self {
        if !is_reserved_action(label.action)
            && !self.actions.iter().any(|existing| existing.action == label.action)
        {
            self.actions.push(label);
        }
        self
    }

    /// Append multiple rebindable action labels in order.
    #[must_use]
    pub fn with_actions(mut self, labels: impl IntoIterator<Item = ActionLabel>) -> Self {
        for label in labels {
            self = self.with_action(label);
        }
        self
    }

    /// Append one custom Gameplay setting row.
    #[must_use]
    pub fn with_custom_setting(mut self, spec: CustomSettingSpec) -> Self {
        self.custom_settings.push(spec);
        self
    }

    /// Name a control the game reads directly: binding an action to it is refused, and the
    /// refusal says what the control does.
    #[must_use]
    pub fn with_fixed_control(
        mut self,
        source: PlayerSource,
        label_key: impl Into<String>,
        default_label: impl Into<String>,
    ) -> Self {
        self.fixed_controls.push(FixedControl {
            source,
            label_key: label_key.into(),
            default_label: default_label.into(),
        });
        self
    }

    /// The game's own default controls, one for each player: both of the Controls tab's resets
    /// restore these instead of the engine's.
    #[must_use]
    pub fn with_default_bindings(mut self, defaults: Vec<PlayerBindings>) -> Self {
        self.default_bindings = defaults;
        self
    }

    /// Effective normalized local player count (`1..=4`).
    #[must_use]
    pub fn effective_player_count(&self) -> usize {
        self.player_count.clamp(1, 4)
    }

    /// Ordered, deduplicated list of non-reserved actions used as the pad-swap
    /// and player-reset validation policy.
    #[must_use]
    pub fn required_actions(&self) -> Vec<GameAction> {
        let mut actions = Vec::with_capacity(self.actions.len());
        for label in &self.actions {
            if !is_reserved_action(label.action) && !actions.contains(&label.action) {
                actions.push(label.action);
            }
        }
        actions
    }
}
