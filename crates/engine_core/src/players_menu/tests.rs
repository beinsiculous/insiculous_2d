use super::*;
use crate::{
    assets::sprite_sheet::SpriteSheet, game::Game, game_config::GameConfig,
    test_support::GameHarness,
};
use input::{InputEvent, REMOTE_ACTION_1, REMOTE_ACTION_MOVE_DOWN};

const JAM: Choice = Choice::new("jam", "look.jam", "Jam");
const LID: Choice = Choice::new("lid", "gear.lid", "Lid");
const POSE: Choice = Choice::new("jump", "pose.jump", "Jump");
pub(super) struct Demo(pub(super) PlayersMenu, pub(super) Outcome);
impl Game for Demo {
    fn update(&mut self, ctx: &mut GameContext) {
        self.1 = self.0.update(ctx);
        self.0
            .draw(ctx, |_, preview| assert!(preview.bounds.width > 0.));
    }
}
pub(super) fn start(entry: Entry) -> GameHarness<Demo> {
    let catalog = Catalog::new(
        vec![
            Base {
                choice: JAM,
                gear: vec![LID],
            },
            Base {
                choice: Choice::new("toast", "look.toast", "Toast"),
                gear: vec![],
            },
        ],
        vec![POSE],
    )
    .unwrap();
    let demo = Demo(
        PlayersMenu::new(Roster::default(), catalog),
        Outcome::Editing,
    );
    let controls = crate::TouchControls::new(crate::TouchLayout::HorizontalPaddle)
        .with_button(input::GameAction::Action1, "Fire");
    let config = GameConfig::new("Wardrobe")
        .with_size(480, 360)
        .with_touch_controls(controls);
    let mut harness = GameHarness::new(demo, config);
    harness.context(|game, ctx| assert!(game.0.open(ctx, entry)));
    harness.step(0.016, &[]);
    harness
}
fn pad(harness: &mut GameHarness<Demo>, button: GamepadButton) {
    harness.step(0.016, &[InputEvent::GamepadButtonPressed(0, button)]);
    harness.step(0.016, &[InputEvent::GamepadButtonReleased(0, button)]);
}
fn press(harness: &mut GameHarness<Demo>, row: Row) -> Outcome {
    harness.context(|game, ctx| {
        assert!(game.0.rows().contains(&row), "{row:?}");
        game.0.activate(ctx, row, 1)
    })
}

#[test]
fn controller_hints_follow_local_menu_input_and_leave_notices_visible() {
    use input::GamepadAxis;
    let mut harness = start(Entry::Title);
    harness.game_mut().0.status = SaveStatus::Ready;
    let hint = |harness: &mut GameHarness<Demo>| {
        harness.context(|game, ctx| game.0.message(ctx.strings, false))
    };
    harness.step(0.016, &[InputEvent::GamepadConnected(0)]);
    assert!(hint(&mut harness).contains("Enter"));
    pad(&mut harness, GamepadButton::DPadDown);
    harness.steps(3, 0.016);
    assert!(hint(&mut harness).contains("D-pad"));
    harness.context(|game, ctx| {
        let rows = game.0.rows();
        game.0
            .handle_input(ctx, &rows, None, Some(access::Command::Focus(2)));
        assert_eq!(game.0.focus, 2);
        assert!(game.0.message(ctx.strings, false).contains("D-pad"));
        game.0
            .handle_input(ctx, &rows, None, Some(access::Command::Navigate(-1)));
    });
    assert!(hint(&mut harness).contains("Enter"));
    pad(&mut harness, GamepadButton::DPadDown);
    harness.tap(KeyCode::ArrowUp);
    assert!(hint(&mut harness).contains("Enter"));
    let axis = |amount| InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickY, amount);
    harness.step(0.016, &[axis(0.05)]);
    assert!(hint(&mut harness).contains("Enter"));
    harness.step(0.016, &[axis(-1.)]);
    assert!(hint(&mut harness).contains("D-pad"));
    harness.context(|game, ctx| {
        assert!(game.0.message(ctx.strings, true).contains("Menu"));
        game.0.status = SaveStatus::Damaged;
        assert!(game.0.message(ctx.strings, false).contains("Damaged"));
        game.0.status = SaveStatus::Ready;
    });
    harness.step(0.016, &[InputEvent::GamepadDisconnected(0)]);
    assert!(hint(&mut harness).contains("Enter"));
}

