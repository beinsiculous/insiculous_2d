//! The screens a player meets before their first match, driven as they would drive them.
use super::super::{controls::Row, creator::{Control, Step}, Base, Choice, Slot};
use super::*;
use crate::{game::Game, game_config::GameConfig, players::{GearSlot, PlayerCode, PlayerColor, PlayerIdentity}, test_support::GameHarness};
use input::{prelude::KeyCode, GamepadButton, InputEvent, PlayerId};
use std::path::Path;

mod gear;
mod site;

const EGG: Choice = Choice::new("egg", "look.egg", "Egg");
const PEAR: Choice = Choice::new("pear", "look.pear", "Pear");
const BOW: Choice = Choice::new("bow", "gear.bow", "Bow");
const HAT: Choice = Choice::new("hat", "gear.hat", "Hat");
const SLOTS: [Slot; 2] = [
    Slot { worn_on: GearSlot::Neck, name: Choice::new("neck", "slot.neck", "Collar"), gear: &["bow"] },
    Slot { worn_on: GearSlot::Head, name: Choice::new("head", "slot.head", "Hats"), gear: &["hat"] },
];
const IDLE: Choice = Choice::new("idle", "pose.idle", "Idle");

struct Host {
    wardrobe: Wardrobe<()>,
    humans: [bool; 2],
    matches: usize,
}

impl Host {
    fn ask(&mut self, ctx: &mut GameContext) {
        if self.wardrobe.ready_to_play(ctx, self.humans) {
            self.begin(ctx);
        }
    }

    fn begin(&mut self, ctx: &mut GameContext) {
        self.matches += 1;
        self.wardrobe.begin_match(ctx, self.humans);
    }
}

impl Game for Host {
    fn update(&mut self, ctx: &mut GameContext) {
        if self.wardrobe.update(ctx, self.humans).begin {
            self.begin(ctx);
        }
        self.wardrobe.draw(ctx, |_, _, _| {});
    }
}

fn launch(roster: Roster, humans: [bool; 2]) -> GameHarness<Host> {
    launch_with(roster, humans, &[], GearRules::default())
}

fn launch_with(roster: Roster, humans: [bool; 2], gear: &[Choice], rules: GearRules) -> GameHarness<Host> {
    let bases = [EGG, PEAR].map(|choice| Base { choice, gear: gear.to_vec() });
    let wardrobe = Wardrobe::load_with_rules(roster, bases, &[IDLE], rules, |_| Some(()))
        .unwrap()
        .with_codes();
    let mut run = GameHarness::new(
        Host {
            wardrobe,
            humans,
            matches: 0,
        },
        GameConfig::default(),
    );
    run.step(0.016, &[]);
    run
}

fn first_match(file: &Path, humans: [bool; 2]) -> GameHarness<Host> {
    let mut run = launch(Roster::at(file), humans);
    run.context(|game, ctx| game.ask(ctx));
    run.step(0.016, &[]);
    run
}

/// Reach the row of a list that reads `label` with the keyboard alone, and choose it.
fn choose(run: &mut GameHarness<Host>, label: &str) {
    for _ in 0..12 {
        if run.draws_text(&format!(">  {label}")) {
            run.tap(KeyCode::Enter);
            return;
        }
        run.tap(KeyCode::ArrowDown);
    }
    panic!("no row reads {label}");
}

/// Press the big button, and nothing else, until this player's screens are done.
fn go_on(run: &mut GameHarness<Host>) -> usize {
    let seat = run.game().wardrobe.menu.seat;
    for presses in 0..10 {
        let menu = &run.game().wardrobe.menu;
        if !menu.is_creating() || menu.seat != seat || (presses > 0 && menu.error.is_some()) {
            return presses;
        }
        run.tap(KeyCode::Enter);
    }
    panic!("the big button leads nowhere");
}

/// Reach a control with Tab, and choose it.
fn pick(run: &mut GameHarness<Host>, control: Control) {
    for _ in 0..40 {
        if run.game().wardrobe.menu.creator.focus == control {
            run.tap(KeyCode::Enter);
            return;
        }
        run.tap(KeyCode::Tab);
    }
    panic!("{control:?} is not on this screen");
}

fn step(run: &GameHarness<Host>) -> Step {
    run.game().wardrobe.menu.creator.step
}

fn type_letters(run: &mut GameHarness<Host>, letters: &str) {
    assert_eq!(step(run), Step::Letters);
    run.context(|game, _| game.wardrobe.menu.type_letters(letters));
}

