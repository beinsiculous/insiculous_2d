use super::{Layout, Row};
use crate::{
    players::{Outfit, SaveStatus, Seat},
    players_menu::{
        tests::{start, Demo},
        Entry,
    },
    test_support::{GameHarness, PhoneScreen},
};

/// Follow the visible buttons like a player whose pad has no Up or Down.
/// Going to another page must never activate the row that gains focus.
fn tap(harness: &mut GameHarness<Demo>, row: Row) {
    for _ in 0..harness.game().0.rows().len() {
        let (point, reached) = harness.context(|game, ctx| {
            ctx.at_menu_scale(|ctx| {
                let menu = &game.0;
                let rows = menu.rows();
                let index = rows.iter().position(|item| *item == row).unwrap();
                let bounds = ctx.game_ui_bounds();
                let layout = Layout::new(bounds, rows.len(), menu.focus);
                let visible = layout.visible().contains(&index);
                let target = if visible {
                    layout.row(index)
                } else {
                    let (button, _, _) = layout
                        .page_buttons()
                        .find(|(_, _, direction)| (*direction < 0.) == (index < layout.first))
                        .unwrap();
                    button
                };
                assert!(target.width >= 24. && target.height >= 24.);
                assert!(bounds.contains(target.position()));
                assert!(bounds.contains(target.position() + target.size()));
                (target.center() * ctx.ui.pixels_per_point(), visible)
            })
        });
        harness.tap_window(point);
        if reached {
            return;
        }
    }
    panic!("Could not reach {row:?}");
}

#[test]
fn opposite_page_targets_stay_separate_inside_a_resized_panel() {
    for width in [60., 68., 92., 104., 320., 800.] {
        let bounds = ui::Rect::new(7., 13., width, 165.);
        for focus in 0..5 {
            let layout = Layout::new(bounds, 5, focus);
            let buttons: Vec<_> = layout.page_buttons().collect();
            assert_eq!(buttons.len(), if focus == 0 || focus == 4 { 1 } else { 2 });
            for &(button, target, direction) in &buttons {
                assert!(layout.panel.contains(button.position()));
                assert!(layout.panel.contains(button.position() + button.size()));
                assert_eq!(focus.checked_add_signed(direction as isize), Some(target));
                assert!(button.width >= if width < 68. { 20. } else { 24. });
            }
            if buttons.len() == 2 {
                assert!(buttons[0].0.right() < buttons[1].0.x);
            }
        }
    }
    for (width, height) in [(32., 164.), (64., 26.)] {
        let layout = Layout::new(ui::Rect::new(0., 0., width, height), 5, 2);
        assert_eq!(layout.page_buttons().count(), 0);
    }
}

#[test]
fn touch_hints_yield_to_storage_warnings() {
    let mut harness = start(Entry::Title);
    harness.use_phone(PhoneScreen::Portrait);
    harness.step(0.016, &[]);
    harness.context(|game, ctx| {
        let menu = &mut game.0;
        let touch = ctx.touch.is_shown();
        assert!(touch);
        menu.status = SaveStatus::Ready;
        assert_eq!(
            menu.message(ctx.strings, touch),
            "Tap to choose. Menu cancels."
        );
        assert!(menu.message(ctx.strings, false).contains("Enter"));
        menu.status = SaveStatus::Damaged;
        assert!(menu.message(ctx.strings, touch).contains("Damaged"));
    });
}

#[test]
fn touch_alone_can_name_equip_apply_swap_seats_and_cancel_a_pause_edit() {
    for screen in [PhoneScreen::Portrait, PhoneScreen::Landscape] {
        let mut harness = start(Entry::Title);
        harness.use_phone(screen);
        harness.step(0.016, &[]);
        for row in [
            Row::New,
            Row::Insert,
            Row::Done,
            Row::Gear(0),
            Row::Seat,
            Row::Profile,
            Row::Apply,
            Row::Continue,
        ] {
            tap(&mut harness, row);
        }
        let menu = &harness.game().0;
        assert!(!menu.is_open());
        assert!(menu.players().selected(Seat::One).is_none());
        assert_eq!(menu.players().selected(Seat::Two).unwrap().name(), "A");
        let outfit = Outfit::new("jam", Some("lid"));
        assert_eq!(menu.look(Some(Seat::Two)), &outfit);
        harness.context(|game, ctx| assert!(game.0.open(ctx, Entry::Pause([true; 2]))));
        harness.step(0.016, &[]);
        for row in [Row::Seat, Row::Gear(0), Row::Cancel] {
            tap(&mut harness, row);
        }
        assert!(!harness.game().0.is_open());
        assert_eq!(harness.game().0.look(Some(Seat::Two)), &outfit);
    }
}