#[test]
fn controller_creates_name_and_keyboard_cancel_discards_the_whole_draft() {
    use GamepadButton::{DPadDown, DPadRight, A};
    let mut harness = start(Entry::Title);
    for button in [
        DPadDown, DPadDown, A, DPadDown, DPadRight, DPadDown, A, DPadDown, DPadDown, A,
    ] {
        pad(&mut harness, button);
    }
    let menu = &harness.game().0;
    assert_eq!(
        menu.draft
            .as_ref()
            .unwrap()
            .selected(Seat::One)
            .unwrap()
            .name(),
        "B"
    );
    assert!(menu.players().profiles().is_empty());
    harness.step(0.016, &[InputEvent::KeyPressed(KeyCode::Escape)]);
    assert_eq!(harness.game().1, Outcome::Cancelled);
    assert!(harness.game().0.players().profiles().is_empty());
}

#[test]
fn a_full_draft_never_reports_a_save() {
    let mut harness = start(Entry::Title);
    for _ in 0..crate::players::PROFILE_LIMIT {
        press(&mut harness, Row::New);
        harness.game_mut().0.append("Peach");
        press(&mut harness, Row::Done);
    }
    press(&mut harness, Row::New);
    harness.context(|game, ctx| {
        assert_eq!(
            game.0.message(ctx.strings, ctx.touch.is_shown()),
            "Roster full. Play as Guest or pick a player to delete."
        );
        assert!(game.0.players().profiles().is_empty());
    });
    assert_eq!(press(&mut harness, Row::Cancel), Outcome::Cancelled);
    assert!(harness.game().0.players().profiles().is_empty());
}

#[test]
fn matching_names_swap_distinct_seats_and_delete_requires_confirmation() {
    let mut harness = start(Entry::Title);
    for _ in 0..2 {
        press(&mut harness, Row::New);
        harness.game_mut().0.append("Crème");
        press(&mut harness, Row::Done);
        press(&mut harness, Row::Seat);
    }
    press(&mut harness, Row::Profile);
    let draft = harness.game().0.draft.as_ref().unwrap();
    assert_eq!(draft.selected(Seat::One).unwrap().label(), "Crème (2)");
    assert_eq!(draft.selected(Seat::Two).unwrap().label(), "Crème (1)");
    assert!(harness.game().0.hud_label(Some(Seat::Two)).is_none());
    press(&mut harness, Row::Remove);
    press(&mut harness, Row::Cancel);
    assert_eq!(harness.game().0.draft.as_ref().unwrap().profiles().len(), 2);
    press(&mut harness, Row::Remove);
    press(&mut harness, Row::Confirm);
    assert_eq!(press(&mut harness, Row::Apply), Outcome::Editing);
    assert_eq!(harness.game().0.status, SaveStatus::Unavailable);
    assert_eq!(press(&mut harness, Row::Continue), Outcome::Applied);
    assert!(harness.game().0.players().selected(Seat::One).is_none());
    assert_eq!(harness.game().0.players().profiles().len(), 1);
    let menu = &harness.game().0;
    assert_eq!(
        menu.hud_label(Some(Seat::Two)).as_deref(),
        Some("Crème (1)")
    );
    assert!(menu.hud_label(Some(Seat::One)).is_none());
    assert!(menu.hud_label(None).is_none());
}

