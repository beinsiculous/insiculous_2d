//! The same screen when the players are the website's profiles.
use super::*;
use crate::players::SiteProfiles;
use serde_json::{json, Value};
use std::{cell::RefCell, rc::Rc};

/// Stands in for the page: keeps every request, and answers each with whatever was queued.
#[derive(Clone, Default)]
struct Page {
    requests: Rc<RefCell<Vec<Value>>>,
    answers: Rc<RefCell<Vec<Answer>>>,
    /// Where each answer goes, for a page that takes its time.
    replies: Rc<RefCell<Vec<Reply>>>,
}

type Answer = Result<String, String>;
type Reply = Rc<RefCell<Option<Answer>>>;

impl Page {
    fn answering(answers: &[Result<&str, &str>]) -> Self {
        let page = Self::default();
        *page.answers.borrow_mut() = answers
            .iter()
            .rev()
            .map(|answer| answer.map(str::to_owned).map_err(str::to_owned))
            .collect();
        page
    }

    fn open(&self, profiles: Value, active: &str, earlier: Roster) -> Roster {
        let document = json!({"version": 1, "active": active, "profiles": profiles});
        let page = self.clone();
        Roster::at_site(
            &SiteProfiles::parse(&document.to_string(), "kitchen"),
            Rc::new(move |request| {
                page.requests
                    .borrow_mut()
                    .push(serde_json::from_str(&request).unwrap());
                let reply = Rc::new(RefCell::new(page.answers.borrow_mut().pop()));
                page.replies.borrow_mut().push(reply.clone());
                reply
            }),
            earlier.players().clone(),
        )
    }

    fn answer_all(&self) {
        for (index, reply) in self.replies.borrow().iter().enumerate() {
            *reply.borrow_mut() = Some(Ok(format!("profile-{index}")));
        }
    }

    fn requests(&self) -> Vec<Value> {
        self.requests.borrow().clone()
    }
}

fn complete(id: &str, code: &str, color: &str) -> Value {
    json!({"id": id, "code": code, "color": color,
        "looks": {"kitchen": {"base": "pear", "accessory": null}}})
}

fn first_site_match(roster: Roster, humans: [bool; 2]) -> GameHarness<Host> {
    let mut run = launch(roster, humans);
    run.context(|game, ctx| game.ask(ctx));
    run.step(0.016, &[]);
    run
}

#[test]
fn a_profile_the_site_already_dressed_plays_at_once() {
    let page = Page::default();
    let profiles = json!([complete("brave-little-toaster", "EM", "sky")]);
    let roster = page.open(profiles, "brave-little-toaster", Roster::default());
    let mut run = first_site_match(roster, [true, false]);
    assert_eq!(run.game().matches, 1);
    assert_eq!(labels(&mut run)[0], "EM");
    assert!(page.requests().is_empty());
    let menu = &run.game().wardrobe.menu;
    assert_eq!(
        menu.hud_label(Some(Seat::One)),
        None,
        "a profile's name stays off the picture"
    );
}

#[test]
fn a_profile_new_to_this_game_chooses_only_a_look() {
    let page = Page::answering(&[Ok("brave-little-toaster")]);
    let profiles = json!([{"id": "brave-little-toaster", "code": "EM", "color": "sky"}]);
    let roster = page.open(profiles, "brave-little-toaster", Roster::default());
    let mut run = first_site_match(roster, [true, false]);
    assert_eq!(run.game().matches, 0);
    assert!(!run.draws_text("Some outfits are unavailable."));
    assert_eq!(step(&run), Step::Look);
    pick(&mut run, Control::Choice(1));
    pick(&mut run, Control::Next);
    go_on(&mut run);
    assert_eq!(run.game().matches, 1);
    let look = json!({"base": "pear", "accessory": null});
    assert_eq!(
        page.requests(),
        [json!({"profile": "brave-little-toaster", "look": look})]
    );
}

#[test]
fn a_new_player_is_saved_under_the_name_the_page_gives_them() {
    let page = Page::answering(&[Ok("quiet-green-kettle"), Ok("quiet-green-kettle")]);
    let mut run = first_site_match(page.open(json!([]), "", Roster::default()), [true, false]);
    go_on(&mut run);
    assert_eq!(run.game().matches, 1);
    let request = &page.requests()[0];
    assert_eq!(request["profile"], Value::Null);
    assert_eq!(request["look"]["base"], "egg");
    assert!(request["code"].is_string() && request["color"].is_string());

    let menu = &mut run.game_mut().wardrobe.menu;
    let mut draft = menu.players().clone();
    let id = draft.selected(Seat::One).unwrap().id();
    draft.set_color(id, PlayerColor::Gold).unwrap();
    menu.roster.apply(&draft).unwrap();
    assert_eq!(
        page.requests()[1],
        json!({"profile": "quiet-green-kettle", "color": "gold"})
    );
}

#[test]
fn a_save_the_page_refuses_is_sent_again_only_when_asked() {
    let page = Page::answering(&[Err("storage is full"), Ok("quiet-green-kettle")]);
    let mut run = first_site_match(page.open(json!([]), "", Roster::default()), [true, false]);
    go_on(&mut run);
    assert_eq!(run.game().matches, 0);
    for _ in 0..5 {
        run.step(0.016, &[]);
    }
    assert_eq!(page.requests().len(), 1);
    choose(&mut run, "Retry save");
    assert_eq!(page.requests().len(), 2);
    assert_eq!(page.requests()[0], page.requests()[1]);
}

