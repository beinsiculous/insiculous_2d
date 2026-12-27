//! The screen a player meets before their first match, driven as they would drive it.
use super::super::{Base, Choice};
use super::*;
use crate::{game::Game, game_config::GameConfig, players::PlayerColor, test_support::GameHarness};
use input::{prelude::KeyCode, GamepadButton, InputEvent, PlayerId};
use std::path::Path;

mod site;

const EGG: Choice = Choice::new("egg", "look.egg", "Egg");
const PEAR: Choice = Choice::new("pear", "look.pear", "Pear");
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
    let bases = [EGG, PEAR].map(|choice| Base {
        choice,
        gear: vec![],
    });
    let wardrobe = Wardrobe::load(roster, bases, &[IDLE], |_| Some(()))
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

/// Reach the row that reads `label` with the keyboard alone.
fn walk_to(run: &mut GameHarness<Host>, label: &str) {
    for _ in 0..12 {
        if run.draws_text(&format!(">  {label}")) || run.draws_text(&format!("<  {label}  >")) {
            return;
        }
        run.tap(KeyCode::ArrowDown);
    }
    panic!("no row reads {label}");
}

fn choose(run: &mut GameHarness<Host>, label: &str) {
    walk_to(run, label);
    run.tap(KeyCode::Enter);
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
    assert!(run.draws_text("Make your player"));
    assert_eq!(run.game().matches, 0);

    choose(&mut run, "Code   P1");
    run.tap(KeyCode::Backspace);
    run.tap(KeyCode::Backspace);
    run.context(|game, _| game.wardrobe.menu.append("jb"));
    run.tap(KeyCode::Enter);
    walk_to(&mut run, "Color   Green");
    run.tap(KeyCode::ArrowRight);
    walk_to(&mut run, "Look   Egg");
    run.tap(KeyCode::ArrowRight);
    choose(&mut run, "Play");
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
fn play_alone_fills_everything_in_and_cancelling_leaves_nothing_behind() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("players.json");
    let mut run = first_match(&file, [true, false]);
    run.tap(KeyCode::Escape);
    assert!(!run.game().wardrobe.is_open());
    assert_eq!(run.game().matches, 0);
    assert!(!file.exists());

    run.context(|game, ctx| game.ask(ctx));
    run.step(0.016, &[]);
    choose(&mut run, "Play");
    assert_eq!(run.game().matches, 1);
    assert_eq!(labels(&mut run)[0], "P1");
    assert!(file.exists());
}

#[test]
fn a_controller_alone_gets_through_it() {
    let directory = tempfile::tempdir().unwrap();
    let mut run = first_match(&directory.path().join("players.json"), [true, false]);
    let mut press = |button| {
        run.step(0.016, &[InputEvent::GamepadButtonPressed(0, button)]);
        run.step(0.016, &[InputEvent::GamepadButtonReleased(0, button)]);
    };
    press(GamepadButton::DPadUp);
    press(GamepadButton::DPadUp);
    press(GamepadButton::A);
    assert_eq!(run.game().matches, 1);
}

#[test]
fn a_new_name_brings_its_own_code_until_the_player_writes_one() {
    let directory = tempfile::tempdir().unwrap();
    let mut run = first_match(&directory.path().join("players.json"), [true, false]);
    let rename = |run: &mut GameHarness<Host>, old: &str, new: &str| {
        choose(run, &format!("Name   {old}"));
        for _ in 0..old.len() {
            run.tap(KeyCode::Backspace);
        }
        run.context(|game, _| game.wardrobe.menu.append(new));
        run.tap(KeyCode::Enter);
    };
    rename(&mut run, "Player 1", "Jelly Bean");
    choose(&mut run, "Code   JB");
    run.tap(KeyCode::Backspace);
    run.tap(KeyCode::Enter);
    rename(&mut run, "Jelly Bean", "Rye");
    walk_to(&mut run, "Code   J");
}

#[test]
fn an_earlier_saved_player_is_asked_only_for_a_code_and_a_color() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("players.json");
    let old = r#"{"version":1,"next_id":3,"profiles":[
        {"id":1,"name":"Rye","outfit":{"base":"pear","accessory":null}},
        {"id":2,"name":"Jam","outfit":{"base":"egg","accessory":null}}],"seats":[1,null]}"#;
    std::fs::write(&file, old).unwrap();
    let mut run = first_match(&file, [true, false]);
    let rows = run.game().wardrobe.menu.rows();
    use super::super::Row;
    assert_eq!(
        rows,
        [Row::Profile, Row::Code, Row::Color, Row::Play, Row::Cancel]
    );
    choose(&mut run, "Play");
    let players = run.game().wardrobe.menu.players();
    let rye = players.selected(Seat::One).unwrap();
    assert_eq!((rye.name(), rye.outfit().base.as_str()), ("Rye", "pear"));
    assert_eq!(rye.code().unwrap().as_str(), "R");
    assert_eq!(players.profiles().len(), 2);
    assert!(players.profiles()[1].code().is_none());
}