#[test]
fn pause_exposes_only_active_humans_and_equipment_is_compatible() {
    let mut harness = start(Entry::Pause([false, true]));
    let rows = harness.game().0.rows();
    for row in [
        Row::Seat,
        Row::New,
        Row::Profile,
        Row::Remove,
        Row::Rename,
        Row::Reload,
    ] {
        assert!(!rows.contains(&row));
    }
    press(&mut harness, Row::Gear(0));
    press(&mut harness, Row::Base);
    let menu = &harness.game().0;
    assert_eq!(
        *menu.catalog.look(menu.draft.as_ref().unwrap(), Seat::Two),
        Outfit::new("toast", None)
    );
    press(&mut harness, Row::Base);
    press(&mut harness, Row::Gear(0));
    press(&mut harness, Row::Apply);
    press(&mut harness, Row::Continue);
    assert_eq!(
        *harness.game().0.look(Some(Seat::Two)),
        Outfit::new("jam", Some("lid"))
    );
    for seat in [None, Some(Seat::One)] {
        assert_eq!(*harness.game().0.look(seat), Outfit::new("jam", None));
    }
}

#[test]
fn party_room_takeover_discards_unapplied_changes() {
    let mut harness = start(Entry::Title);
    press(&mut harness, Row::Gear(0));
    harness.step(
        0.016,
        &[InputEvent::RemotePlayerUpdated {
            player: PlayerId::P1,
            action_mask: REMOTE_ACTION_1 | REMOTE_ACTION_MOVE_DOWN,
            move_x: 0.,
            move_y: -1.,
        }],
    );
    assert_eq!(harness.game().1, Outcome::Cancelled);
    assert!(harness.game().0.look(Some(Seat::One)).accessory.is_none());
    harness.context(|game, ctx| {
        assert!(!game.0.open(ctx, Entry::Pause([true, false])));
    });
}

#[test]
fn no_catalog_and_no_pose_do_not_offer_a_menu() {
    assert!(Catalog::new(vec![], vec![POSE]).is_none());
    assert!(Catalog::new(
        vec![Base {
            choice: JAM,
            gear: vec![]
        }],
        vec![]
    )
    .is_none());
}

#[test]
fn manual_preview_wraps_one_shots_and_wear_keeps_the_displayed_region() {
    let mut sheet = SpriteSheet::placeholder();
    sheet.clips.push((
        "jump".into(),
        ecs::sprite_components::AnimationClip::new([7, 4, 5], 2.).with_looping(false),
    ));
    let mut preview = Preview {
        seat: Seat::One,
        look: &Outfit::new("jam", None),
        pose: POSE,
        seconds: 0.5,
        frame_offset: 0,
        bounds: ui::Rect::new(0., 0., 48., 48.),
    };
    assert_eq!(preview.cell(&sheet, "jump"), Some(4));
    preview.frame_offset = -2;
    assert_eq!(preview.cell(&sheet, "jump"), Some(5));
    sheet.clips[0].1.fps = f32::NAN;
    assert_eq!(preview.cell(&sheet, "jump"), None);
    let mut sprite = sheet.sprite();
    let region = sprite.tex_region;
    sheet.texture.id = 42;
    wear(&mut sprite, &sheet);
    assert_eq!(sprite.texture_handle, 42);
    assert_eq!(sprite.tex_region, region);
}

#[test]
fn pause_request_consumes_the_opening_confirm_and_keeps_pause_selection() {
    struct Host(crate::pause::PauseMenu, PlayersMenu);
    impl Game for Host {
        fn update(&mut self, ctx: &mut GameContext) {
            if self.1.is_open() {
                self.1.update(ctx);
                assert!(ctx.is_modal_input_active());
            } else {
                self.0.update_with_settings(ctx);
                if self.0.take_players_request() {
                    assert!(self.1.open(ctx, Entry::Pause([true, true])));
                    assert!(!self.0.take_players_request());
                }
            }
        }
    }
    let menu = PlayersMenu::new(
        Roster::default(),
        Catalog::new(
            vec![Base {
                choice: JAM,
                gear: vec![],
            }],
            vec![POSE],
        )
        .unwrap(),
    );
    let mut harness = GameHarness::new(
        Host(crate::pause::PauseMenu::new().with_players(), menu),
        GameConfig::new("Paused"),
    );
    for key in [
        KeyCode::Escape,
        KeyCode::ArrowDown,
        KeyCode::Enter,
        KeyCode::Escape,
        KeyCode::Enter,
    ] {
        harness.step(0.016, &[InputEvent::KeyPressed(key)]);
        harness.steps(3, 0.016);
        harness.step(0.016, &[InputEvent::KeyReleased(key)]);
        assert!(harness.game().0.is_active());
        if key == KeyCode::Enter {
            assert!(harness.game().1.is_open());
            assert_eq!(harness.game().1.seat, Seat::One);
        }
    }
}

