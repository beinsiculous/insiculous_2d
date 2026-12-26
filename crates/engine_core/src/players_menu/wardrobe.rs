//! Keep the catalog and the art that passed the game's compatibility checks together.
use super::{Base, Catalog, Choice, Entry, Outcome, PlayersMenu, Preview};
use crate::{
    contexts::GameContext,
    players::{Outfit, Roster, Seat},
};
use ui::UIContext;

mod sheets;
pub use sheets::SheetLook;

/// An outfit can be one sheet, a pair of roles, or a game's own composite.
pub struct Wardrobe<Art> {
    menu: PlayersMenu,
    outfits: Vec<(Outfit, Art)>,
    local: [bool; 2],
}

/// Apply the visual change even when the menu consumed this frame.
#[must_use]
pub struct WardrobeUpdate {
    /// Skip game input and simulation, including on the frame the menu closes.
    pub consumed: bool,
    /// Refresh live and detached sprites after Apply, a local/remote
    /// handoff or the start of a new editor play session.
    pub refresh: bool,
}

impl<Art> Wardrobe<Art> {
    /// Offer only complete outfits. A missing bare look removes that base and
    /// all its gear. The first available bare look supplies the fallback.
    /// List only compatible gear for each base. A failed load of a listed
    /// combination raises the missing art notice. Return None for no catalog.
    pub fn load(
        roster: Roster,
        bases: impl IntoIterator<Item = Base>,
        poses: &[Choice],
        mut load: impl FnMut(&Outfit) -> Option<Art>,
    ) -> Option<Self> {
        let mut outfits = Vec::new();
        let mut available = Vec::new();
        let mut missing = false;
        for Base {
            choice,
            gear: accessories,
        } in bases
        {
            let bare = Outfit::new(choice.id, None);
            let Some(art) = load(&bare) else {
                missing = true;
                continue;
            };
            outfits.push((bare, art));
            let mut gear = Vec::new();
            for item in accessories {
                let look = Outfit::new(choice.id, Some(item.id));
                if let Some(art) = load(&look) {
                    outfits.push((look, art));
                    gear.push(item);
                } else {
                    missing = true;
                }
            }
            available.push(Base { choice, gear });
        }
        let catalog = Catalog::new(available, poses.to_vec())?.with_missing_art(missing);
        Some(Self {
            menu: PlayersMenu::new(roster, catalog),
            outfits,
            local: [false; 2],
        })
    }

    /// Choose a bare starting look for a local guest. Preview and gameplay
    /// share this look, which follows the guest through a profile trade.
    /// Explicit choices and named players take priority.
    /// Missing art, CPU and remote actors use the ordinary catalog default.
    /// Configure before the first update. This never changes a save.
    #[must_use]
    pub fn with_guest_base(mut self, seat: Seat, base: Choice) -> Self {
        self.menu.catalog.set_guest_base(seat, base);
        self
    }

    /// Call on local confirmation at title or in response to a pause request.
    /// On success, stop dispatch for this frame. The host keeps its pause
    /// timing in force on opening, while editing and on return to pause.
    pub fn open(&mut self, ctx: &mut GameContext, entry: Entry) -> bool {
        self.menu.open(ctx, entry)
    }

    /// Whether to draw the player editor instead of the rest of the game's UI.
    pub fn is_open(&self) -> bool {
        self.menu.is_open()
    }

    /// Call before other input on every frame, even with the editor closed.
    /// CPU and absent seats are false. Remote controllers are filtered here.
    /// The title editor lets both local players prepare future looks.
    /// Equipped art and labels always follow the humans in the current mode.
    pub fn update(&mut self, ctx: &mut GameContext, humans: [bool; 2]) -> WardrobeUpdate {
        let local = PlayersMenu::local_seats(ctx, Entry::Pause(humans));
        let changed = local != self.local;
        self.local = local;
        if self.menu.is_open() && matches!(self.menu.entry, Entry::Pause(_)) {
            // A mode change during editing must revoke access to an absent seat.
            self.menu.entry = Entry::Pause(humans);
        }
        let outcome = self.menu.update(ctx);
        WardrobeUpdate {
            consumed: outcome != Outcome::Inactive,
            refresh: changed || outcome == Outcome::Applied || ctx.play_started(),
        }
    }