fn labels(run: &mut GameHarness<Host>) -> [String; 2] {
    run.context(|_, ctx| [PlayerId::P1, PlayerId::P2].map(|seat| ctx.identities.label(seat)))
}

#[test]
fn a_first_match_waits_for_the_player_and_the_next_launch_never_asks() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("players.json");
    let mut run = first_match(&file, [true, false]);
    assert!(run.game().wardrobe.is_open());
    assert!(run.draws_text("Pick 1 to 3 letters"));
    assert!(run.draws_text("They show who you are in multiplayer"));
    assert_eq!(run.game().matches, 0);

    type_letters(&mut run, "jb");
    run.tap(KeyCode::Enter);
    assert!(run.draws_text("Pick your color"));
    for color in ["Green", "Gold", "Sky", "Pink", "Violet", "Orange", "Mint", "Lemon"] {
        assert!(run.draws_text(color), "{color} is named on its swatch");
    }
    assert!(!run.draws_text("They show who you are in multiplayer"));
    pick(&mut run, Control::Choice(1));
    pick(&mut run, Control::Next);
    pick(&mut run, Control::Choice(1));
    // Once more on the same picture goes on.
    run.tap(KeyCode::Enter);
    assert!(!run.game().wardrobe.is_open());
    assert_eq!(run.game().matches, 1);
    assert_eq!(labels(&mut run)[0], "JB");
    run.context(|_, ctx| assert_eq!(ctx.identities.color(PlayerId::P1), PlayerColor::Gold));

    let mut again = first_match(&file, [true, false]);
    assert!(!again.game().wardrobe.is_open());
    assert_eq!(again.game().matches, 1);
    assert_eq!(labels(&mut again)[0], "JB");
    let players = again.game().wardrobe.menu.players();
    assert_eq!(players.selected(Seat::One).unwrap().outfit().base, PEAR.id);
}

#[test]
fn the_big_button_alone_fills_everything_in_and_leaving_keeps_nothing() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("players.json");
    let mut run = first_match(&file, [true, false]);
    run.tap(KeyCode::Escape);
    assert!(!run.game().wardrobe.is_open());
    assert_eq!(run.game().matches, 0);
    assert!(!file.exists());

    run.context(|game, ctx| game.ask(ctx));
    run.step(0.016, &[]);
    assert_eq!(go_on(&mut run), 3, "one press for each of letters, color and look");
    assert_eq!(run.game().matches, 1);
    assert_eq!(labels(&mut run)[0], "P1");
    assert!(file.exists());
}

#[test]
fn back_goes_one_screen_back_and_out_from_the_first() {
    let directory = tempfile::tempdir().unwrap();
    let mut run = first_match(&directory.path().join("players.json"), [true, false]);
    run.tap(KeyCode::Enter);
    run.tap(KeyCode::Enter);
    assert_eq!(step(&run), Step::Look);
    run.tap(KeyCode::Escape);
    assert_eq!(step(&run), Step::Color);
    pick(&mut run, Control::Back);
    assert_eq!(step(&run), Step::Letters);
    run.tap(KeyCode::Escape);
    assert!(!run.game().wardrobe.is_open());
}

#[test]
fn a_controller_alone_spells_and_gets_through_it() {
    let directory = tempfile::tempdir().unwrap();
    let mut run = first_match(&directory.path().join("players.json"), [true, false]);
    assert!(!run.game().wardrobe.menu.controls().contains(&Control::Letter('B')), "a keyboard types");
    let press = |run: &mut GameHarness<Host>, button| {
        run.step(0.016, &[InputEvent::GamepadButtonPressed(0, button)]);
        run.step(0.016, &[InputEvent::GamepadButtonReleased(0, button)]);
    };
    // The first press only says that a controller is in use.
    press(&mut run, GamepadButton::DPadUp);
    run.context(|game, _| game.wardrobe.menu.creator.focus = Control::Letter('A'));
    press(&mut run, GamepadButton::A);
    press(&mut run, GamepadButton::DPadRight);
    press(&mut run, GamepadButton::A);
    press(&mut run, GamepadButton::DPadRight);
    press(&mut run, GamepadButton::A);
    assert_eq!(run.game().wardrobe.menu.seat_label(), "ABC");
    press(&mut run, GamepadButton::A);
    assert_eq!(run.game().wardrobe.menu.seat_label(), "ABC", "a fourth letter does not fit");
    run.context(|game, _| game.wardrobe.menu.creator.focus = Control::Erase);
    press(&mut run, GamepadButton::A);
    assert_eq!(run.game().wardrobe.menu.seat_label(), "AB");
    for _ in 0..3 {
        press(&mut run, GamepadButton::Start);
    }
    assert_eq!(run.game().matches, 1);
    assert_eq!(labels(&mut run)[0], "AB");
}