#[test]
fn repeated_updates_after_cancel_are_inactive() {
    let mut harness = start(Entry::Title);
    assert_eq!(press(&mut harness, Row::Cancel), Outcome::Cancelled);
    harness.step(0.01, &[]);
    assert_eq!(harness.game().1, Outcome::Inactive);
}

#[test]
fn missing_equipment_survives_a_cycle_with_one_option() {
    let mut harness = start(Entry::Title);
    let menu = &mut harness.game_mut().0;
    menu.catalog.bases.truncate(1);
    menu.catalog.bases[0].gear.clear();
    let draft = menu.draft.as_mut().unwrap();
    let missing = Outfit::new("apricot", Some("cloth"));
    let id = draft.create("Jo", missing.clone()).unwrap();
    draft.select(Seat::One, Some(id)).unwrap();
    for row in [Row::Base, Row::Gear(0), Row::Apply, Row::Continue] {
        press(&mut harness, row);
    }
    assert_eq!(
        harness
            .game()
            .0
            .players()
            .selected(Seat::One)
            .unwrap()
            .outfit(),
        &missing
    );
}

#[test]
fn invalid_and_ambiguous_outfit_keys_are_rejected_up_front() {
    let bad = Choice::new("fruit.png", "look", "Fruit");
    for (choice, gear) in [(bad, vec![]), (JAM, vec![bad]), (JAM, vec![LID, LID])] {
        assert!(Catalog::new(vec![Base { choice, gear }], vec![POSE]).is_none());
    }
}

#[test]
fn static_preview_only_advances_on_step_or_explicit_opt_in() {
    let mut harness = start(Entry::Title);
    let initial = harness.game().0.seconds;
    harness.step(0.05, &[]);
    assert_eq!(harness.game().0.seconds, initial);
    press(&mut harness, Row::Step);
    assert_eq!(harness.game().0.frame_offset, 1);
    press(&mut harness, Row::Motion);
    harness.step(0.05, &[]);
    assert!(harness.game().0.seconds > initial);
}

#[test]
fn first_frame_name_input_survives_the_transition() {
    let mut harness = start(Entry::Title);
    press(&mut harness, Row::New);
    harness.step(0.016, &[InputEvent::KeyPressed(KeyCode::ArrowDown)]);
    assert_eq!(harness.game().0.focus, 1);
}

#[test]
fn legacy_pause_still_uses_four_fixed_actions() {
    let mut pause = crate::pause::PauseMenu::new().with_players();
    let mut input = input::InputHandler::new();
    let bindings = input::InputSettings::default_two_player();
    let mut action = crate::pause::PauseAction::Idle;
    for key in [KeyCode::Escape, KeyCode::ArrowDown, KeyCode::Enter] {
        crate::test_support::frame(&mut input, &[InputEvent::KeyPressed(key)]);
        action = pause.update(&bindings, &input, glam::Vec2::new(800., 600.));
    }
    assert_eq!(action, crate::pause::PauseAction::Restart);
    assert!(!pause.take_players_request());
}

#[test]
fn interchangeable_sheets_require_live_equal_pixel_sizes_even_without_a_gpu() {
    let mut assets = crate::AssetManager::headless(crate::AssetConfig::default());
    let mut body = SpriteSheet::placeholder();
    let mut lid = SpriteSheet::placeholder();
    assert!(!matching_sheet(&assets, &body, &lid));
    body.texture = assets.create_solid_color(32, 64, [255; 4]).unwrap();
    lid.texture = assets.create_solid_color(32, 64, [128; 4]).unwrap();
    assert!(matching_sheet(&assets, &body, &lid));
    lid.texture = assets.create_solid_color(64, 32, [255; 4]).unwrap();
    assert!(!matching_sheet(&assets, &body, &lid));
}

