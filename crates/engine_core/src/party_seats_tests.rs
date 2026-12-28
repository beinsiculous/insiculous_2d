use super::*;
use input::InputEvent;
use winit::keyboard::KeyCode;

struct Room {
    input: InputHandler,
    players: InputSettings,
    seats: PartySeats,
}

impl Room {
    fn new(capacity: usize) -> Self {
        let mut players = InputSettings::default_two_player();
        players.ensure_players(capacity);
        Self { input: InputHandler::new(), players, seats: PartySeats::new(capacity) }
    }

    fn frame(&mut self, events: &[InputEvent], seconds: f32, lobby_open: bool) {
        self.input.end_frame();
        for event in events {
            self.input.queue_event(event.clone());
        }
        self.input.process_queued_events();
        self.input.advance_remote_timeouts(seconds);
        self.seats.update(&self.input, &self.players, lobby_open);
    }

    fn here(&self) -> Vec<u8> {
        self.seats.present().map(|player| player.0).collect()
    }
}

const FRAME: f32 = 1.0 / 60.0;

#[test]
fn rotation_counts_playing_guests_through_grace_but_never_watchers() {
    let mut room = Room::new(8);
    room.frame(&[InputEvent::RemoteSeatsChanged { seat_mask: 0b100 }], FRAME, false);
    assert!(!has_playing_guest(&room.input, CLASSIC_SEATS));
    assert!(has_playing_guest(&room.input, 4));
    room.frame(&[InputEvent::RemoteSeatsChanged { seat_mask: 0b110 }], FRAME, false);
    assert!(!has_playing_guest(&room.input, 1));
    assert!(has_playing_guest(&room.input, CLASSIC_SEATS));
    room.frame(&[InputEvent::RemoteSeatsChanged { seat_mask: 0b100 }], FRAME, false);
    assert!(has_playing_guest(&room.input, CLASSIC_SEATS));
    room.frame(&[], PARTY_SEAT_GRACE_SECONDS, false);
    assert!(!has_playing_guest(&room.input, CLASSIC_SEATS));
    assert!(has_playing_guest(&room.input, 8));
}

#[test]
fn guests_who_press_nothing_stay_and_a_departed_one_goes_after_the_grace() {
    let mut room = Room::new(8);
    assert_eq!(room.here(), [0]);
    room.frame(&[InputEvent::RemoteSeatsChanged { seat_mask: 0b1000_0010 }], FRAME, true);
    assert_eq!(room.here(), [0, 1, 7]);
    room.frame(&[], 60.0, false);
    assert_eq!(room.here(), [0, 1, 7]);

    room.frame(&[InputEvent::RemoteSeatsChanged { seat_mask: 0b10 }], FRAME, false);
    room.frame(&[], PARTY_SEAT_GRACE_SECONDS - 0.1, false);
    assert_eq!(room.here(), [0, 1, 7], "a phone that blinks keeps its seat");
    room.frame(&[], 0.2, false);
    assert_eq!(room.here(), [0, 1]);
}

#[test]
fn a_seat_that_stood_empty_is_remembered_until_it_is_judged() {
    let mut room = Room::new(4);
    let here = InputEvent::RemoteSeatsChanged { seat_mask: 0b10 };
    room.frame(std::slice::from_ref(&here), FRAME, true);
    room.seats.clear_lapses();
    room.frame(&[InputEvent::RemoteSeatsChanged { seat_mask: 0 }], FRAME, false);
    room.frame(&[], PARTY_SEAT_GRACE_SECONDS - 0.1, false);
    assert!(!room.seats.has_lapsed(PlayerId::P2), "a blink is no lapse");
    room.frame(&[], 0.2, false);
    room.frame(&[here], FRAME, false);
    assert!(room.seats.is_present(PlayerId::P2) && room.seats.has_lapsed(PlayerId::P2));
    room.seats.clear_lapses();
    room.frame(&[], FRAME, false);
    assert!(!room.seats.has_lapsed(PlayerId::P2));
}