#[test]
fn letters_erased_again_leave_the_code_they_were_given() {
    let directory = tempfile::tempdir().unwrap();
    let mut run = first_match(&directory.path().join("players.json"), [true, false]);
    let label = |run: &GameHarness<Host>| run.game().wardrobe.menu.seat_label();
    assert!(run.draws_text("Type here") && label(&run) == "P1");
    type_letters(&mut run, "e m");
    assert_eq!(label(&run), "EM");
    run.tap(KeyCode::Backspace);
    assert_eq!(label(&run), "E");
    run.tap(KeyCode::Backspace);
    run.tap(KeyCode::Backspace);
    assert_eq!(label(&run), "P1");
    for refused in ["toolong", "?!", "\u{3b1}"] {
        type_letters(&mut run, refused);
        assert_eq!(label(&run), "P1", "{refused}");
        assert!(run.game().wardrobe.menu.error.is_some());
    }
}

#[test]
fn an_earlier_saved_player_keeps_their_look_and_is_given_a_code() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("players.json");
    let old = r#"{"version":1,"next_id":3,"profiles":[
        {"id":1,"name":"Rye","outfit":{"base":"pear","accessory":null}},
        {"id":2,"name":"Jam","outfit":{"base":"egg","accessory":null}}],"seats":[1,null]}"#;
    std::fs::write(&file, old).unwrap();
    let mut run = first_match(&file, [true, false]);
    assert_eq!(step(&run), Step::Letters, "it opens on the first thing missing");
    go_on(&mut run);
    let players = run.game().wardrobe.menu.players();
    let rye = players.selected(Seat::One).unwrap();
    assert_eq!((rye.name(), rye.outfit().base.as_str()), ("Rye", "pear"));
    assert_eq!(rye.code().unwrap().as_str(), "R");
    assert_eq!(players.profiles().len(), 2);
    assert!(players.profiles()[1].code().is_none());
}

#[test]
fn a_new_player_can_be_a_saved_one_without_leaving_a_spare() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("players.json");
    let old = r#"{"version":1,"next_id":2,"profiles":[
        {"id":1,"name":"Rye","outfit":{"base":"pear","accessory":null}}],"seats":[null,null]}"#;
    std::fs::write(&file, old).unwrap();
    let mut run = first_match(&file, [true, false]);
    assert_eq!(step(&run), Step::Who, "somebody is known here, so it asks who this is");
    for (choice, expected) in [(0, "Rye"), (1, "Player 1"), (0, "Rye")] {
        pick(&mut run, Control::Choice(choice));
        let menu = &run.game().wardrobe.menu;
        let draft = menu.draft.as_ref().unwrap();
        assert_eq!(draft.selected(Seat::One).unwrap().name(), expected);
        assert_eq!(draft.profiles().len(), if expected == "Rye" { 1 } else { 2 });
    }
    pick(&mut run, Control::Next);
    go_on(&mut run);
    assert_eq!(run.game().wardrobe.menu.players().profiles().len(), 1);
}

#[test]
fn a_full_roster_offers_its_players_instead_of_a_new_one() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("players.json");
    let mut roster = Roster::at(&file);
    let mut draft = roster.players().clone();
    for _ in 0..crate::players::PROFILE_LIMIT {
        draft.create("Rye", Outfit::new(EGG.id, None)).unwrap();
    }
    roster.apply(&draft).unwrap();
    drop(roster);
    let mut run = first_match(&file, [true, false]);
    let last = crate::players::PROFILE_LIMIT - 1;
    let controls = run.game().wardrobe.menu.controls();
    assert!(controls.contains(&Control::Choice(last)) && !controls.contains(&Control::Choice(last + 1)));
    pick(&mut run, Control::Choice(last));
    let menu = &run.game().wardrobe.menu;
    assert_eq!(menu.error, None);
    let draft = menu.draft.as_ref().unwrap();
    assert_eq!(draft.selected(Seat::One).unwrap().id(), draft.profiles()[last].id());
    pick(&mut run, Control::Next);
    go_on(&mut run);
    assert_eq!(run.game().matches, 1);
}