#[test]
fn clicking_cancel_overrides_confirm_focused_in_the_same_frame() {
    let mut harness = start(Entry::Title);
    press(&mut harness, Row::New);
    harness.game_mut().0.append("Dill");
    press(&mut harness, Row::Done);
    press(&mut harness, Row::Remove);
    harness.step(0.016, &[]);
    harness.context(|game, ctx| {
        let menu = &mut game.0;
        let rows = menu.rows();
        assert_eq!(rows, [Row::Cancel, Row::Confirm]);
        menu.handle_input(
            ctx,
            &rows,
            Some(render::Hit::Row(0)),
            Some(access::Command::Focus(1)),
        );
        assert!(menu.screen == Screen::Main);
        let draft = menu.draft.as_ref().unwrap();
        assert_eq!(draft.selected(Seat::One).unwrap().name(), "Dill");
    });
}

#[test]
fn turning_a_tall_preview_fits_the_final_pose_and_keeps_the_selected_frame() {
    use glam::Vec2;
    use ui::{DrawCommand, ImageRotation, Rect, UIContext};

    let mut sheet = SpriteSheet::placeholder();
    sheet.grid = common::SheetGrid::new(4, 7);
    sheet.clips.push((
        "jump".into(),
        ecs::sprite_components::AnimationClip::new([3, 9], 10.),
    ));
    let mut ui = UIContext::new();
    ui.set_pixels_per_point(1.5);
    let mut preview = Preview {
        seat: Seat::Two,
        look: &Outfit::new("jam", None),
        pose: POSE,
        seconds: 0.,
        frame_offset: -1,
        bounds: Rect::new(10., 20., 200., 132.),
    };
    let cell = Vec2::new(64., 96.);
    preview.draw_rotated(&mut ui, &sheet, "jump", cell, ImageRotation::Left);
    preview.bounds = Rect::new(0., 0., 48., 36.);
    preview.draw_rotated(&mut ui, &sheet, "jump", cell, ImageRotation::Right);
    preview.draw(&mut ui, &sheet, "jump", cell);
    let commands = ui.draw_list().commands();
    assert_eq!(commands.len(), 3);
    for (command, (expected, turn)) in commands.iter().zip([
        (Rect::new(21., 33., 288., 192.), ImageRotation::Left),
        (Rect::new(0., 3., 72., 48.), ImageRotation::Right),
        (Rect::new(18., 0., 36., 54.), ImageRotation::Upright),
    ]) {
        let DrawCommand::Image {
            bounds,
            rotation,
            texture_region,
            ..
        } = command
        else {
            panic!("one image per pose");
        };
        assert_eq!(*bounds, expected);
        assert_eq!(*rotation, turn);
        assert_eq!(*texture_region, sheet.grid.uv_rect(9));
    }
}

#[test]
fn a_dressed_cell_lays_each_piece_over_the_one_before_and_skips_one_without_that_cell() {
    use glam::Vec2;
    let mut sheet = SpriteSheet::placeholder();
    sheet.grid = common::SheetGrid::new(4, 2);
    let piece = |texture, rows| ecs::WornSprite::new(texture, common::SheetGrid::new(2, rows), Vec2::splat(20.), sheet.grid, Vec2::splat(100.), Vec2::ZERO);
    let mut ui = ui::UIContext::new();
    let mut another_wearers = piece(4, 4);
    another_wearers.wearer_grid = common::SheetGrid::new(2, 4);
    let worn: ecs::WornSprites = [piece(9, 4), piece(5, 2), another_wearers, piece(3, 4)].into_iter().collect();
    crate::players_menu::draw_dressed_cell(&mut ui, ui::Rect::new(0., 0., 200., 200.), &sheet, &worn, 6, false);
    let textures: Vec<_> = ui.draw_list().commands().iter().map(|command| match command {
        ui::DrawCommand::Image { texture_id, .. } => *texture_id,
        _ => panic!("only pictures are drawn"),
    }).collect();
    assert_eq!(textures, [0, 9, 3], "the second has four cells and the third is cut for another sheet, as in play");
}

