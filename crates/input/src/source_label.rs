//! Human-readable display labels for [`PlayerSource`] and per-action binding summaries.

use crate::gamepad::{AxisDirection, GamepadAxis, GamepadButton};
use crate::input_mapping::GameAction;
use crate::player::{InputSettings, PlayerId, PlayerSource};
use winit::event::MouseButton;
use winit::keyboard::KeyCode;

impl PlayerSource {
    /// Concise, human-readable label suitable for menus and control prompts.
    #[must_use]
    pub fn display_label(self) -> String {
        match self {
            PlayerSource::Keyboard(key) => keyboard_label(key),
            PlayerSource::Mouse(button) => mouse_label(button),
            PlayerSource::PadButton(button) => gamepad_button_label(button).to_string(),
            PlayerSource::PadAxis(axis, direction) => gamepad_axis_label(axis, direction).to_string(),
        }
    }
}

impl InputSettings {
    /// Concise summary of a player's bound sources for `action` (e.g. `"W / D-Up / L-Stick Up"`),
    /// or `"Unbound"` if the player or action has no bindings (including legacy analog fallbacks).
    #[must_use]
    pub fn action_summary(&self, player: PlayerId, action: GameAction) -> String {
        let Some(bindings) = self.player(player) else {
            return "Unbound".to_string();
        };
        let sources = bindings.bindings(action);
        let mut labels: Vec<String> = Vec::with_capacity(sources.len() + 1);
        for &source in sources {
            let label = source.display_label();
            if !labels.contains(&label) {
                labels.push(label);
            }
        }
        if bindings.has_legacy_axis(action) {
            if let Some(legacy_label) = legacy_axis_summary_label(action) {
                let text = legacy_label.to_string();
                if !labels.contains(&text) {
                    labels.push(text);
                }
            }
        }
        if labels.is_empty() {
            return "Unbound".to_string();
        }
        labels.join(" / ")
    }

    /// The one control an on-screen prompt names for `action`, in capitals (`"SPACE"`): the
    /// player's first keyboard key, or their first source of any kind when no key is bound.
    /// A prompt built from it stays true after a remap.
    #[must_use]
    pub fn prompt_label(&self, player: PlayerId, action: GameAction) -> String {
        let sources = self.player(player).map_or(&[][..], |bindings| bindings.bindings(action));
        sources
            .iter()
            .find(|source| matches!(source, PlayerSource::Keyboard(_)))
            .or_else(|| sources.first())
            .map_or_else(|| "UNBOUND".to_string(), |source| source.display_label().to_uppercase())
    }
}

impl InputSettings {
    /// [`Self::prompt_label`] for a line about the gamepad: the player's first pad control for
    /// `action`, or `"UNBOUND"`.
    #[must_use]
    pub fn pad_prompt_label(&self, player: PlayerId, action: GameAction) -> String {
        let sources = self.player(player).map_or(&[][..], |bindings| bindings.bindings(action));
        let on_pad = sources.iter().find(|source| source.is_pad_source());
        on_pad.map_or_else(|| "UNBOUND".to_string(), |source| source.display_label().to_uppercase())
    }
}

fn legacy_axis_summary_label(action: GameAction) -> Option<&'static str> {
    match action {
        GameAction::MoveLeft => Some("L-Stick Left (analog)"),
        GameAction::MoveRight => Some("L-Stick Right (analog)"),
        GameAction::MoveDown => Some("L-Stick Down (analog)"),
        GameAction::MoveUp => Some("L-Stick Up (analog)"),
        _ => None,
    }
}

fn keyboard_label(key: KeyCode) -> String {
    use KeyCode::*;
    let static_label = match key {
        Space => "Space",
        Enter => "Enter",
        NumpadEnter => "Num Enter",
        Escape => "Esc",
        Tab => "Tab",
        Backspace => "Backspace",
        Delete => "Del",
        Insert => "Ins",
        Home => "Home",
        End => "End",
        PageUp => "PgUp",
        PageDown => "PgDn",
        ShiftLeft => "LShift",
        ShiftRight => "RShift",
        ControlLeft => "LCtrl",
        ControlRight => "RCtrl",
        AltLeft => "LAlt",
        AltRight => "RAlt",
        SuperLeft => "LSuper",
        SuperRight => "RSuper",
        ArrowUp => "Up",
        ArrowDown => "Down",
        ArrowLeft => "Left",
        ArrowRight => "Right",
        Minus => "-",
        Equal => "=",
        BracketLeft => "[",
        BracketRight => "]",
        Backslash => "\\",
        Semicolon => ";",
        Quote => "'",
        Backquote => "`",
        Comma => ",",
        Period => ".",
        Slash => "/",
        NumpadAdd => "Num +",
        NumpadSubtract => "Num -",
        NumpadMultiply => "Num *",
        NumpadDivide => "Num /",
        NumpadDecimal => "Num .",
        _ => "",
    };
    if !static_label.is_empty() {
        return static_label.to_string();
    }
    let debug = format!("{key:?}");
    if let Some(letter) = debug.strip_prefix("Key") {
        return letter.to_string();
    }
    if let Some(digit) = debug.strip_prefix("Digit") {
        return digit.to_string();
    }
    if let Some(numpad_digit) = debug.strip_prefix("Numpad") {
        return format!("Num {numpad_digit}");
    }
    debug
}

