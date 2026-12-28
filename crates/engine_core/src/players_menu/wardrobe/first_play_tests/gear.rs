//! Gear worn in several places at once.
use super::*;

#[test]
fn gear_from_two_places_is_worn_and_saved_together() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("players.json");
    // Saved when a player wore one thing at a time.
    let old = r#"{"version":1,"next_id":2,"profiles":[
        {"id":1,"name":"Rye","outfit":{"base":"pear","accessory":"hat"}}],"seats":[1,null]}"#;
    std::fs::write(&file, old).unwrap();
    let open = || {
        let mut run = launch_with(Roster::at(&file), [true, false], &[BOW, HAT], GearRules { slots: &SLOTS, clashes: &[] });
        run.context(|game, ctx| assert!(game.wardrobe.open(ctx, Entry::Title)));
        run.step(0.016, &[]);
        run
    };
    let mut run = open();
    pick(&mut run, Control::Tab(Step::Gear(1)));
    assert!(run.game().wardrobe.menu.is_chosen(1), "the hat is still worn, on the head");
    pick(&mut run, Control::Tab(Step::Gear(0)));
    assert!(run.game().wardrobe.menu.is_chosen(0));
    pick(&mut run, Control::Choice(1));
    pick(&mut run, Control::Close);
    let worn = |run: &GameHarness<Host>| {
        let outfit = run.game().wardrobe.menu.players().selected(Seat::One).unwrap().outfit().clone();
        (outfit.accessory, outfit.neck, outfit.head)
    };
    assert_eq!(worn(&run), (None, Some("bow".to_owned()), Some("hat".to_owned())));
    drop(run);

    let mut again = open();
    pick(&mut again, Control::Tab(Step::Gear(1)));
    pick(&mut again, Control::Choice(0));
    pick(&mut again, Control::Close);
    assert_eq!(worn(&again), (None, Some("bow".to_owned()), None));
}

#[test]
fn a_pair_without_art_costs_only_that_pair() {
    const CAPE: Choice = Choice::new("cape", "gear.cape", "Cape");
    const THREE: [Slot; 3] = [
        SLOTS[0],
        SLOTS[1],
        Slot { worn_on: GearSlot::Body, name: Choice::new("body", "slot.body", "Coats"), gear: &["cape"] },
    ];
    let offered = |slots, without: &[&str]| {
        let base = Base { choice: PEAR, gear: vec![BOW, HAT, CAPE] };
        let rules = GearRules { slots, clashes: &[] };
        let wardrobe = Wardrobe::load_with_rules(Roster::default(), [base], &[IDLE], rules, |look| {
            let mut pieces: Vec<_> = look.pieces().collect();
            pieces.sort_unstable();
            (pieces != without).then_some(())
        });
        wardrobe.map(|wardrobe| wardrobe.menu.catalog)
    };
    let count = |slots, without: &[&str]| offered(slots, without).map(|catalog| catalog.outfits().len());
    assert_eq!(count(&THREE, &["none"]), Some(8));
    assert_eq!(count(&THREE, &["bow", "hat"]), Some(7), "all three together still load");
    let catalog = offered(&THREE, &["cape", "hat"]).unwrap();
    let in_all = catalog.outfits().iter().find(|outfit| outfit.pieces().count() == 3).unwrap();
    let in_two = catalog.with_piece(in_all, Some(GearSlot::Neck), None);
    assert_eq!(in_two.pieces().count(), 1, "the cape and the hat have no art together");
    let hat_and_bow = catalog.with_piece(in_all, Some(GearSlot::Body), None);
    assert_eq!(catalog.with_piece(&hat_and_bow, Some(GearSlot::Body), Some("cape")), *in_all, "nothing worn is lost on the way");
    assert_eq!(count(&THREE, &["hat"]), Some(4), "nothing goes with a piece that has no art");
    const SAME_PLACE: [Slot; 2] = [SLOTS[0], Slot { gear: &["hat", "cape"], ..SLOTS[0] }];
    assert_eq!(count(&SAME_PLACE, &[]), None);
}
