//! Public types, reserved-control predicates, and default player templates for rebinding.

use winit::keyboard::KeyCode;

use crate::gamepad::{AxisDirection, GamepadAxis, GamepadButton};
use crate::input_mapping::GameAction;
use crate::pad_layout::STANDARD_PAD_LAYOUT;
use crate::player::{PlayerBindings, PlayerId, PlayerSource, SlotDefaults};

/// Broad binding slot class used when replacing an action's existing binding
/// and checking whether stealing a source would strand another action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SourceClass {
    Keyboard,
    Mouse,
    PadButton,
    PadAxis,
}

/// Canonical physical control identity so digital and analog views of the same
/// physical trigger cannot be bound to two conflicting actions on one pad.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PhysicalControl {
    LeftTrigger,
    RightTrigger,
    Source(PlayerSource),
}

impl PlayerSource {
    /// The binding class (`Keyboard`, `Mouse`, `PadButton`, `PadAxis`) of this source.
    #[must_use]
    pub fn source_class(self) -> SourceClass {
        match self {
            PlayerSource::Keyboard(_) => SourceClass::Keyboard,
            PlayerSource::Mouse(_) => SourceClass::Mouse,
            PlayerSource::PadButton(_) => SourceClass::PadButton,
            PlayerSource::PadAxis(_, _) => SourceClass::PadAxis,
        }
    }

    /// Physical control identity aliasing `PadButton(Left/RightTrigger)` with
    /// `PadAxis(Left/RightTrigger, Positive)`.
    #[must_use]
    pub fn physical_control(self) -> PhysicalControl {
        match self {
            PlayerSource::PadButton(GamepadButton::LeftTrigger)
            | PlayerSource::PadAxis(GamepadAxis::LeftTrigger, AxisDirection::Positive) => {
                PhysicalControl::LeftTrigger
            }
            PlayerSource::PadButton(GamepadButton::RightTrigger)
            | PlayerSource::PadAxis(GamepadAxis::RightTrigger, AxisDirection::Positive) => {
                PhysicalControl::RightTrigger
            }
            other => PhysicalControl::Source(other),
        }
    }

    /// Whether this source belongs to a player's assigned gamepad.
    #[must_use]
    pub fn is_pad_source(self) -> bool {
        matches!(self, PlayerSource::PadButton(_) | PlayerSource::PadAxis(_, _))
    }
}

/// Whether `source` is a system-reserved Pause/Cancel input (`Escape` or `Start`).
#[must_use]
pub fn is_reserved_source(source: PlayerSource) -> bool {
    matches!(
        source,
        PlayerSource::Keyboard(KeyCode::Escape) | PlayerSource::PadButton(GamepadButton::Start)
    )
}

/// Whether `action` is non-rebindable (`GameAction::Menu` stays on `Escape / Start`).
#[must_use]
pub fn is_reserved_action(action: GameAction) -> bool {
    action == GameAction::Menu
}

/// Rejection reason from a transactional rebind attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RebindError {
    /// Target or conflicting action is reserved (`GameAction::Menu`).
    ReservedAction,
    /// New source (or swap destination) is a reserved key (`Escape` / `Start`).
    ReservedSource,
    /// Target player slot does not exist.
    UnknownPlayer,
    /// Stealing the source would leave `(player, action)` with zero bindings of that class.
    WouldStrand { player: PlayerId, action: GameAction },
}

/// Result of a committed rebind (plus any swapped action or swapped gamepad owner).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RebindOutcome {
    pub swapped_with: Option<(PlayerId, GameAction)>,
    pub pad_swapped_with: Option<PlayerId>,
}

/// Result of a committed single-player reset to defaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ResetOutcome {
    pub pad_swapped_with: Option<PlayerId>,
}

/// Rejection reason when resetting one player to defaults would strand another player's action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResetConflict {
    pub blocked_by: PlayerId,
    pub action: GameAction,
}

