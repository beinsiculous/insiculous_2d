//! Controls a player holds only because another player took theirs, and the one-player view that
//! leaves them out.

use std::borrow::Cow;

use crate::input_mapping::GameAction;

use super::{InputSettings, PlayerBindings, PlayerId, PlayerSource};

/// A binding that arrived by a swap with another player, and the control it replaced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SwappedIn {
    pub action: GameAction,
    pub source: PlayerSource,
    /// What the player had here before the first swap: getting it back ends the mark.
    pub lost: PlayerSource,
    /// Whose control it was before the first swap, and what it did: returning there ends the mark.
    pub from: (PlayerId, GameAction),
}

impl PlayerBindings {
    /// Bindings this player never chose: another player took a control and left theirs behind.
    #[must_use]
    pub fn swapped_in(&self) -> &[SwappedIn] {
        &self.swapped_in
    }

    /// Restore saved marks without dirtying the slot. A mark whose binding is gone is dropped, so
    /// call this after the bindings are in.
    pub fn init_swapped_in(&mut self, marks: Vec<SwappedIn>) {
        self.swapped_in = marks;
        let Self { swapped_in, mapping, .. } = self;
        swapped_in.retain(|mark| mapping.bindings(mark.action).contains(&mark.source));
    }

    /// The control `source` stands in for on `action`: itself unless it arrived by a swap.
    pub(crate) fn lost_to_swap(&self, action: GameAction, source: PlayerSource) -> PlayerSource {
        self.swapped_in
            .iter()
            .find(|mark| mark.action == action && mark.source == source)
            .map_or(source, |mark| mark.lost)
    }

    /// Forget that `source` arrived by a swap; returns whether it had.
    pub(crate) fn clear_swapped_in(&mut self, action: GameAction, source: PlayerSource) -> bool {
        let before = self.swapped_in.len();
        self.swapped_in.retain(|mark| mark.action != action || mark.source != source);
        self.swapped_in.len() != before
    }
}

/// Mark `swapped`, which a rebind of `rebound` just moved to `receiver` in exchange for `taken`.
///
/// Nothing is marked within one player, for a control the receiver held already, or for one that
/// is back where it started.
pub(crate) fn mark_cross_player_swap(
    before: &[PlayerBindings],
    players: &mut [PlayerBindings],
    rebound: (PlayerId, GameAction),
    receiver: (PlayerId, GameAction),
    taken: PlayerSource,
    swapped: PlayerSource,
) {
    let (receiving_player, receiving_action) = receiver;
    let receiver_before = &before[receiving_player.index()];
    if receiving_player == rebound.0 || receiver_before.bindings(receiving_action).contains(&swapped) {
        return;
    }
    let lost = receiver_before.lost_to_swap(receiving_action, taken);
    let from = before[rebound.0.index()]
        .swapped_in
        .iter()
        .find(|mark| mark.action == rebound.1 && mark.source == swapped)
        .map_or(rebound, |mark| mark.from);
    if swapped != lost && from != receiver {
        players[receiving_player.index()].swapped_in.push(SwappedIn {
            action: receiving_action,
            source: swapped,
            lost,
            from,
        });
    }
}

impl InputSettings {
    /// The bindings a match answers to, on its prompts as in its play: [`Self::solo`] when one
    /// person plays alone, and these as they are otherwise.
    #[must_use]
    pub fn for_match(&self, lone_player: bool) -> Cow<'_, Self> {
        if lone_player { self.solo() } else { Cow::Borrowed(self) }
    }

    /// These settings as a one-player mode reads them, where one person drives every slot.
    ///
    /// A control a player rebinds away from can land on the other slot, and would go on acting for
    /// the same person. This view leaves those out. It keeps one only when its action would
    /// otherwise have no control of that kind in any slot.
    #[must_use]
    pub fn solo(&self) -> Cow<'_, Self> {
        let has_chosen_control = |mark: &SwappedIn| {
            self.players.iter().any(|player| {
                player.bindings(mark.action).iter().any(|&source| {
                    source.source_class() == mark.source.source_class()
                        && player.lost_to_swap(mark.action, source) == source
                })
            })
        };
        let ignored: Vec<(usize, SwappedIn)> = self
            .players
            .iter()
            .enumerate()
            .flat_map(|(index, player)| player.swapped_in.iter().map(move |mark| (index, *mark)))
            .filter(|(_, mark)| has_chosen_control(mark))
            .collect();
        if ignored.is_empty() {
            return Cow::Borrowed(self);
        }
        let mut view = Self::from_players(self.players.clone());
        for (index, mark) in ignored {
            view.players[index].unbind(mark.action, &mark.source);
        }
        Cow::Owned(view)
    }
}

#[cfg(test)]
mod tests {
    use winit::keyboard::KeyCode;

    use super::*;
    use crate::input_handler::{InputEvent, InputHandler};
    use crate::player::PlayerId;

    const FIRE: GameAction = GameAction::Action1;
    const LEFT: GameAction = GameAction::MoveLeft;

    fn key(code: KeyCode) -> PlayerSource {
        PlayerSource::Keyboard(code)
    }

    fn rebound(steps: &[(PlayerId, GameAction, KeyCode)]) -> InputSettings {
        let mut settings = InputSettings::default_two_player();
        for &(player, action, code) in steps {
            settings.rebind_with_swap(player, action, key(code)).expect("the rebind is taken");
        }
        settings
    }