#[test]
fn a_local_partner_joins_in_the_lobby_only_and_gives_way_to_a_guest() {
    let mut room = Room::new(4);
    room.frame(&[InputEvent::KeyPressed(KeyCode::ArrowLeft)], FRAME, false);
    assert_eq!(room.here(), [0], "a match under way takes nobody from the keyboard");
    room.frame(&[InputEvent::KeyReleased(KeyCode::ArrowLeft)], FRAME, true);
    room.frame(&[InputEvent::KeyPressed(KeyCode::ArrowDown)], FRAME, true);
    assert_eq!(room.here(), [0], "moving the menu is not joining");
    assert_eq!(room.seats.local_players(), [PlayerId::P1]);
    room.frame(&[InputEvent::KeyPressed(KeyCode::ArrowLeft)], FRAME, true);
    assert_eq!(room.here(), [0, 1]);
    assert!(room.seats.is_local(PlayerId::P2));
    assert_eq!(room.seats.local_players(), [PlayerId::P1, PlayerId::P2]);

    room.frame(&[InputEvent::RemoteSeatsChanged { seat_mask: 0b10 }], FRAME, false);
    assert!(!room.seats.is_local(PlayerId::P2));
    room.frame(&[InputEvent::RemoteSeatsChanged { seat_mask: 0 }], FRAME, false);
    room.frame(&[], PARTY_SEAT_GRACE_SECONDS, false);
    assert_eq!(room.here(), [0], "the guest's leaving is not hidden by an earlier local player");
}

#[cfg(feature = "player-menu")]
#[test]
fn a_lobby_keeps_tab_only_while_it_is_the_key_that_joins() {
    let games = |room: &Room, players: &InputSettings| {
        matches!(room.seats.lobby_tab_use(players), crate::players_menu::TabUse::Custom)
    };
    let bound_to = |action| {
        let mut players = InputSettings::default_two_player();
        let player_two = players.player_mut(PlayerId::P2).unwrap();
        player_two.bind(action, input::PlayerSource::Keyboard(KeyCode::Tab));
        players
    };
    let (joins, climbs) = (bound_to(GameAction::MoveLeft), bound_to(GameAction::MoveUp));
    let mut room = Room::new(4);
    room.frame(&[], FRAME, true);
    assert!(games(&room, &joins));
    assert!(!games(&room, &climbs), "the lobby never reads it");
    assert!(!games(&room, &InputSettings::default_two_player()));

    room.frame(&[InputEvent::RemoteSeatsChanged { seat_mask: 0b10 }], FRAME, true);
    assert!(!games(&room, &joins), "a guest has the seat");
    room.frame(&[InputEvent::RemoteSeatsChanged { seat_mask: 0 }], FRAME, true);
    assert_eq!(room.here(), [0, 1], "the guest's grace is running");
    assert!(games(&room, &joins), "the seat can be taken during the grace");
    room.frame(&[], FRAME, false);
    assert!(!games(&room, &joins), "a match takes nobody from the keyboard");
}

#[test]
fn a_guests_own_press_is_never_a_local_partner() {
    let mut room = Room::new(4);
    let press = InputEvent::RemotePlayerUpdated {
        player: PlayerId::P2,
        action_mask: input::REMOTE_ACTION_MOVE_LEFT,
        move_x: 0.0,
        move_y: 0.0,
    };
    room.frame(&[press], FRAME, true);
    assert_eq!(room.here(), [0]);
}