#[test]
fn two_players_are_asked_in_turn_and_cannot_share_a_code_or_color() {
    let directory = tempfile::tempdir().unwrap();
    let mut run = first_match(&directory.path().join("players.json"), [true, true]);
    go_on(&mut run);
    assert_eq!(run.game().matches, 0, "the second player is still to come");
    assert_eq!(run.game().wardrobe.menu.seat, Seat::Two);
    pick(&mut run, Control::Tab(Step::Color));
    let controls = run.game().wardrobe.menu.controls();
    assert!(!controls.contains(&Control::Choice(0)), "green is taken");
    assert!(controls.contains(&Control::Choice(7)));
    pick(&mut run, Control::Tab(Step::Letters));
    type_letters(&mut run, "p1");
    pick(&mut run, Control::Field);
    go_on(&mut run);
    assert_eq!(run.game().matches, 0);
    assert_eq!(step(&run), Step::Letters);
    assert!(run.draws_text("Someone has these letters. Pick others."));
    type_letters(&mut run, "p1x");
    go_on(&mut run);
    assert_eq!(run.game().matches, 1);
    assert_eq!(labels(&mut run), ["P1", "P1X"]);
}

#[test]
fn nobody_here_can_take_the_letters_of_a_guest() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("players.json");
    let mut run = first_match(&file, [true, false]);
    go_on(&mut run);
    let saved = || std::fs::read_to_string(&file).unwrap();
    run.step(0.016, &[InputEvent::RemoteSeatsChanged { seat_mask: 0b1000 }]);
    run.context(|game, ctx| {
        let guest = PlayerIdentity { code: PlayerCode::parse("jo"), ..Default::default() };
        ctx.identities.set_guest(PlayerId(3), guest);
        assert!(game.wardrobe.open(ctx, Entry::Pause([true, false])));
    });
    run.step(0.016, &[]);
    type_letters(&mut run, "jo");
    pick(&mut run, Control::Close);
    assert!(run.game().wardrobe.is_open());
    assert!(run.draws_text("Someone has these letters. Pick others."));
    assert!(!saved().contains("JO"));
    type_letters(&mut run, "joe");
    pick(&mut run, Control::Close);
    assert!(!run.game().wardrobe.is_open());
    assert!(saved().contains("JOE"));
}

#[test]
fn a_code_changed_from_pause_shows_from_the_next_match() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("players.json");
    let mut run = first_match(&file, [true, false]);
    go_on(&mut run);
    run.context(|game, ctx| assert!(game.wardrobe.open(ctx, Entry::Pause([true, false]))));
    run.step(0.016, &[]);
    type_letters(&mut run, "p1z");
    pick(&mut run, Control::Close);
    assert!(!run.game().wardrobe.is_open(), "leaving keeps what was changed");
    assert_eq!(labels(&mut run)[0], "P1");
    assert!(std::fs::read_to_string(&file).unwrap().contains("P1Z"));
    run.context(|game, ctx| game.begin(ctx));
    assert_eq!(labels(&mut run)[0], "P1Z");
}

#[test]
fn both_players_can_be_changed_in_one_visit() {
    let directory = tempfile::tempdir().unwrap();
    let mut run = first_match(&directory.path().join("players.json"), [true, true]);
    go_on(&mut run);
    go_on(&mut run);
    run.context(|game, ctx| assert!(game.wardrobe.open(ctx, Entry::Pause([true, true]))));
    run.step(0.016, &[]);
    for (seat, letters) in [(Seat::One, "AA"), (Seat::Two, "BB")] {
        pick(&mut run, Control::Seat(seat));
        type_letters(&mut run, letters);
    }
    pick(&mut run, Control::Close);
    run.context(|game, ctx| game.begin(ctx));
    assert_eq!(labels(&mut run), ["AA", "BB"]);
}

#[test]
fn only_looking_at_a_profile_saves_nothing() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("players.json");
    let mut run = launch(Roster::at(&file), [true, false]);
    run.context(|game, ctx| assert!(game.wardrobe.open(ctx, Entry::Title)));
    run.step(0.016, &[]);
    run.tap(KeyCode::Enter);
    pick(&mut run, Control::Close);
    assert!(!run.game().wardrobe.is_open());
    assert!(!file.exists());
}