    fn local_seat(&self, index: usize) -> Option<Seat> {
        self.local
            .get(index)
            .copied()
            .filter(|local| *local)
            .map(|_| [Seat::One, Seat::Two][index])
    }

    fn art(&self, look: &Outfit) -> &Art {
        &self
            .outfits
            .iter()
            .find(|(outfit, _)| outfit == look)
            .unwrap_or(&self.outfits[0])
            .1
    }

    /// Committed art for the zero-based gameplay slot, or the bare default
    /// before the first update and for non-local actors.
    pub fn equipped(&self, index: usize) -> &Art {
        self.art(self.menu.look(self.local_seat(index)))
    }

    /// The disambiguated HUD label for a local, named player on a private screen.
    pub fn label(&self, index: usize) -> Option<String> {
        self.menu.hud_label(self.local_seat(index))
    }

    /// Give the game the actual art for its draft, independently of the
    /// outfits being worn in the paused world.
    pub fn draw(
        &self,
        ctx: &mut GameContext,
        draw: impl FnOnce(&mut UIContext, Preview<'_>, &Art),
    ) {
        self.menu.draw(ctx, |ui, preview| {
            let art = self.art(preview.look);
            draw(ui, preview, art);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::Row;
    use super::*;
    use crate::{game::Game, game_config::GameConfig, test_support::GameHarness};
    use input::{prelude::KeyCode, InputEvent, PlayerId};

    const EGG: Choice = Choice::new("egg", "look.egg", "Egg");
    const PEAR: Choice = Choice::new("pear", "look.pear", "Pear");
    const CAP: Choice = Choice::new("cap", "gear.cap", "Cap");
    const IDLE: Choice = Choice::new("idle", "pose.idle", "Idle");

    fn with_cap(choice: Choice) -> Base {
        Base {
            choice,
            gear: vec![CAP],
        }
    }

    #[test]
    fn a_guest_base_only_changes_the_unconfigured_local_seat() {
        let load = |roster: Roster, pear_available| {
            let mut wardrobe =
                Wardrobe::load(roster, [with_cap(EGG), with_cap(PEAR)], &[IDLE], |look| {
                    (pear_available || look.base == EGG.id).then(|| look.clone())
                })
                .unwrap()
                .with_guest_base(Seat::Two, PEAR);
            wardrobe.local = [true, true];
            wardrobe
        };
        let egg = Outfit::new(EGG.id, None);
        let pear = Outfit::new(PEAR.id, None);
        let mut wardrobe = load(Roster::default(), true);
        assert_eq!(wardrobe.equipped(0), &egg);
        assert_eq!(wardrobe.equipped(1), &pear);
        assert_eq!(wardrobe.menu.look(Some(Seat::Two)), &pear);
        assert!(wardrobe.menu.players().profiles().is_empty());
        wardrobe.local[1] = false;
        assert_eq!(wardrobe.equipped(1), &egg);
        assert_eq!(load(Roster::default(), false).equipped(1), &egg);

        let mut roster = Roster::default();
        let mut draft = roster.players().clone();
        draft.equip(Seat::Two, egg.clone()).unwrap();
        roster.apply(&draft).unwrap();
        assert_eq!(load(roster, true).equipped(1), &egg);

        let mut roster = Roster::default();
        let mut draft = roster.players().clone();
        let cap = Outfit::new(EGG.id, Some(CAP.id));
        let name = draft.create("Rye", cap.clone()).unwrap();
        draft.select(Seat::Two, Some(name)).unwrap();
        roster.apply(&draft).unwrap();
        let mut wardrobe = load(roster, true);
        assert_eq!(wardrobe.equipped(1), &cap);
        let mut draft = wardrobe.menu.players().clone();
        draft.select(Seat::Two, None).unwrap();
        wardrobe.menu.roster.apply(&draft).unwrap();
        assert_eq!(wardrobe.equipped(1), &pear);
    }

    #[test]
    fn an_explicit_unavailable_guest_outfit_uses_the_ordinary_base_until_art_returns() {
        let mut roster = Roster::default();
        let mut draft = roster.players().clone();
        let capped = Outfit::new(PEAR.id, Some(CAP.id));
        draft.equip(Seat::Two, capped.clone()).unwrap();
        roster.apply(&draft).unwrap();
        let load = |roster, available| {
            Wardrobe::load(roster, [with_cap(EGG), with_cap(PEAR)], &[IDLE], |look| {
                (available || look != &capped).then(|| look.clone())
            })
            .unwrap()
            .with_guest_base(Seat::Two, PEAR)
        };
        let wardrobe = load(roster, false);
        assert_eq!(
            wardrobe.menu.look(Some(Seat::Two)),
            &Outfit::new(EGG.id, None)
        );
        let restored = load(wardrobe.menu.roster, true);
        assert_eq!(restored.menu.look(Some(Seat::Two)), &capped);
    }

    #[test]
    fn a_trade_carries_the_untouched_guest_look_only_on_apply() {
        for (guest, named) in [(Seat::One, Seat::Two), (Seat::Two, Seat::One)] {
            let mut run = start();
            let mut roster = Roster::default();
            let mut draft = roster.players().clone();
            let rye = draft
                .create("Rye", Outfit::new(EGG.id, Some(CAP.id)))
                .unwrap();
            draft.select(named, Some(rye)).unwrap();
            roster.apply(&draft).unwrap();
            run.game_mut().wardrobe =
                Wardrobe::load(roster, [with_cap(EGG), with_cap(PEAR)], &[IDLE], |look| {
                    Some(look.base == PEAR.id)
                })
                .unwrap()
                .with_guest_base(Seat::Two, PEAR);
            run.step(0.016, &[]);
            let expected = Outfit::new(if guest == Seat::Two { PEAR.id } else { EGG.id }, None);
            run.context(|game, ctx| {
                let menu = &mut game.wardrobe.menu;
                for action in [Row::Cancel, Row::Apply] {
                    assert!(menu.open(ctx, Entry::Title));
                    if menu.seat != guest {
                        menu.activate(ctx, Row::Seat, 1);
                    }
                    menu.activate(ctx, Row::Profile, 1);
                    assert_eq!(
                        menu.catalog.look(menu.draft.as_ref().unwrap(), named),
                        &expected
                    );
                    assert_eq!(menu.look(Some(guest)), &expected);
                    menu.activate(ctx, action, 1);
                    if action == Row::Cancel {
                        assert!(menu.players().chosen_look(guest).is_none());
                        assert_eq!(menu.players().selected(named).unwrap().id(), rye);
                    }
                }
                assert_eq!(menu.players().selected(guest).unwrap().id(), rye);
                assert_eq!(menu.look(Some(named)), &expected);
            });
        }
    }

    #[test]
    fn incompatible_gear_is_not_a_missing_asset() {
        let bases = [
            Base {
                choice: EGG,
                gear: vec![],
            },
            with_cap(PEAR),
        ];
        let wardrobe = Wardrobe::load(Roster::default(), bases, &[IDLE], |outfit| {
            assert!(outfit.base == PEAR.id || outfit.accessory.is_none());
            Some(())
        })
        .unwrap();
        assert!(!wardrobe.menu.catalog.missing);
        assert_eq!(wardrobe.outfits.len(), 3);
    }

    #[test]
    fn missing_bases_skip_all_their_gear_and_keep_preview_and_fallback_together() {
        let wardrobe = Wardrobe::load(
            Roster::default(),
            [EGG, PEAR].map(with_cap),
            &[IDLE],
            |outfit| {
                if outfit.base == EGG.id {
                    assert!(outfit.accessory.is_none());
                    None
                } else {
                    Some(if outfit.accessory.is_some() {
                        "capped"
                    } else {
                        "bare"
                    })
                }
            },
        )
        .unwrap();
        assert!(wardrobe.menu.catalog.missing);
        assert_eq!(*wardrobe.equipped(0), "bare");
        assert_eq!(*wardrobe.art(&Outfit::new("pear", Some("cap"))), "capped");
        assert!(
            Wardrobe::<()>::load(Roster::default(), [with_cap(EGG)], &[IDLE], |_| None).is_none()
        );
    }

    #[test]
    fn a_missing_accessory_does_not_erase_the_saved_choice() {
        let mut roster = Roster::default();
        let look = Outfit::new("egg", Some("cap"));
        let mut draft = roster.players().clone();
        draft.equip(Seat::One, look.clone()).unwrap();
        roster.apply(&draft).unwrap();
        let mut wardrobe = Wardrobe::load(roster, [with_cap(EGG)], &[IDLE], |outfit| {
            outfit.accessory.is_none().then_some("bare")
        })
        .unwrap();
        wardrobe.local = [true, true];
        assert!(wardrobe.menu.catalog.missing);
        assert_eq!(*wardrobe.equipped(0), "bare");
        assert_eq!(
            wardrobe
                .menu
                .players()
                .resolved(Seat::One, &wardrobe.menu.catalog.default, |_| true),
            &look
        );
    }

    struct Host {
        wardrobe: Wardrobe<bool>,
        humans: [bool; 2],
        refresh: bool,
        consumed: bool,
        preview: Option<bool>,
    }
    impl Game for Host {
        fn update(&mut self, ctx: &mut GameContext) {
            let change = self.wardrobe.update(ctx, self.humans);
            self.refresh = change.refresh;
            self.consumed = change.consumed;
            self.preview = None;
            self.wardrobe
                .draw(ctx, |_, _, art| self.preview = Some(*art));
        }
    }

    fn start() -> GameHarness<Host> {
        let mut roster = Roster::default();
        let mut draft = roster.players().clone();
        let name = draft
            .create("Rye", Outfit::new("egg", Some("cap")))
            .unwrap();
        draft.select(Seat::Two, Some(name)).unwrap();
        roster.apply(&draft).unwrap();
        let wardrobe = Wardrobe::load(roster, [with_cap(EGG)], &[IDLE], |outfit| {
            Some(outfit.accessory.is_some())
        })
        .unwrap();
        let mut run = GameHarness::new(
            Host {
                wardrobe,
                humans: [true; 2],
                refresh: false,
                consumed: false,
                preview: None,
            },
            GameConfig::default(),
        );
        run.step(0.016, &[]);
        assert!(run.game().refresh);
        assert!(!run.game().consumed);
        run
    }

    #[test]
    fn a_new_play_session_refreshes_committed_art_once_even_with_the_same_seats() {
        let mut run = start();
        run.step(0.016, &[]);
        assert!(!run.game().refresh);
        run.context(|host, ctx| {
            ctx.mark_play_started();
            let input = ctx.input.without_mouse_buttons();
            ctx.with_input(&input, |inner| host.update(inner));
            assert!(host.refresh);
            assert!(!host.consumed);
            assert!(*host.wardrobe.equipped(1));
        });
        run.step(0.016, &[]);
        assert!(!run.game().refresh);
    }

    fn preview_cap(run: &mut GameHarness<Host>) {
        run.context(|game, ctx| {
            let menu = &mut game.wardrobe;
            ctx.time_scale = 0.;
            assert!(menu.open(ctx, Entry::Pause(game.humans)));
            menu.menu.activate(ctx, Row::Gear, 1);
        });
        run.step(0.016, &[]);
        assert_eq!(run.game().preview, Some(true));
        assert!(!*run.game().wardrobe.equipped(0));
        assert!(run.game().consumed);
        assert!(!run.game().refresh);
        run.context(|_, ctx| assert_eq!(ctx.time_scale, 0.));
    }

    #[test]
    fn opening_consumes_the_host_action_and_preserves_its_clock_through_cancel() {
        let mut run = start();
        run.context(|game, ctx| {
            ctx.time_scale = 0.5;
            assert!(!game.wardrobe.update(ctx, game.humans).consumed);
            assert!(game.wardrobe.open(ctx, Entry::Pause(game.humans)));
            assert!(game.wardrobe.is_open());
        });
        run.step(0.016, &[]);
        assert!(run.game().consumed);
        run.context(|_, ctx| assert_eq!(ctx.time_scale, 0.5));
        run.step(0.016, &[InputEvent::KeyPressed(KeyCode::Escape)]);
        assert!(run.game().consumed);
        assert!(!run.game().wardrobe.is_open());
        run.context(|_, ctx| assert_eq!(ctx.time_scale, 0.5));
    }

    #[test]
    fn title_prepares_both_seats_without_dressing_a_cpu_in_the_match() {
        let mut run = start();
        run.game_mut().humans[1] = false;
        run.step(0.016, &[]);
        run.context(|game, ctx| {
            assert!(game.wardrobe.open(ctx, Entry::Title));
            game.wardrobe.menu.activate(ctx, Row::Seat, 1);
        });
        run.step(0.016, &[]);
        assert_eq!(run.game().preview, Some(true));
        assert!(!*run.game().wardrobe.equipped(1));
        assert!(run.game().wardrobe.label(1).is_none());
        run.step(0.016, &[InputEvent::KeyPressed(KeyCode::Escape)]);
        run.context(|game, ctx| {
            assert!(game.wardrobe.open(ctx, Entry::Pause(game.humans)));
            assert!(!game.wardrobe.menu.rows().contains(&Row::Seat));
        });
    }

    #[test]
    fn only_apply_switches_the_live_art_and_the_closing_input_is_consumed() {
        let mut run = start();
        preview_cap(&mut run);
        run.step(0.016, &[InputEvent::KeyPressed(KeyCode::Escape)]);
        assert!(run.game().consumed);
        assert!(!run.game().refresh);
        assert!(!*run.game().wardrobe.equipped(0));
        run.step(0.016, &[InputEvent::KeyReleased(KeyCode::Escape)]);
        preview_cap(&mut run);
        let menu = &mut run.game_mut().wardrobe.menu;
        menu.focus = menu
            .rows()
            .iter()
            .position(|row| *row == Row::Apply)
            .unwrap();
        run.step(0.016, &[InputEvent::KeyPressed(KeyCode::Enter)]);
        // The in-memory roster asks for acknowledgement of the session-only save.
        assert!(run.game().consumed);
        assert!(!run.game().refresh);
        run.step(0.016, &[InputEvent::KeyReleased(KeyCode::Enter)]);
        run.step(0.016, &[InputEvent::KeyPressed(KeyCode::Enter)]);
        assert!(run.game().consumed);
        assert!(run.game().refresh);
        assert!(run.game().preview.is_none());
        assert!(*run.game().wardrobe.equipped(0));
        run.step(0.016, &[InputEvent::KeyReleased(KeyCode::Enter)]);
        assert!(!run.game().consumed);
        assert!(!run.game().refresh);
    }

    #[test]
    fn losing_a_human_seat_discards_unapplied_edits_and_refreshes_committed_art() {
        let mut run = start();
        preview_cap(&mut run);
        run.game_mut().humans[1] = false;
        run.step(0.016, &[]);
        assert!(run.game().consumed);
        assert!(run.game().refresh);
        assert!(!run.game().wardrobe.is_open());
        assert!(!*run.game().wardrobe.equipped(0));
        assert!(!*run.game().wardrobe.equipped(1));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn sharing_suppresses_both_hud_paths_without_changing_the_players() {
        use super::super::access::SHARING;
        let run = start();
        let wardrobe = &run.game().wardrobe;
        assert!(wardrobe.label(1).is_some());
        SHARING.set(true);
        assert_eq!(wardrobe.label(1), None);
        assert_eq!(wardrobe.menu.hud_label(Some(Seat::Two)), None);
        assert!(*wardrobe.equipped(1));
        SHARING.set(false);
        assert_eq!(wardrobe.label(1).as_deref(), Some("Rye (1)"));
    }

    #[test]
    fn remote_takeover_and_cpu_slots_hide_names_and_revert_art_until_control_returns() {
        let mut run = start();
        run.step(0.016, &[]);
        assert!(*run.game().wardrobe.equipped(1));
        assert_eq!(run.game().wardrobe.label(1).as_deref(), Some("Rye (1)"));
        run.step(0.016, &[]);
        assert!(!run.game().refresh);
        run.step(
            0.016,
            &[InputEvent::RemotePlayerUpdated {
                player: PlayerId::P2,
                action_mask: 0,
                move_x: 0.,
                move_y: 0.,
            }],
        );
        assert!(run.game().refresh);
        assert!(!*run.game().wardrobe.equipped(1));
        assert_eq!(run.game().wardrobe.label(1), None);
        run.context(|game, _| game.humans[1] = false);
        run.step(0.016, &[InputEvent::RemotePlayerCleared(PlayerId::P2)]);
        assert!(!*run.game().wardrobe.equipped(1));
        run.context(|game, _| game.humans[1] = true);
        run.step(0.016, &[]);
        assert!(run.game().refresh);
        assert!(*run.game().wardrobe.equipped(1));
        assert!(!*run.game().wardrobe.equipped(2));
    }

    #[test]
    fn a_quiet_guest_keeps_their_seat_until_the_room_releases_it() {
        let mut run = start();
        preview_cap(&mut run);
        run.step(0.016, &[InputEvent::RemoteSeatsChanged { seat_mask: 0b10 }]);
        assert!(run.game().refresh);
        assert!(run.game().consumed);
        assert!(!run.game().wardrobe.is_open());
        assert!(!*run.game().wardrobe.equipped(0));
        assert!(!*run.game().wardrobe.equipped(1));
        assert_eq!(run.game().wardrobe.label(1), None);

        run.step(
            0.016,
            &[InputEvent::RemotePlayerUpdated {
                player: PlayerId::P2,
                action_mask: 1,
                move_x: 0.,
                move_y: 0.,
            }],
        );
        for _ in 0..65 {
            run.step(0.016, &[]);
            assert!(!run.game().refresh);
        }
        run.context(|game, ctx| {
            assert!(ctx.input.remote_players().player(PlayerId::P2).is_none());
            assert!(game.wardrobe.open(ctx, Entry::Title));
            assert_eq!(game.wardrobe.menu.local, [true, false]);
        });
        run.step(0.016, &[InputEvent::RemoteSeatsChanged { seat_mask: 0b11 }]);
        assert!(run.game().consumed);
        assert!(!run.game().wardrobe.is_open());
        run.context(|game, ctx| assert!(!game.wardrobe.open(ctx, Entry::Title)));
        run.step(0.016, &[InputEvent::RemoteSeatsChanged { seat_mask: 0 }]);
        assert!(run.game().refresh);
        assert_eq!(run.game().wardrobe.label(1).as_deref(), Some("Rye (1)"));
        assert!(*run.game().wardrobe.equipped(1));
    }
}