#[test]
fn a_seat_answers_only_to_whoever_holds_it() {
    let mut room = Room::new(4);
    room.frame(&[InputEvent::KeyPressed(KeyCode::ArrowLeft)], FRAME, true);
    let steer = |room: &Room| room.seats.movement(PlayerId::P2, &room.input, &room.players);
    assert_eq!(steer(&room), Vec2::new(-1.0, 0.0));

    let guest_steers_up = InputEvent::RemotePlayerUpdated {
        player: PlayerId::P2,
        action_mask: input::REMOTE_ACTION_1,
        move_x: 0.0,
        move_y: 0.5,
    };
    room.frame(&[InputEvent::RemoteSeatsChanged { seat_mask: 0b10 }, guest_steers_up], FRAME, false);
    assert_eq!(steer(&room), Vec2::new(0.0, 0.5), "the held key no longer reaches the seat");
    assert!(room.seats.just_activated(PlayerId::P2, GameAction::Action1, &room.input, &room.players));
    assert!(!room.seats.is_active(PlayerId::P2, GameAction::MoveLeft, &room.input, &room.players));

    let gone = [InputEvent::RemotePlayerCleared(PlayerId::P2), InputEvent::RemoteSeatsChanged { seat_mask: 0 }];
    room.frame(&gone, FRAME, false);
    assert!(room.seats.is_present(PlayerId::P2));
    assert_eq!(steer(&room), Vec2::ZERO, "nobody steers a seat that waits for its guest");
}

#[test]
fn aim_and_hold_queries_follow_whoever_holds_the_seat() {
    let aim_actions = [
        GameAction::Custom(0),
        GameAction::Custom(1),
        GameAction::Custom(2),
        GameAction::Custom(3),
    ];
    let mut room = Room::new(4);
    let player_two = room.players.player_mut(PlayerId::P2).unwrap();
    player_two.bind(GameAction::Custom(0), input::PlayerSource::Keyboard(KeyCode::KeyJ));

    room.frame(&[InputEvent::KeyPressed(KeyCode::ArrowLeft)], FRAME, true);
    assert!(room.seats.is_local(PlayerId::P2));
    room.frame(&[InputEvent::KeyReleased(KeyCode::ArrowLeft), InputEvent::KeyPressed(KeyCode::KeyJ)], FRAME, true);
    assert_eq!(room.seats.aim(PlayerId::P2, aim_actions, 0.2, &room.input, &room.players), Vec2::new(-1.0, 0.0));
    assert!(!room.seats.is_aim_hold_active(PlayerId::P2, &room.input, &room.players));
    assert!(!room.seats.aim_hold_just_activated(PlayerId::P2, &room.input, &room.players));
    assert!(!room.seats.aim_hold_just_released(PlayerId::P2, &room.input, &room.players));
    assert_eq!(room.seats.release_aim(PlayerId::P2, &room.input, &room.players), None);

    let guest_engages = InputEvent::RemotePlayerAxesUpdated {
        player: PlayerId::P2,
        action_mask: input::REMOTE_ACTION_AIM_HOLD,
        move_x: 0.0,
        move_y: 0.0,
        aim_x: 0.6,
        aim_y: 0.8,
    };
    room.frame(&[InputEvent::RemoteSeatsChanged { seat_mask: 0b10 }, guest_engages], FRAME, false);
    assert_eq!(room.seats.aim(PlayerId::P2, aim_actions, 0.2, &room.input, &room.players), Vec2::new(0.6, 0.8));
    assert!(room.seats.is_aim_hold_active(PlayerId::P2, &room.input, &room.players));
    assert!(room.seats.aim_hold_just_activated(PlayerId::P2, &room.input, &room.players));
    assert!(!room.seats.aim_hold_just_released(PlayerId::P2, &room.input, &room.players));
    assert_eq!(room.seats.release_aim(PlayerId::P2, &room.input, &room.players), None);

    let guest_releases = InputEvent::RemotePlayerAxesUpdated {
        player: PlayerId::P2,
        action_mask: 0,
        move_x: 0.0,
        move_y: 0.0,
        aim_x: 0.0,
        aim_y: 0.0,
    };
    room.frame(&[guest_releases], FRAME, false);
    assert_eq!(room.seats.aim(PlayerId::P2, aim_actions, 0.2, &room.input, &room.players), Vec2::new(0.6, 0.8));
    assert!(!room.seats.is_aim_hold_active(PlayerId::P2, &room.input, &room.players));
    assert!(room.seats.was_aim_hold_active(PlayerId::P2, &room.input, &room.players));
    assert!(!room.seats.aim_hold_just_activated(PlayerId::P2, &room.input, &room.players));
    assert!(room.seats.aim_hold_just_released(PlayerId::P2, &room.input, &room.players));
    assert_eq!(room.seats.release_aim(PlayerId::P2, &room.input, &room.players), Some(Vec2::new(0.6, 0.8)));

    let gone = [InputEvent::RemotePlayerCleared(PlayerId::P2), InputEvent::RemoteSeatsChanged { seat_mask: 0 }];
    room.frame(&gone, FRAME, false);
    assert!(room.seats.is_present(PlayerId::P2));
    assert_eq!(room.seats.aim(PlayerId::P2, aim_actions, 0.2, &room.input, &room.players), Vec2::ZERO);
    assert_eq!(room.seats.release_aim(PlayerId::P2, &room.input, &room.players), None);
    assert!(!room.seats.is_aim_hold_active(PlayerId::P2, &room.input, &room.players));
    assert!(!room.seats.was_aim_hold_active(PlayerId::P2, &room.input, &room.players));
    assert!(!room.seats.aim_hold_just_activated(PlayerId::P2, &room.input, &room.players));
    assert!(!room.seats.aim_hold_just_released(PlayerId::P2, &room.input, &room.players));
}