/// Build the canonical default bindings template for player slot `slot_index`
/// (`0` = P1 WASD + mouse + pad 0, `1` = P2 Arrows + pad 1, `2+` = standard pad layout).
#[must_use]
pub fn default_player_template(slot_index: usize) -> PlayerBindings {
    use winit::event::MouseButton;
    let mut bindings = PlayerBindings::new();
    bindings.set_pad(Some(slot_index as u32));
    match slot_index {
        0 => {
            bindings.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyW));
            bindings.bind(GameAction::MoveDown, PlayerSource::Keyboard(KeyCode::KeyS));
            bindings.bind(GameAction::MoveLeft, PlayerSource::Keyboard(KeyCode::KeyA));
            bindings.bind(GameAction::MoveRight, PlayerSource::Keyboard(KeyCode::KeyD));
            bindings.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::Space));
            bindings.bind(GameAction::Action1, PlayerSource::Mouse(MouseButton::Left));
            bindings.bind(GameAction::Action2, PlayerSource::Keyboard(KeyCode::ShiftLeft));
            bindings.bind(GameAction::Menu, PlayerSource::Keyboard(KeyCode::Escape));
        }
        1 => {
            bindings.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::ArrowUp));
            bindings.bind(GameAction::MoveDown, PlayerSource::Keyboard(KeyCode::ArrowDown));
            bindings.bind(GameAction::MoveLeft, PlayerSource::Keyboard(KeyCode::ArrowLeft));
            bindings.bind(GameAction::MoveRight, PlayerSource::Keyboard(KeyCode::ArrowRight));
            bindings.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::Enter));
            bindings.bind(GameAction::Action2, PlayerSource::Keyboard(KeyCode::ShiftRight));
            bindings.bind(GameAction::Menu, PlayerSource::Keyboard(KeyCode::Escape));
        }
        _ => {
            bindings.bind(GameAction::Menu, PlayerSource::Keyboard(KeyCode::Escape));
        }
    }
    for &(action, source) in STANDARD_PAD_LAYOUT {
        bindings.bind(action, source);
    }
    bindings
}

/// Defaults for the first `count` players: the game's own where it has them, then the engine's.
#[must_use]
pub fn reset_templates(count: usize, game_defaults: &[SlotDefaults]) -> Vec<PlayerBindings> {
    (0..count)
        .map(|slot_index| {
            let Some((pad, controls)) = game_defaults.get(slot_index) else {
                return default_player_template(slot_index);
            };
            let mut template = PlayerBindings::new();
            template.set_pad(*pad);
            for (action, sources) in controls {
                sources.iter().for_each(|&source| template.bind(*action, source));
            }
            template
        })
        .collect()
}

/// Build a collision-adjusted default template for `slot_index` that omits any
/// gamepad ID or non-reserved shared keyboard/mouse control already owned by
/// another player, recording omitted bindings so recovery never mistakes them
/// for explicit user removals.
pub(crate) fn collision_adjusted_template(
    existing_players: &[PlayerBindings],
    slot_index: usize,
) -> PlayerBindings {
    let mut template = default_player_template(slot_index);
    if let Some(pad) = template.pad() {
        if existing_players
            .iter()
            .enumerate()
            .any(|(other_index, existing)| other_index != slot_index && existing.pad() == Some(pad))
        {
            template.set_pad(None);
        }
    }

    let conflicting_shared: Vec<(GameAction, PlayerSource)> = template
        .all_bindings()
        .flat_map(|(action, sources)| {
            sources
                .iter()
                .copied()
                .filter(move |source| {
                    !is_reserved_action(action)
                        && !is_reserved_source(*source)
                        && !source.is_pad_source()
                        && existing_players.iter().enumerate().any(|(other_index, existing)| {
                            other_index != slot_index
                                && existing.all_bindings().any(|(_, other_sources)| {
                                    other_sources.iter().any(|other| {
                                        other.physical_control() == source.physical_control()
                                    })
                                })
                        })
                })
                .map(move |source| (action, source))
        })
        .collect();
    for &(action, source) in &conflicting_shared {
        template.unbind(action, &source);
    }
    template.mark_clean_local_template();
    template
}
