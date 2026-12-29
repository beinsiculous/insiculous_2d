//! Playing on a touch screen: the controls a game declares, where they go, who holds
//! them, and what the game is told.
//!
//! A game declares its layout and the names of its buttons ([`TouchControls`], through
//! [`GameConfig::with_touch_controls`](crate::GameConfig::with_touch_controls)) and does
//! nothing else: the on-screen controls hold player one's actions, in the vocabulary of
//! the party room's phone controller, so [`InputSettings`](input::InputSettings) and
//! [`MenuInput`](crate::MenuInput) read them like any other device. The layout names are
//! the phone controller's too, in `insiculous_web/src/lib/party-room/controller-layouts.js`.
//!
//! - `presentation` — the design-size picture whole inside a larger surface;
//! - `placement` — where the picture and each control go, a pure function of the surface;
//! - `screen` — the fingers: which control each holds, and the one that is the pointer;
//! - `draw` — the controls on screen.

mod draw;
mod placement;
mod presentation;
mod screen;
mod stick;
mod swipe;

pub(crate) use placement::{SafeInsets, Surface};
pub(crate) use presentation::Presentation;
pub(crate) use screen::TouchScreen;

use input::GameAction;
use serde::{Deserialize, Serialize};

/// Whether a game's directional touch controls use D-pads, floating thumbsticks or cardinal swipes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TouchStyle {
    #[default]
    Dpads,
    Sticks,
    Swipes,
}

impl TouchStyle {
    fn for_layout(self, layout: TouchLayout) -> Self {
        match (self, layout) {
            (Self::Swipes, TouchLayout::DpadAction)
            | (Self::Sticks, TouchLayout::DpadAction | TouchLayout::MoveAimAction) => self,
            _ => Self::Dpads,
        }
    }

    /// Serialized settings value for this style.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Dpads => "dpads",
            Self::Sticks => "sticks",
            Self::Swipes => "swipes",
        }
    }

    /// Parse a saved settings value, falling back to `default` on unknown strings.
    #[must_use]
    pub fn from_setting(value: &str, default: Self) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "dpads" => Self::Dpads,
            "sticks" => Self::Sticks,
            "swipes" => Self::Swipes,
            _ => default,
        }
    }
}

/// Which controls a game shows, by the phone controller's layout names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TouchLayout {
    /// Four directions, one at a time.
    DpadAction,
    /// Left and right.
    HorizontalPaddle,
    /// Up and down.
    VerticalPaddle,
    /// Turn left and right.
    RotateThrustFire,
    /// Eight directions to move and eight to aim.
    MoveAimAction,
}

/// One named button beside the directions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TouchButton {
    pub action: GameAction,
    pub label: String,
}

/// The on-screen controls a game declares.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TouchControls {
    pub layout: TouchLayout,
    pub buttons: Vec<TouchButton>,
    #[serde(default)]
    pub style: TouchStyle,
    #[serde(default)]
    pub style_setting_key: Option<String>,
    #[serde(default)]
    pub aim_stick_engages_hold: bool,
}

impl TouchControls {
    pub fn new(layout: TouchLayout) -> Self {
        Self {
            layout,
            buttons: Vec::new(),
            style: TouchStyle::Dpads,
            style_setting_key: None,
            aim_stick_engages_hold: false,
        }
    }

    /// Add a button for `action`, shown as `label`. Buttons stack in the order added,
    /// the last nearest the thumb.
    pub fn with_button(mut self, action: GameAction, label: impl Into<String>) -> Self {
        self.buttons.push(TouchButton { action, label: label.into() });
        self
    }

    /// Choose the default visual/input style (`Dpads` or `Sticks`).
    pub fn with_style(mut self, style: TouchStyle) -> Self {
        self.style = style;
        self
    }

    /// Bind the active style to a custom game setting key read from `SettingsManager`.
    pub fn with_style_setting(mut self, key: impl Into<String>) -> Self {
        self.style_setting_key = Some(key.into());
        self
    }

    /// Latch `REMOTE_ACTION_AIM_HOLD` while the right aim stick is deflected past its dead zone,
    /// releasing when that finger lifts.
    pub fn with_aim_stick_hold(mut self, engages: bool) -> Self {
        self.aim_stick_engages_hold = engages;
        self
    }
}

/// What a game needs to know about the touch screen, as `ctx.touch`.
#[derive(Debug, Clone, Copy)]
pub struct TouchView<'a> {
    controls: Option<&'a TouchControls>,
    active_style: TouchStyle,
    menu_scale: f32,
    #[cfg(feature = "player-menu")]
    surface: Option<common::Rect>,
}

impl<'a> TouchView<'a> {
    pub(crate) fn new(
        controls: Option<&'a TouchControls>,
        active_style: TouchStyle,
        menu_scale: f32,
    ) -> Self {
        Self {
            controls,
            active_style,
            menu_scale,
            #[cfg(feature = "player-menu")]
            surface: None,
        }
    }

    /// The same view for a menu that may cover `surface`, given in design coordinates.
    #[cfg(feature = "player-menu")]
    pub(crate) fn over(self, surface: Option<common::Rect>) -> Self {
        Self { surface, ..self }
    }

    /// The whole surface in design coordinates, when the picture is placed inside it.
    #[cfg(feature = "player-menu")]
    pub(crate) fn surface(&self) -> Option<common::Rect> {
        self.surface
    }

    /// Whether the on-screen controls are up, so a prompt should name them and not keys.
    #[must_use]
    pub fn is_shown(&self) -> bool {
        self.controls.is_some()
    }

    /// The active touch control style when controls are shown.
    #[must_use]
    pub fn style(&self) -> Option<TouchStyle> {
        self.controls.map(|_| self.active_style)
    }

    /// How much larger than drawn a menu must be to be read and tapped here: `1.0` unless
    /// the picture is shown smaller than it was designed.
    #[must_use]
    pub fn menu_scale(&self) -> f32 {
        self.menu_scale
    }

    /// Font size in design units that stays at least `min_css_points` CSS points tall
    /// when the picture is shown smaller than designed, and stays `base` otherwise.
    #[must_use]
    pub fn hud_font_size(&self, base: f32, min_css_points: f32) -> f32 {
        if self.menu_scale > 1.0 {
            base.max((min_css_points * self.menu_scale).ceil())
        } else {
            base
        }
    }

    /// The name on the on-screen button for `action`, when the controls are up and have one.
    #[must_use]
    pub fn label(&self, action: GameAction) -> Option<&'a str> {
        let button = self.controls?.buttons.iter().find(|button| button.action == action)?;
        Some(&button.label)
    }

    /// `on_touch` while the on-screen controls are up, `otherwise` when they are not.
    #[must_use]
    pub fn wording<'t>(&self, otherwise: &'t str, on_touch: &'t str) -> &'t str {
        if self.is_shown() { on_touch } else { otherwise }
    }
}

#[cfg(test)]
mod tests;