#[test]
fn a_seat_past_the_modes_capacity_is_not_here() {
    let mut room = Room::new(4);
    room.frame(&[InputEvent::RemoteSeatsChanged { seat_mask: 0xFF }], FRAME, true);
    assert_eq!(room.here(), [0, 1, 2, 3]);
    assert!(!room.seats.is_present(PlayerId(4)));
}

fn named(code: &str, color: Option<PlayerColor>) -> crate::players::PlayerIdentity {
    crate::players::PlayerIdentity { code: crate::players::PlayerCode::parse(code), color, outfit: None }
}

#[test]
fn the_end_is_told_to_every_guest_with_everyone_named_as_they_were() {
    let mut room = Room::new(4);
    room.frame(&[InputEvent::RemoteSeatsChanged { seat_mask: 0b110 }], FRAME, true);
    for (winners, second, third) in [
        (&[PlayerId::P1][..], "EM — JB wins", "P3 — JB wins"),
        (&[PlayerId(2)][..], "EM — P3 wins", "P3 — You win!"),
        (&[PlayerId::P1, PlayerId(2)][..], "EM — JB & P3 win", "P3 — Shared win: JB & P3"),
        (&[][..], "EM — Draw", "P3 — Draw"),
    ] {
        let mut identities = SeatIdentities::default();
        identities.set_local(PlayerId::P1, named("jb", None));
        identities.set_guest(PlayerId::P2, named("em", None));
        let result = PartyResult::new(&identities, winners.iter().copied());
        identities.clear(PlayerId::P1);
        let cues: Vec<String> = result
            .cues(&identities, &room.seats)
            .iter()
            .map(|cue| crate::room_cue::serialize_room_cue(cue).expect("a cue serializes"))
            .collect();
        assert_eq!(cues.len(), 2, "the host has the picture");
        assert!(cues[0].contains(second), "{}", cues[0]);
        assert!(cues[1].contains(third), "{}", cues[1]);
    }
}

#[test]
fn a_phone_that_came_back_while_nobody_asked_is_still_told() {
    let mut room = Room::new(4);
    let identities = SeatIdentities::default();
    let (away, back) = (InputEvent::RemoteSeatsChanged { seat_mask: 0 }, InputEvent::RemoteSeatsChanged { seat_mask: 0b10 });
    room.frame(std::slice::from_ref(&back), FRAME, true);
    room.seats.tell_everyone(&identities);
    for events in [vec![away], vec![back], vec![]] {
        room.frame(&events, FRAME, false);
    }
    assert_eq!(room.seats.to_tell(&identities), [PlayerId::P2]);
    assert_eq!(room.seats.to_tell(&identities), []);
}