#[test]
fn a_dressed_preview_lays_the_same_cell_of_the_gear_over_him_and_mirrors_both() {
    use glam::Vec2;
    use ui::{DrawCommand, Rect, UIContext};

    let mut sheet = SpriteSheet::placeholder();
    sheet.grid = common::SheetGrid::new(4, 2);
    sheet.clips.push(("snap".into(), ecs::sprite_components::AnimationClip::new([5, 6], 10.)));
    let grid = common::SheetGrid::new(2, 4);
    let worn = ecs::WornSprite::new(42, grid, Vec2::splat(20.), sheet.grid, Vec2::splat(100.), Vec2::new(-30., 10.));
    let mut ui = UIContext::new();
    let preview = Preview {
        seat: Seat::One,
        look: &Outfit::new("jam", None),
        pose: POSE,
        seconds: 0.,
        frame_offset: 1,
        bounds: Rect::new(0., 0., 210., 210.),
    };
    preview.draw_dressed(&mut ui, &sheet, Some(&worn), "snap", Vec2::splat(100.));
    crate::players_menu::draw_dressed_cell(&mut ui, Rect::new(5., 5., 200., 200.), &sheet, Some(&worn), 6, true);
    crate::players_menu::draw_dressed_cell(&mut ui, Rect::new(5., 5., 200., 200.), &sheet, None, 6, false);
    let drawn: Vec<_> = ui.draw_list().commands().iter().map(|command| match command {
        DrawCommand::Image { bounds, texture_id, texture_region, .. } => (Rect::from_pos_size((bounds.position() * 100.).round() / 100., bounds.size()), *texture_id, *texture_region),
        _ => panic!("only pictures are drawn"),
    }).collect();
    let him = Rect::new(5., 5., 200., 200.);
    let mirrored = |[left, top, width, height]: [f32; 4]| [left + width, top, -width, height];
    assert_eq!(drawn, [
        (him, 0, sheet.grid.uv_rect(6)),
        (Rect::new(25., 65., 40., 40.), 42, grid.uv_rect(6)),
        (him, 0, mirrored(sheet.grid.uv_rect(6))),
        (Rect::new(145., 65., 40., 40.), 42, mirrored(grid.uv_rect(6))),
        (him, 0, sheet.grid.uv_rect(6)),
    ]);
}

#[test]
fn preview_origins_snap_to_physical_pixels_only_with_room_to_spare() {
    use glam::Vec2;
    use ui::{DrawCommand, ImageRotation, Rect, UIContext};

    let mut sheet = SpriteSheet::placeholder();
    sheet.clips.push((
        "jump".into(),
        ecs::sprite_components::AnimationClip::new([0], 10.),
    ));
    let mut gear = sheet.clone();
    gear.texture.id = 42;
    for density in [1., 1.25, 1.5, 2.] {
        for width in [96., 105.] {
            let mut ui = UIContext::new();
            ui.set_pixels_per_point(density);
            let preview = Preview {
                seat: Seat::One,
                look: &Outfit::new("jam", None),
                pose: POSE,
                seconds: 0.,
                frame_offset: 0,
                bounds: Rect::new(3.5, 7.5, width, 75.),
            };
            for layer in [&sheet, &gear] {
                preview.draw_rotated(
                    &mut ui,
                    layer,
                    "jump",
                    Vec2::new(64., 96.),
                    ImageRotation::Left,
                );
            }
            let [DrawCommand::Image { bounds, .. }, DrawCommand::Image {
                bounds: overlay, ..
            }] = ui.draw_list().commands()
            else {
                panic!("a horizontal pose and its overlay");
            };
            assert_eq!(bounds, overlay);
            assert_eq!(bounds.size(), Vec2::new(96., 64.) * density);
            assert_eq!(bounds.y, bounds.y.round());
            if width > 96. {
                assert_eq!(bounds.x, bounds.x.round());
            } else {
                assert_eq!(bounds.x, preview.bounds.x * density);
            }
            let offset = bounds.center() - preview.bounds.center() * density;
            assert!(offset.abs().max_element() <= 0.5);
        }
    }
}
