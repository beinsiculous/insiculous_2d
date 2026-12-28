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
fn a_party_dresses_a_guest_as_their_phone_asks_and_nobody_else_from_it() {
    let mut wardrobe = Wardrobe::load(Roster::default(), [with_cap(EGG), with_cap(PEAR)], &[IDLE], |look| Some(look.clone())).unwrap();
    wardrobe.local = [true, false];
    let capped = Outfit::new(PEAR.id, Some(CAP.id));
    let wearing = |base: &str, gear| crate::players::PlayerIdentity { outfit: Some(Outfit::new(base, gear)), ..Default::default() };
    let mut identities = SeatIdentities::default();
    assert_eq!(wardrobe.worn_by(PlayerId::P1, &identities), Some(&Outfit::new(EGG.id, None)));
    assert_eq!(wardrobe.worn_by(PlayerId(4), &identities), None, "a seat that asked for nothing");
    for seat in [0, 1, 4] {
        identities.set_guest(PlayerId(seat), wearing(PEAR.id, Some(CAP.id)));
    }
    assert_eq!(wardrobe.worn_by(PlayerId(4), &identities), Some(&capped));
    assert_eq!(wardrobe.worn_by(PlayerId::P2, &identities), Some(&capped));
    assert_eq!(wardrobe.worn_by(PlayerId::P1, &identities), Some(&Outfit::new(EGG.id, None)), "their own menu says");
    identities.set_guest(PlayerId(4), wearing("kiwi", None));
    assert_eq!(wardrobe.worn_by(PlayerId(4), &identities), None, "a look this build does not have");
    assert_eq!(wardrobe.worn_by(PlayerId(200), &identities), None);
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
    assert!(Wardrobe::<()>::load(Roster::default(), [with_cap(EGG)], &[IDLE], |_| None).is_none());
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
        menu.menu.activate(ctx, Row::Gear(0), 1);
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