#[test]
fn whoever_takes_a_winners_seat_is_told_who_won() {
    let mut identities = SeatIdentities::default();
    identities.set_guest(PlayerId::P2, named("em", None));
    let result = PartyResult::new(&identities, [PlayerId::P2]);
    identities.set_guest(PlayerId::P2, named("jo", None));
    let cue = crate::room_cue::serialize_room_cue(&result.cue(&identities, PlayerId::P2)).expect("a cue serializes");
    assert!(cue.contains("JO — EM wins"), "{cue}");
    assert_eq!(PartyResult::shown(&Some(result), &identities).label(PlayerId::P2), "EM", "the board keeps the winner");
    assert_eq!(PartyResult::shown(&None, &identities).label(PlayerId::P2), "JO");
}

#[test]
fn a_phone_is_told_again_when_its_label_or_a_color_it_was_lent_changes() {
    let mut room = Room::new(4);
    let mut identities = SeatIdentities::default();
    room.frame(&[InputEvent::RemoteSeatsChanged { seat_mask: 0b10 }], FRAME, true);
    assert_eq!(room.seats.tell_everyone(&identities), [PlayerId::P1, PlayerId::P2]);
    room.frame(&[], FRAME, false);
    assert_eq!(room.seats.to_tell(&identities), []);

    identities.set_guest(PlayerId::P2, named("em", None));
    assert_eq!(room.seats.to_tell(&identities), [PlayerId::P2]);
    assert_eq!(room.seats.to_tell(&identities), []);
    // Gold was only lent to player 2, and player 1 now picks it.
    identities.set_local(PlayerId::P1, named("", Some(PlayerColor::Gold)));
    assert_eq!(room.seats.to_tell(&identities), [PlayerId::P1, PlayerId::P2]);

    // The same guest on a new connection: nothing about them changed, but the phone knows nothing.
    room.frame(&[InputEvent::RemoteSeatsChanged { seat_mask: 0 }], FRAME, false);
    room.frame(&[InputEvent::RemoteSeatsChanged { seat_mask: 0b10 }], FRAME, false);
    assert_eq!(room.seats.to_tell(&identities), [PlayerId::P2]);
}

#[test]
fn eight_wide_codes_stand_apart_in_the_lobby_on_the_narrowest_picture() {
    let mut room = Room::new(8);
    room.frame(&[InputEvent::RemoteSeatsChanged { seat_mask: 0xFE }], FRAME, true);
    let mut identities = SeatIdentities::default();
    for seat in 0..8 {
        identities.set_guest(PlayerId(seat), named("WWW", None));
    }
    for (window, menu_scale) in [(Vec2::new(800.0, 600.0), 1.0), (Vec2::new(480.0, 600.0), 1.5), (Vec2::new(200.0, 600.0), 1.0)] {
        let mut ui = UIContext::new();
        ui.begin_frame(&InputHandler::new(), window);
        draw_party_lobby(&mut ui, window, menu_scale, &room.seats, &identities, ["", ""], None);
        ui.end_frame();
        let colors = PlayerColor::ALL.map(PlayerColor::color);
        let badges: Vec<Rect> = ui
            .draw_list()
            .commands()
            .iter()
            .filter_map(|command| match command {
                ui::DrawCommand::Rect { bounds, color, .. } if colors.contains(color) => Some(*bounds),
                _ => None,
            })
            .collect();
        assert_eq!(badges.len(), 8);
        for pair in badges.windows(2) {
            assert!(pair[0].right() < pair[1].x, "{pair:?} at {window}");
        }
        assert!(badges[0].x >= 0.0 && badges[7].right() <= window.x);
    }
}

#[test]
fn a_menu_above_the_lobby_keeps_every_row_clear_of_it_on_the_smallest_picture() {
    for window in [Vec2::new(800.0, 600.0), Vec2::new(720.0, 768.0)] {
        for menu_scale in [1.0, 1.6, 2.86] {
            let above = window_above_party_lobby(window, menu_scale);
            let menu = crate::menu_panel::MenuPanel::new("", above / 2.0, 400.0, 4).scaled(menu_scale).panel_rect();
            let (lobby, _) = party_lobby_area(window, menu_scale);
            assert!(menu.y >= 0.0 && menu.y + menu.height <= lobby.y, "{window} at {menu_scale}");
            assert!(lobby.y + lobby.height <= window.y);
        }
    }
}