    /// Whether `code` alone drives `action` for either slot.
    fn acts(settings: &InputSettings, action: GameAction, code: KeyCode) -> bool {
        let mut input = InputHandler::new();
        input.queue_event(InputEvent::KeyPressed(code));
        input.process_queued_events();
        [PlayerId::P1, PlayerId::P2].iter().any(|&player| settings.is_active(player, action, &input))
    }

    #[test]
    fn a_key_swapped_to_the_other_player_acts_for_two_and_not_for_one() {
        let settings = rebound(&[(PlayerId::P1, FIRE, KeyCode::ArrowLeft)]);
        assert!(acts(&settings, LEFT, KeyCode::Space), "player two keeps a full set");
        let solo = settings.solo();
        assert!(!acts(&solo, LEFT, KeyCode::Space));
        assert!(acts(&solo, FIRE, KeyCode::ArrowLeft));
        assert!(acts(&solo, LEFT, KeyCode::KeyA));
        assert!(acts(&solo, GameAction::MoveUp, KeyCode::ArrowUp), "untouched keys stay");
    }

    #[test]
    fn settings_nobody_swapped_are_read_as_they_are() {
        assert!(matches!(InputSettings::default_two_player().solo(), Cow::Borrowed(_)));
        let within_one_player = rebound(&[(PlayerId::P1, FIRE, KeyCode::KeyW)]);
        assert!(matches!(within_one_player.solo(), Cow::Borrowed(_)), "both keys are still player one's");
    }

    #[test]
    fn swapping_back_gives_the_other_player_their_own_key_again() {
        let settings = rebound(&[
            (PlayerId::P1, FIRE, KeyCode::ArrowLeft),
            (PlayerId::P1, FIRE, KeyCode::Space),
        ]);
        assert!(acts(&settings.solo(), LEFT, KeyCode::ArrowLeft));
    }

    #[test]
    fn taking_the_key_back_from_player_twos_row_restores_both_players() {
        let settings = rebound(&[
            (PlayerId::P1, FIRE, KeyCode::ArrowLeft),
            (PlayerId::P2, LEFT, KeyCode::ArrowLeft),
        ]);
        let solo = settings.solo();
        assert!(acts(&solo, FIRE, KeyCode::Space) && acts(&solo, LEFT, KeyCode::ArrowLeft));
        assert!(matches!(solo, Cow::Borrowed(_)));
    }

    #[test]
    fn a_key_the_other_player_already_held_stays_theirs() {
        let mut settings = InputSettings::default_two_player();
        settings.player_mut(PlayerId::P2).expect("player two").bind(LEFT, key(KeyCode::Space));
        settings.rebind_with_swap(PlayerId::P1, FIRE, key(KeyCode::ArrowLeft)).expect("the rebind is taken");
        assert!(acts(&settings.solo(), LEFT, KeyCode::Space));
    }

    #[test]
    fn a_key_swapped_in_twice_still_remembers_the_first_one_lost() {
        let settings = rebound(&[
            (PlayerId::P1, FIRE, KeyCode::ArrowLeft),
            (PlayerId::P1, GameAction::MoveUp, KeyCode::Space),
        ]);
        assert!(!acts(&settings.solo(), LEFT, KeyCode::KeyW));
        let marks = settings.player(PlayerId::P2).expect("player two").swapped_in();
        let expected = SwappedIn {
            action: LEFT,
            source: key(KeyCode::KeyW),
            lost: key(KeyCode::ArrowLeft),
            from: (PlayerId::P1, GameAction::MoveUp),
        };
        assert_eq!(marks, [expected]);
    }

    #[test]
    fn a_swapped_in_key_the_player_then_chooses_is_theirs_and_is_saved() {
        let mut settings = rebound(&[(PlayerId::P1, FIRE, KeyCode::ArrowLeft)]);
        settings.take_dirty();
        settings.rebind_with_swap(PlayerId::P2, LEFT, key(KeyCode::Space)).expect("confirmed");
        assert!(acts(&settings.solo(), LEFT, KeyCode::Space));
        assert!(settings.is_dirty());
    }

    #[test]
    fn an_action_left_with_only_swapped_in_keys_keeps_them() {
        let settings = rebound(&[
            (PlayerId::P1, FIRE, KeyCode::ArrowLeft),
            (PlayerId::P2, FIRE, KeyCode::KeyA),
        ]);
        let solo = settings.solo();
        assert!(acts(&solo, LEFT, KeyCode::Space) && acts(&solo, LEFT, KeyCode::Enter));
    }

    #[test]
    fn binding_a_swapped_in_key_directly_makes_it_the_players_own() {
        let mut settings = rebound(&[(PlayerId::P1, FIRE, KeyCode::ArrowLeft)]);
        settings.take_dirty();
        settings.player_mut(PlayerId::P2).expect("player two").bind(LEFT, key(KeyCode::Space));
        assert!(acts(&settings.solo(), LEFT, KeyCode::Space));
        assert!(settings.take_dirty());
    }

    #[test]
    fn a_reset_forgets_every_swap() {
        let mut settings = rebound(&[(PlayerId::P1, FIRE, KeyCode::ArrowLeft)]);
        settings.reset_all_to_defaults();
        assert!(matches!(settings.solo(), Cow::Borrowed(_)));
    }
}