#[test]
fn a_player_can_be_deleted_from_the_title_and_nobody_else_goes() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("players.json");
    let old = r#"{"version":1,"next_id":3,"profiles":[
        {"id":1,"name":"Rye","outfit":{"base":"pear","accessory":null}},
        {"id":2,"name":"Jam","outfit":{"base":"egg","accessory":null}}],"seats":[1,null]}"#;
    std::fs::write(&file, old).unwrap();
    let mut run = launch(Roster::at(&file), [true, false]);
    run.context(|game, ctx| assert!(game.wardrobe.open(ctx, Entry::Title)));
    run.step(0.016, &[]);
    pick(&mut run, Control::Tab(Step::Who));
    pick(&mut run, Control::Delete);
    choose(&mut run, "Confirm");
    // Nobody takes the empty place unless somebody asks.
    pick(&mut run, Control::Close);
    let players = run.game().wardrobe.menu.players();
    assert_eq!(players.profiles().iter().map(|player| player.name()).collect::<Vec<_>>(), ["Jam"]);
    assert!(players.selected(Seat::One).is_none());
}

#[test]
fn looking_at_both_players_changes_neither() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("players.json");
    let old = r#"{"version":1,"next_id":3,"profiles":[
        {"id":1,"name":"Rye","outfit":{"base":"pear","accessory":null}},
        {"id":2,"name":"Jam","outfit":{"base":"egg","accessory":null}}],"seats":[1,2]}"#;
    std::fs::write(&file, old).unwrap();
    let mut run = launch(Roster::at(&file), [true, true]);
    run.context(|game, ctx| assert!(game.wardrobe.open(ctx, Entry::Title)));
    run.step(0.016, &[]);
    pick(&mut run, Control::Seat(Seat::Two));
    pick(&mut run, Control::Seat(Seat::One));
    pick(&mut run, Control::Seat(Seat::Two));
    pick(&mut run, Control::Close);
    assert!(!run.game().wardrobe.is_open());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), old);
}

#[test]
fn a_damaged_save_is_spoken_of_before_the_screens_open() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("players.json");
    std::fs::write(&file, "not a roster").unwrap();
    let mut run = launch(Roster::at(&file), [true, false]);
    run.context(|game, ctx| assert!(game.wardrobe.open(ctx, Entry::Title)));
    run.step(0.016, &[]);
    assert!(run.draws_text("Session only. Damaged save preserved."));
    // Thinking better of mending it leads back to the same choices.
    let mend = run.game().wardrobe.menu.rows().iter().position(|row| *row == Row::Recover).unwrap();
    run.game_mut().wardrobe.menu.focus = mend;
    run.tap(KeyCode::Enter);
    choose(&mut run, "Cancel");
    assert!(run.draws_text("Session only. Damaged save preserved."));
    choose(&mut run, "Continue");
    assert!(run.game().wardrobe.menu.is_creating());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "not a roster");
}

#[test]
fn a_save_that_fails_offers_another_try_and_still_lets_them_play() {
    let directory = tempfile::tempdir().unwrap();
    let folder = directory.path().join("gone");
    let mut run = first_match(&folder.join("players.json"), [true, false]);
    std::fs::write(&folder, "a file where the folder should be").unwrap();
    go_on(&mut run);
    assert_eq!(run.game().matches, 0);
    assert!(run.game().wardrobe.is_open());
    run.tap(KeyCode::Escape);
    assert!(!run.game().wardrobe.is_open());
    assert_eq!(
        run.game().matches,
        0,
        "backing out of the warning starts nothing"
    );

    std::fs::remove_file(&folder).unwrap();
    let mut run = first_match(&folder.join("players.json"), [true, false]);
    std::fs::write(&folder, "in the way again").unwrap();
    go_on(&mut run);
    choose(&mut run, "Continue");
    assert_eq!(run.game().matches, 1);
    assert_eq!(labels(&mut run)[0], "P1");
}

#[test]
fn nobody_is_asked_when_players_are_not_kept() {
    let mut run = launch(Roster::default(), [true, true]);
    run.context(|game, ctx| game.ask(ctx));
    assert_eq!(run.game().matches, 1);
    assert!(!run.game().wardrobe.is_open());
}

#[test]
fn looking_at_a_saved_player_gives_them_nothing() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("players.json");
    let old = r#"{"version":1,"next_id":3,"profiles":[
        {"id":1,"name":"Rye","outfit":{"base":"pear","accessory":null}},
        {"id":2,"name":"Jam","outfit":{"base":"egg","accessory":null}}],"seats":[1,null]}"#;
    std::fs::write(&file, old).unwrap();
    let mut run = first_match(&file, [true, false]);
    pick(&mut run, Control::Tab(Step::Who));
    pick(&mut run, Control::Choice(1));
    assert_eq!(run.game().wardrobe.menu.seat_label(), "J");
    pick(&mut run, Control::Choice(0));
    pick(&mut run, Control::Next);
    go_on(&mut run);
    let players = run.game().wardrobe.menu.players();
    assert_eq!(players.selected(Seat::One).unwrap().name(), "Rye");
    assert_eq!(players.profiles()[1].code(), None);
    assert_eq!(players.profiles()[1].color(), None);
}