fn mouse_label(button: MouseButton) -> String {
    match button {
        MouseButton::Left => "LMB".to_string(),
        MouseButton::Right => "RMB".to_string(),
        MouseButton::Middle => "MMB".to_string(),
        MouseButton::Back => "Mouse Back".to_string(),
        MouseButton::Forward => "Mouse Forward".to_string(),
        MouseButton::Other(index) => format!("Mouse {index}"),
    }
}

fn gamepad_button_label(button: GamepadButton) -> &'static str {
    match button {
        GamepadButton::A => "A",
        GamepadButton::B => "B",
        GamepadButton::X => "X",
        GamepadButton::Y => "Y",
        GamepadButton::LeftBumper => "LB",
        GamepadButton::RightBumper => "RB",
        GamepadButton::LeftTrigger => "LT",
        GamepadButton::RightTrigger => "RT",
        GamepadButton::LeftStick => "L3",
        GamepadButton::RightStick => "R3",
        GamepadButton::Start => "Start",
        GamepadButton::Select => "Select",
        GamepadButton::DPadUp => "D-Up",
        GamepadButton::DPadDown => "D-Down",
        GamepadButton::DPadLeft => "D-Left",
        GamepadButton::DPadRight => "D-Right",
    }
}

fn gamepad_axis_label(axis: GamepadAxis, direction: AxisDirection) -> &'static str {
    match (axis, direction) {
        (GamepadAxis::LeftStickX, AxisDirection::Positive) => "L-Stick Right",
        (GamepadAxis::LeftStickX, AxisDirection::Negative) => "L-Stick Left",
        (GamepadAxis::LeftStickY, AxisDirection::Positive) => "L-Stick Up",
        (GamepadAxis::LeftStickY, AxisDirection::Negative) => "L-Stick Down",
        (GamepadAxis::RightStickX, AxisDirection::Positive) => "R-Stick Right",
        (GamepadAxis::RightStickX, AxisDirection::Negative) => "R-Stick Left",
        (GamepadAxis::RightStickY, AxisDirection::Positive) => "R-Stick Up",
        (GamepadAxis::RightStickY, AxisDirection::Negative) => "R-Stick Down",
        (GamepadAxis::LeftTrigger, AxisDirection::Positive) => "LT",
        (GamepadAxis::LeftTrigger, AxisDirection::Negative) => "LT -",
        (GamepadAxis::RightTrigger, AxisDirection::Positive) => "RT",
        (GamepadAxis::RightTrigger, AxisDirection::Negative) => "RT -",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_labels_format_keyboard_mouse_and_gamepad_sources_cleanly() {
        assert_eq!(PlayerSource::Keyboard(KeyCode::KeyW).display_label(), "W");
        assert_eq!(PlayerSource::Keyboard(KeyCode::Digit5).display_label(), "5");
        assert_eq!(PlayerSource::Keyboard(KeyCode::ShiftLeft).display_label(), "LShift");
        assert_eq!(PlayerSource::Keyboard(KeyCode::ArrowUp).display_label(), "Up");
        assert_eq!(PlayerSource::Keyboard(KeyCode::Numpad3).display_label(), "Num 3");
        assert_eq!(PlayerSource::Mouse(MouseButton::Right).display_label(), "RMB");
        assert_eq!(PlayerSource::PadButton(GamepadButton::DPadLeft).display_label(), "D-Left");
        assert_eq!(
            PlayerSource::PadAxis(GamepadAxis::RightStickY, AxisDirection::Positive).display_label(),
            "R-Stick Up"
        );
        assert_eq!(
            PlayerSource::PadAxis(GamepadAxis::LeftTrigger, AxisDirection::Positive).display_label(),
            "LT"
        );
    }

    #[test]
    fn a_prompt_names_the_players_key_and_follows_a_remap() {
        let mut settings = InputSettings::default_two_player();
        assert_eq!(settings.prompt_label(PlayerId::P1, GameAction::Action1), "SPACE");
        assert_eq!(settings.prompt_label(PlayerId::P2, GameAction::MoveUp), "UP");

        settings
            .rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyI))
            .expect("a free key binds");
        assert_eq!(settings.prompt_label(PlayerId::P1, GameAction::Action1), "I");
        assert_eq!(settings.prompt_label(PlayerId(9), GameAction::Action1), "UNBOUND");
    }

    #[test]
    fn action_summary_joins_unique_labels_and_reports_unbound() {
        let settings = InputSettings::default_two_player();
        assert_eq!(
            settings.action_summary(PlayerId::P1, GameAction::MoveUp),
            "W / D-Up / L-Stick Up"
        );
        assert_eq!(settings.action_summary(PlayerId::P1, GameAction::Cancel), "Unbound");
        assert_eq!(settings.action_summary(PlayerId(9), GameAction::MoveUp), "Unbound");
    }
}