#[test]
fn a_new_player_can_step_to_a_saved_one_without_leaving_a_spare() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("players.json");
    let old = r#"{"version":1,"next_id":2,"profiles":[
        {"id":1,"name":"Rye","outfit":{"base":"pear","accessory":null}}],"seats":[null,null]}"#;
    std::fs::write(&file, old).unwrap();
    let mut run = first_match(&file, [true, false]);
    walk_to(&mut run, "Use a saved player");
    for expected in ["Rye", "Player 1", "Rye"] {
        run.tap(KeyCode::ArrowRight);
        let menu = &run.game().wardrobe.menu;
        let draft = menu.draft.as_ref().unwrap();
        assert_eq!(draft.selected(Seat::One).unwrap().name(), expected);
        assert_eq!(
            draft.profiles().len(),
            if expected == "Rye" { 1 } else { 2 }
        );
    }
    choose(&mut run, "Play");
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
    let selected = |run: &GameHarness<Host>| {
        let menu = &run.game().wardrobe.menu;
        assert_eq!(menu.error, None);
        let draft = menu.draft.as_ref().unwrap();
        let id = draft.selected(Seat::One).unwrap().id();
        draft
            .profiles()
            .iter()
            .position(|profile| profile.id() == id)
            .unwrap()
    };
    for (key, expected) in [
        (KeyCode::ArrowLeft, crate::players::PROFILE_LIMIT - 1),
        (KeyCode::ArrowRight, 0),
        (KeyCode::ArrowRight, 1),
    ] {
        run.tap(key);
        assert_eq!(selected(&run), expected);
    }
    choose(&mut run, "Play");
    assert_eq!(run.game().matches, 1);
}

#[test]
fn two_players_are_asked_in_turn_and_cannot_share_a_code_or_color() {
    let directory = tempfile::tempdir().unwrap();
    let mut run = first_match(&directory.path().join("players.json"), [true, true]);
    choose(&mut run, "Play");
    assert_eq!(run.game().matches, 0, "the second player is still to come");
    walk_to(&mut run, "Color   Gold");
    for _ in 0..8 {
        run.tap(KeyCode::ArrowRight);
        assert!(!run.draws_text("<  Color   Green  >"));
    }
    choose(&mut run, "Code   P2");
    run.tap(KeyCode::Backspace);
    run.context(|game, _| game.wardrobe.menu.append("1"));
    run.tap(KeyCode::Enter);
    choose(&mut run, "Play");
    assert_eq!(run.game().matches, 0);
    assert!(run.draws_text("Both players have this code. Change one."));
    run.tap(KeyCode::Enter);
    run.context(|game, _| game.wardrobe.menu.append("X"));
    run.tap(KeyCode::Enter);
    choose(&mut run, "Play");
    assert_eq!(run.game().matches, 1);
    assert_eq!(labels(&mut run), ["P1", "P1X"]);
}

#[test]
fn a_code_changed_from_pause_shows_from_the_next_match() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("players.json");
    let mut run = first_match(&file, [true, false]);
    choose(&mut run, "Play");
    run.context(|game, ctx| assert!(game.wardrobe.open(ctx, Entry::Pause([true, false]))));
    run.step(0.016, &[]);
    choose(&mut run, "Code   P1");
    run.context(|game, _| game.wardrobe.menu.append("Z"));
    run.tap(KeyCode::Enter);
    choose(&mut run, "Apply");
    if run.game().wardrobe.is_open() {
        run.tap(KeyCode::Enter);
    }
    assert!(!run.game().wardrobe.is_open());
    assert_eq!(labels(&mut run)[0], "P1");
    assert!(std::fs::read_to_string(&file).unwrap().contains("P1Z"));
    run.context(|game, ctx| game.begin(ctx));
    assert_eq!(labels(&mut run)[0], "P1Z");
}

#[test]
fn a_save_that_fails_offers_another_try_and_still_lets_them_play() {
    let directory = tempfile::tempdir().unwrap();
    let folder = directory.path().join("gone");
    let mut run = first_match(&folder.join("players.json"), [true, false]);
    std::fs::write(&folder, "a file where the folder should be").unwrap();
    choose(&mut run, "Play");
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
    choose(&mut run, "Play");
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
    run.tap(KeyCode::ArrowRight);
    assert!(run.draws_text("<  J  Jam  >"));
    run.tap(KeyCode::ArrowLeft);
    choose(&mut run, "Play");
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
    choose(&mut run, "Play");
    choose(&mut run, "Play");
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
    assert!(run.draws_text("P1  Rye (1)"));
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
    assert!(run.draws_text("Code   R"));
    choose(&mut run, "Play");
    let players = run.game().wardrobe.menu.players();
    assert_eq!(players.selected(Seat::One).unwrap().name(), "Rye");
}