#[test]
fn only_the_first_two_seats_steer_the_menus_of_the_classic_modes() {
    for (seat, is_heard) in [(1, true), (2, false), (7, false)] {
        let mut input = InputHandler::default();
        input.queue_event(InputEvent::RemotePlayerUpdated {
            player: PlayerId(seat),
            action_mask: input::REMOTE_ACTION_1,
            move_x: 0.0,
            move_y: 0.0,
        });
        input.process_queued_events();
        let players = InputSettings::default();
        assert_eq!(crate::menu_input::MenuInput::read_first_seats(&input, CLASSIC_SEATS).confirm, is_heard);
        assert_eq!(players.just_activated_first(CLASSIC_SEATS, GameAction::Action1, &input), is_heard);
        assert!(crate::menu_input::MenuInput::read(&input).confirm);
    }
}

#[test]
fn is_held_across_aim_release_routes_local_and_remote_seats() {
    let mut room = Room::new(2);
    room.frame(&[InputEvent::RemoteSeatsChanged { seat_mask: 0b10 }], FRAME, true);
    room.frame(&[InputEvent::RemotePlayerAxesUpdated {
        player: PlayerId::P2,
        action_mask: input::REMOTE_ACTION_AIM_HOLD | input::REMOTE_ACTION_1,
        move_x: 0.0,
        move_y: 0.0,
        aim_x: 0.0,
        aim_y: 1.0,
    }], FRAME, true);
    room.frame(&[InputEvent::RemotePlayerAxesUpdated {
        player: PlayerId::P2,
        action_mask: input::REMOTE_ACTION_1,
        move_x: 0.0,
        move_y: 0.0,
        aim_x: 0.0,
        aim_y: 0.0,
    }], FRAME, true);
    assert!(room.seats.is_held_across_aim_release(PlayerId::P2, GameAction::Action1, &room.input, &room.players));
    assert!(!room.seats.just_activated_after_aim_release(PlayerId::P2, GameAction::Action1, &room.input, &room.players));
    assert!(!room.seats.is_held_across_aim_release(PlayerId::P1, GameAction::Action1, &room.input, &room.players));
}

#[test]
fn is_combined_hold_continuous_routes_remote_and_local_overlapping_handoffs() {
    let mut room = Room::new(2);
    room.frame(&[InputEvent::RemoteSeatsChanged { seat_mask: 0b10 }], FRAME, true);
    room.frame(&[InputEvent::RemotePlayerAxesUpdated {
        player: PlayerId::P2,
        action_mask: input::REMOTE_ACTION_AIM_HOLD | input::REMOTE_ACTION_1,
        move_x: 0.0,
        move_y: 0.0,
        aim_x: 0.0,
        aim_y: 1.0,
    }], FRAME, true);
    room.frame(&[
        InputEvent::RemotePlayerAxesUpdated {
            player: PlayerId::P2,
            action_mask: input::REMOTE_ACTION_1,
            move_x: 0.0,
            move_y: 0.0,
            aim_x: 0.0,
            aim_y: 0.0,
        },
        InputEvent::RemotePlayerAxesUpdated {
            player: PlayerId::P2,
            action_mask: input::REMOTE_ACTION_AIM_HOLD | input::REMOTE_ACTION_1,
            move_x: 0.0,
            move_y: 0.0,
            aim_x: 1.0,
            aim_y: 0.0,
        },
        InputEvent::RemotePlayerAxesUpdated {
            player: PlayerId::P2,
            action_mask: input::REMOTE_ACTION_AIM_HOLD,
            move_x: 0.0,
            move_y: 0.0,
            aim_x: 1.0,
            aim_y: 0.0,
        },
    ], FRAME, false);
    assert!(room.seats.is_combined_hold_continuous(PlayerId::P2, GameAction::Action1, &room.input, &room.players));
    assert!(!room.seats.is_combined_hold_continuous(PlayerId::P1, GameAction::Action1, &room.input, &room.players));
}