#[test]
fn two_players_can_trade_their_colors() {
    use PlayerColor::{Gold, Green};
    let directory = tempfile::tempdir().unwrap();
    let mut run = first_match(&directory.path().join("players.json"), [true, true]);
    go_on(&mut run);
    go_on(&mut run);
    let colors = |run: &mut GameHarness<Host>| {
        run.context(|_, ctx| [PlayerId::P1, PlayerId::P2].map(|seat| ctx.identities.color(seat)))
    };
    assert_eq!(colors(&mut run), [Green, Gold]);
    let menu = &mut run.game_mut().wardrobe.menu;
    let mut draft = menu.players().clone();
    for (seat, color) in [(Seat::One, Gold), (Seat::Two, Green)] {
        let id = draft.selected(seat).unwrap().id();
        draft.set_color(id, color).unwrap();
    }
    menu.roster.apply(&draft).unwrap();
    run.context(|game, ctx| game.begin(ctx));
    assert_eq!(colors(&mut run), [Gold, Green]);
}

#[test]
fn saved_players_of_one_name_can_be_told_apart() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("players.json");
    let old = r#"{"version":1,"next_id":3,"profiles":[
        {"id":1,"name":"Rye","outfit":{"base":"egg","accessory":null}},
        {"id":2,"name":"Rye","outfit":{"base":"egg","accessory":null}}],"seats":[1,null]}"#;
    std::fs::write(&file, old).unwrap();
    let mut run = launch(Roster::at(&file), [true, false]);
    run.context(|game, ctx| assert!(game.wardrobe.open(ctx, Entry::Title)));
    run.step(0.016, &[]);
    pick(&mut run, Control::Tab(Step::Who));
    let names = run.context(|game, ctx| [0, 1].map(|choice| game.wardrobe.menu.choice_name(choice, ctx.strings)));
    assert_eq!(names, ["Rye (1)", "Rye (2)"]);
    assert!(run.draws_text("Rye (1)") && run.draws_text("Rye (2)"), "on the cards too");
}

#[test]
fn asking_again_while_the_screen_is_open_starts_nothing() {
    let directory = tempfile::tempdir().unwrap();
    let mut run = first_match(&directory.path().join("players.json"), [true, false]);
    for _ in 0..3 {
        run.context(|game, ctx| game.ask(ctx));
        run.step(0.016, &[]);
    }
    assert!(run.game().wardrobe.is_open());
    assert_eq!(run.game().matches, 0);
}

#[test]
fn nobody_is_asked_over_a_save_that_cannot_be_written() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("players.json");
    for text in ["not a roster", r#"{"version":2}"#] {
        std::fs::write(&file, text).unwrap();
        let run = first_match(&file, [true, false]);
        assert_eq!(run.game().matches, 1);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    }
}

#[test]
fn an_unknown_code_or_color_is_asked_for_again_and_costs_nobody_their_player() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("players.json");
    let text = r#"{"version":1,"next_id":2,"profiles":[{"id":1,"name":"Rye",
        "outfit":{"base":"pear","accessory":null},"code":"TOOLONG","color":"beige"}],"seats":[1,null]}"#;
    std::fs::write(&file, text).unwrap();
    let mut run = first_match(&file, [true, false]);
    assert_eq!(run.game().wardrobe.menu.seat_label(), "R");
    go_on(&mut run);
    let players = run.game().wardrobe.menu.players();
    assert_eq!(players.selected(Seat::One).unwrap().name(), "Rye");
}

#[test]
fn only_what_is_drawn_above_a_phones_keyboard_can_be_reached() {
    let directory = tempfile::tempdir().unwrap();
    let mut run = first_match(&directory.path().join("players.json"), [true, false]);
    run.game_mut().wardrobe.menu.set_in_view(0., 0.3);
    for expected in [Control::Next, Control::Field, Control::Next] {
        run.tap(KeyCode::Tab);
        assert_eq!(run.game().wardrobe.menu.creator.focus, expected);
    }
}