#[test]
fn a_page_that_has_not_answered_holds_the_match() {
    let page = Page::default();
    let mut run = first_site_match(page.open(json!([]), "", Roster::default()), [true, false]);
    go_on(&mut run);
    for _ in 0..5 {
        run.step(0.016, &[]);
    }
    assert_eq!(run.game().matches, 0);
    assert_eq!(page.requests().len(), 1);
}

#[test]
fn a_second_player_is_offered_the_other_profiles_and_never_the_first_ones() {
    let page = Page::default();
    let profiles = json!([
        complete("brave-little-toaster", "EM", "sky"),
        complete("loud-red-pan", "LR", "gold")
    ]);
    let roster = page.open(profiles, "brave-little-toaster", Roster::default());
    let mut run = first_site_match(roster, [true, true]);
    assert_eq!(run.game().matches, 0, "the site never says who is second");
    let menu = &run.game().wardrobe.menu;
    let draft = menu.draft.as_ref().unwrap();
    assert_eq!(draft.selected(Seat::Two).unwrap().name(), "loud-red-pan");
    go_on(&mut run);
    assert_eq!(run.game().matches, 1);
    assert_eq!(labels(&mut run), ["EM", "LR"]);
    assert!(
        page.requests().is_empty(),
        "choosing someone changes nothing of theirs"
    );
}

#[test]
fn a_look_from_before_profiles_can_be_worn_and_its_file_is_left_alone() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("players.json");
    let old = r#"{"version":1,"next_id":2,"profiles":[
        {"id":1,"name":"Rye","outfit":{"base":"pear","accessory":"hat"}}],"seats":[null,null]}"#;
    std::fs::write(&file, old).unwrap();
    let page = Page::answering(&[Ok("quiet-green-kettle")]);
    let roster = page.open(json!([]), "", Roster::at(&file));
    let mut run = launch_with(roster, [true, false], &[HAT], GearRules::default());
    run.context(|game, ctx| game.ask(ctx));
    run.step(0.016, &[]);
    pick(&mut run, Control::Tab(Step::Look));
    let last = run.game().wardrobe.menu.controls().iter().filter(|control| matches!(control, Control::Choice(_))).count() - 1;
    let name = run.context(|game, ctx| game.wardrobe.menu.choice_name(last, ctx.strings));
    assert_eq!(name, "Rye");
    pick(&mut run, Control::Choice(last));
    pick(&mut run, Control::Next);
    go_on(&mut run);
    assert_eq!(page.requests()[0]["look"], json!({"base": "pear", "accessory": "hat"}));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), old);
}

#[test]
fn a_refused_save_waits_for_a_retry_even_when_something_else_changes() {
    let page = Page::answering(&[Err("storage is full")]);
    let mut run = first_site_match(page.open(json!([]), "", Roster::default()), [true, false]);
    go_on(&mut run);
    choose(&mut run, "Continue");
    assert_eq!(run.game().matches, 1);
    let menu = &mut run.game_mut().wardrobe.menu;
    let mut draft = menu.players().clone();
    let id = draft.selected(Seat::One).unwrap().id();
    draft.set_color(id, PlayerColor::Gold).unwrap();
    menu.roster.apply(&draft).unwrap();
    assert_eq!(page.requests().len(), 1);
    menu.roster.retry();
    assert_eq!(page.requests()[1]["color"], "gold");
}

#[test]
fn a_seat_taken_by_a_phone_during_a_save_starts_nothing() {
    let page = Page::default();
    let mut run = first_site_match(page.open(json!([]), "", Roster::default()), [true, true]);
    go_on(&mut run);
    go_on(&mut run);
    assert_eq!(page.requests().len(), 2);
    run.step(0.016, &[InputEvent::RemoteSeatsChanged { seat_mask: 0b10 }]);
    assert!(run.game().wardrobe.is_open());
    page.answer_all();
    run.step(0.016, &[]);
    assert!(!run.game().wardrobe.is_open());
    assert_eq!(run.game().matches, 0);
}

#[test]
fn an_answer_that_names_someone_else_is_a_failed_save() {
    let page = Page::answering(&[Ok("loud-red-pan")]);
    let profiles = json!([{"id": "brave-little-toaster"}, complete("loud-red-pan", "LR", "gold")]);
    let roster = page.open(profiles, "brave-little-toaster", Roster::default());
    let mut run = first_site_match(roster, [true, false]);
    go_on(&mut run);
    assert_eq!(run.game().matches, 0);
    let players = run.game().wardrobe.menu.players();
    assert_eq!(players.profiles()[0].name(), "brave-little-toaster");
}

#[test]
fn a_new_profile_starts_in_what_its_seat_last_wore_here() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("players.json");
    let old = r#"{"version":1,"next_id":2,"profiles":[
        {"id":1,"name":"Rye","outfit":{"base":"pear","accessory":null}}],"seats":[1,null]}"#;
    std::fs::write(&file, old).unwrap();
    let page = Page::answering(&[Ok("quiet-green-kettle")]);
    let roster = page.open(json!([]), "", Roster::at(&file));
    let mut run = first_site_match(roster, [true, false]);
    go_on(&mut run);
    assert_eq!(page.requests()[0]["look"]["base"], "pear");
}