#[test]
fn combined_hold_release_aim_matches_between_local_and_remote_seats_for_diagonal_releases() {
    let aim_actions = [
        GameAction::Custom(0),
        GameAction::Custom(1),
        GameAction::Custom(2),
        GameAction::Custom(3),
    ];
    let [aim_left, _, _, aim_up] = input::REMOTE_ACTION_CUSTOM;
    let check_sequence = |sequence: &[u32], expected: Vec2| {
        let mut remote_room = Room::new(2);
        remote_room.frame(&[InputEvent::RemoteSeatsChanged { seat_mask: 0b10 }], FRAME, true);
        remote_room.frame(&[InputEvent::RemotePlayerUpdated {
            player: PlayerId::P2,
            action_mask: input::REMOTE_ACTION_1 | aim_left | aim_up,
            move_x: 0.0,
            move_y: 0.0,
        }], FRAME, true);
        let events: Vec<InputEvent> = sequence
            .iter()
            .map(|&mask| InputEvent::RemotePlayerUpdated {
                player: PlayerId::P2,
                action_mask: mask,
                move_x: 0.0,
                move_y: 0.0,
            })
            .collect();
        remote_room.frame(&events, FRAME, false);
        let remote_aim = remote_room.seats.combined_hold_release_aim(
            PlayerId::P2,
            GameAction::Action1,
            aim_actions,
            0.5,
            &remote_room.input,
            &remote_room.players,
        ).expect("remote aim");

        let mut local_room = Room::new(2);
        local_room.frame(&[InputEvent::RemotePlayerUpdated {
            player: PlayerId::P1,
            action_mask: input::REMOTE_ACTION_1 | aim_left | aim_up,
            move_x: 0.0,
            move_y: 0.0,
        }], FRAME, true);
        let local_events: Vec<InputEvent> = sequence
            .iter()
            .map(|&mask| InputEvent::RemotePlayerUpdated {
                player: PlayerId::P1,
                action_mask: mask,
                move_x: 0.0,
                move_y: 0.0,
            })
            .collect();
        local_room.frame(&local_events, FRAME, false);
        let local_aim = local_room.seats.combined_hold_release_aim(
            PlayerId::P1,
            GameAction::Action1,
            aim_actions,
            0.5,
            &local_room.input,
            &local_room.players,
        ).expect("local aim");

        assert!((remote_aim - expected).length() < 1e-4, "remote {remote_aim:?} != {expected:?}");
        assert!((local_aim - expected).length() < 1e-4, "local {local_aim:?} != {expected:?}");
    };

    check_sequence(
        &[input::REMOTE_ACTION_1 | aim_up, input::REMOTE_ACTION_1, 0],
        Vec2::new(-1.0, 1.0).normalize(),
    );
    check_sequence(
        &[input::REMOTE_ACTION_1 | aim_up, aim_up],
        Vec2::new(0.0, 1.0),
    );
}

#[test]
fn a_guests_interruption_ignores_the_hosts_held_enter_key() {
    let mut room = Room::new(4);
    let player = PlayerId::P2;
    room.frame(&[
        InputEvent::RemoteSeatsChanged { seat_mask: 2 },
        InputEvent::KeyPressed(KeyCode::Enter),
        InputEvent::RemotePlayerUpdated { player, action_mask: input::REMOTE_ACTION_1, move_x: 0.0, move_y: 0.0 },
    ], FRAME, true);
    assert!(!room.seats.is_local(player));
    room.frame(&[], 1.0, false);
    assert!(room.seats.hold_interrupted(player, GameAction::Action1, &room.input, &room.players));
    room.frame(&[], FRAME, false);
    assert!(!room.seats.hold_interrupted(player, GameAction::Action1, &room.input, &room.players));
}
