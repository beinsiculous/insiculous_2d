use super::*;
use crate::chaos_mode::ChaosMode;
use crate::chaos_theme::ChaosTheme;
use crate::game::Game;
use crate::game_config::GameConfig;
use crate::settings_menu::{ActionLabel, SettingsDescriptor};
use crate::test_support::{frame, GameHarness};
use input::{GamepadButton, InputEvent};
use winit::event::MouseButton;
use winit::keyboard::KeyCode;

/// Window size shared by every test — the menu window centers in it.
const WIN: Vec2 = Vec2::new(800.0, 600.0);

fn setup() -> (PauseMenu, InputSettings, InputHandler) {
    (PauseMenu::new(), InputSettings::default_two_player(), InputHandler::new())
}

/// Pause with Escape and release it, so the menu is open and browsing.
fn open_paused(pause: &mut PauseMenu, settings: &InputSettings, input: &mut InputHandler) {
    frame(input, &[InputEvent::KeyPressed(KeyCode::Escape)]);
    pause.update(settings, input, WIN);
    frame(input, &[InputEvent::KeyReleased(KeyCode::Escape)]);
    pause.update(settings, input, WIN);
    assert!(pause.is_active(), "setup: the menu is open");
}

#[test]
fn menu_edge_pauses_and_the_same_button_resumes_from_keyboard_or_any_pad() {
    let (mut pause, settings, mut input) = setup();
    frame(&mut input, &[InputEvent::KeyPressed(KeyCode::Escape)]);
    assert_eq!(pause.update(&settings, &input, WIN), PauseAction::Idle);
    assert!(pause.is_active());

    frame(&mut input, &[]);
    assert_eq!(pause.update(&settings, &input, WIN), PauseAction::Idle);
    assert!(pause.is_active(), "a held Escape is not a second edge");

    frame(&mut input, &[InputEvent::KeyReleased(KeyCode::Escape)]);
    pause.update(&settings, &input, WIN);
    frame(&mut input, &[InputEvent::KeyPressed(KeyCode::Escape)]);
    assert_eq!(pause.update(&settings, &input, WIN), PauseAction::Resumed);
    assert!(!pause.is_active());

    frame(&mut input, &[InputEvent::KeyReleased(KeyCode::Escape)]);
    pause.update(&settings, &input, WIN);
    frame(&mut input, &[InputEvent::GamepadButtonPressed(1, GamepadButton::Start)]);
    assert_eq!(pause.update(&settings, &input, WIN), PauseAction::Idle);
    assert!(pause.is_active());
    frame(&mut input, &[InputEvent::GamepadButtonReleased(1, GamepadButton::Start)]);
    pause.update(&settings, &input, WIN);
    frame(&mut input, &[InputEvent::GamepadButtonPressed(0, GamepadButton::Start)]);
    assert_eq!(pause.update(&settings, &input, WIN), PauseAction::Resumed);

    frame(
        &mut input,
        &[
            InputEvent::GamepadButtonReleased(0, GamepadButton::Start),
            InputEvent::KeyPressed(KeyCode::Escape),
        ],
    );
    pause.update(&settings, &input, WIN);
    frame(
        &mut input,
        &[
            InputEvent::KeyReleased(KeyCode::Escape),
            InputEvent::GamepadButtonPressed(0, GamepadButton::B),
        ],
    );
    assert_eq!(pause.update(&settings, &input, WIN), PauseAction::Resumed);
}

#[test]
fn confirm_executes_the_highlighted_row_wraps_and_reopens_at_resume() {
    for (downs, expected) in [
        (0, PauseAction::Resumed),
        (1, PauseAction::Restart),
        (2, PauseAction::QuitToTitle),
        (3, PauseAction::ExitGame),
    ] {
        let (mut pause, settings, mut input) = setup();
        open_paused(&mut pause, &settings, &mut input);

        for _ in 0..downs {
            frame(&mut input, &[InputEvent::KeyPressed(KeyCode::KeyS)]);
            assert_eq!(pause.update(&settings, &input, WIN), PauseAction::Idle);
            frame(&mut input, &[InputEvent::KeyReleased(KeyCode::KeyS)]);
            pause.update(&settings, &input, WIN);
        }

        frame(&mut input, &[InputEvent::KeyPressed(KeyCode::Space)]);
        assert_eq!(pause.update(&settings, &input, WIN), expected, "{downs} downs");
        assert!(!pause.is_active(), "every confirm unpauses");
    }

    let (mut pause, settings, mut input) = setup();
    open_paused(&mut pause, &settings, &mut input);
    frame(&mut input, &[InputEvent::KeyPressed(KeyCode::KeyW)]);
    pause.update(&settings, &input, WIN);
    frame(
        &mut input,
        &[
            InputEvent::KeyReleased(KeyCode::KeyW),
            InputEvent::KeyPressed(KeyCode::Space),
        ],
    );
    assert_eq!(pause.update(&settings, &input, WIN), PauseAction::ExitGame);

    frame(
        &mut input,
        &[
            InputEvent::KeyReleased(KeyCode::Space),
            InputEvent::KeyPressed(KeyCode::Escape),
        ],
    );
    pause.update(&settings, &input, WIN);
    frame(
        &mut input,
        &[
            InputEvent::KeyReleased(KeyCode::Escape),
            InputEvent::KeyPressed(KeyCode::Space),
        ],
    );
    assert_eq!(pause.update(&settings, &input, WIN), PauseAction::Resumed);
}

#[test]
fn click_on_a_row_executes_it_hover_moves_the_highlight_and_stray_clicks_do_nothing() {
    let (mut pause, settings, mut input) = setup();
    open_paused(&mut pause, &settings, &mut input);

    frame(&mut input, &[InputEvent::MouseMoved(0.0, 0.0)]);
    pause.update(&settings, &input, WIN);

    let panel = PauseMenu::panel("", WIN);
    let row2 = panel.row_rect(2);
    frame(
        &mut input,
        &[InputEvent::MouseMoved(
            row2.x + row2.width / 2.0,
            row2.y + row2.height / 2.0,
        )],
    );
    assert_eq!(pause.update(&settings, &input, WIN), PauseAction::Idle);

    frame(&mut input, &[InputEvent::KeyPressed(KeyCode::Space)]);
    assert_eq!(pause.update(&settings, &input, WIN), PauseAction::QuitToTitle);

    frame(
        &mut input,
        &[
            InputEvent::KeyReleased(KeyCode::Space),
            InputEvent::KeyPressed(KeyCode::Escape),
        ],
    );
    pause.update(&settings, &input, WIN);
    frame(
        &mut input,
        &[
            InputEvent::KeyReleased(KeyCode::Escape),
            InputEvent::MouseMoved(10.0, 10.0),
            InputEvent::MouseButtonPressed(MouseButton::Left),
        ],
    );
    assert_eq!(pause.update(&settings, &input, WIN), PauseAction::Idle);
    assert!(pause.is_active(), "stray clicks don't unpause");

    let row1 = panel.row_rect(1);
    frame(
        &mut input,
        &[
            InputEvent::MouseButtonReleased(MouseButton::Left),
            InputEvent::MouseMoved(row1.x + 4.0, row1.y + row1.height / 2.0),
            InputEvent::MouseButtonPressed(MouseButton::Left),
        ],
    );
    assert_eq!(pause.update(&settings, &input, WIN), PauseAction::Restart);
    assert!(!pause.is_active());
}

#[test]
fn time_scale_is_zero_only_while_paused() {
    let (mut pause, settings, mut input) = setup();
    assert_eq!(pause.time_scale(), 1.0);

    frame(&mut input, &[InputEvent::KeyPressed(KeyCode::Escape)]);
    pause.update(&settings, &input, WIN);
    assert_eq!(pause.time_scale(), 0.0);

    frame(&mut input, &[InputEvent::KeyReleased(KeyCode::Escape)]);
    pause.update(&settings, &input, WIN);
    frame(&mut input, &[InputEvent::KeyPressed(KeyCode::Escape)]);
    pause.update(&settings, &input, WIN);
    assert_eq!(pause.time_scale(), 1.0);
}

#[test]
fn draw_labeled_renders_the_supplied_title_items_and_hint_in_selection_order() {
    let labels = PauseMenuLabels {
        title: "PAUSA",
        items: ["Continuar", "Reiniciar", "Al título", "Salir"],
        hint: "ESC continúa",
    };
    let style = MenuStyle::from_theme(&ChaosTheme::for_mode(ChaosMode::Normal));
    let mut ui = UIContext::new();
    ui.begin_frame(&InputHandler::new(), WIN);

    PauseMenu::new().draw_labeled(&mut ui, WIN, &style, &labels);
    ui.end_frame();

    let drawn: Vec<String> = ui
        .draw_list()
        .commands()
        .iter()
        .filter_map(|command| match command {
            ui::DrawCommand::TextPlaceholder { text, .. } => Some(text.clone()),
            ui::DrawCommand::Text { data, .. } => Some(data.text.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        drawn,
        ["PAUSA", "▶ Continuar", "Reiniciar", "Al título", "Salir", "ESC continúa"],
        "title, the four items in selection order (the highlighted one behind the ▶ cursor), then the hint"
    );
}

struct PauseSettingsHarnessGame {
    pause: PauseMenu,
    last_action: PauseAction,
    modal_active_last_frame: bool,
}

impl PauseSettingsHarnessGame {
    fn new() -> Self {
        let descriptor = SettingsDescriptor::new().with_action(ActionLabel::new(
            GameAction::Action1,
            "settings.action.fire",
            "Fire",
        ));
        Self {
            pause: PauseMenu::with_settings(descriptor),
            last_action: PauseAction::Idle,
            modal_active_last_frame: false,
        }
    }
}

impl Game for PauseSettingsHarnessGame {
    fn update(&mut self, ctx: &mut GameContext) {
        self.last_action = self.pause.update_with_settings(ctx);
        ctx.time_scale = self.pause.time_scale();
        self.modal_active_last_frame = ctx.is_modal_input_active();
        if self.pause.is_active() {
            let style = MenuStyle::from_theme(&ChaosTheme::for_mode(ctx.chaos_mode));
            self.pause.draw_with_settings(ctx, &style);
        }
    }
}

#[test]
fn pause_with_settings_opens_embedded_settings_and_keeps_emergency_escape_entry() {
    let mut harness = GameHarness::new(PauseSettingsHarnessGame::new(), GameConfig::new("Pause Test"));
    // Even if Menu binding were cleared manually, Escape still pauses.
    harness.context(|_, ctx| {
        if let Some(p1) = ctx.players.player_mut(input::PlayerId::P1) {
            p1.unbind(GameAction::Menu, &input::PlayerSource::Keyboard(KeyCode::Escape));
        }
    });

    harness.step(1.0 / 60.0, &[InputEvent::KeyPressed(KeyCode::Escape)]);
    assert!(harness.game().pause.is_active());
    assert!(harness.game().modal_active_last_frame);
    harness.step(1.0 / 60.0, &[InputEvent::KeyReleased(KeyCode::Escape)]);

    // Move down once to Settings and press Enter.
    harness.step(1.0 / 60.0, &[InputEvent::KeyPressed(KeyCode::ArrowDown)]);
    harness.step(1.0 / 60.0, &[InputEvent::KeyReleased(KeyCode::ArrowDown)]);
    harness.step(1.0 / 60.0, &[InputEvent::KeyPressed(KeyCode::Enter)]);
    assert!(harness.game().pause.is_active());
    assert!(harness.game().pause.settings_open());
    harness.step(1.0 / 60.0, &[InputEvent::KeyReleased(KeyCode::Enter)]);

    // Escape closes Settings back to Pause (stays paused), second Escape resumes.
    harness.step(1.0 / 60.0, &[InputEvent::KeyPressed(KeyCode::Escape)]);
    assert!(harness.game().pause.is_active());
    assert!(!harness.game().pause.settings_open());
    harness.step(1.0 / 60.0, &[InputEvent::KeyReleased(KeyCode::Escape)]);

    harness.step(1.0 / 60.0, &[InputEvent::KeyPressed(KeyCode::Escape)]);
    assert!(!harness.game().pause.is_active());
    assert_eq!(harness.game().last_action, PauseAction::Resumed);
}

#[test]
fn pause_with_settings_ignores_remote_party_room_menu_press() {
    let mut harness = GameHarness::new(
        PauseSettingsHarnessGame::new(),
        GameConfig::new("Pause Remote Isolation"),
    );
    harness.step(
        1.0 / 60.0,
        &[InputEvent::RemotePlayerUpdated {
            player: input::PlayerId::P1,
            action_mask: input::REMOTE_ACTION_MENU,
            move_x: 0.0,
            move_y: 0.0,
        }],
    );
    assert!(
        !harness.game().pause.is_active(),
        "remote Party Room controller must not open local-only pause overlay"
    );
}

#[test]
fn choosing_exit_stays_paused_and_a_menu_without_match_rows_reaches_it_after_settings() {
    let mut game = PauseSettingsHarnessGame::new();
    game.pause = PauseMenu::with_settings(SettingsDescriptor::new()).without_match_rows();
    let mut harness = GameHarness::new(game, GameConfig::new("Pause Exit"));
    for key in [KeyCode::Escape, KeyCode::ArrowDown, KeyCode::ArrowDown, KeyCode::Enter] {
        harness.step(1.0 / 60.0, &[InputEvent::KeyPressed(key)]);
        if key != KeyCode::Enter {
            harness.step(1.0 / 60.0, &[InputEvent::KeyReleased(key)]);
        }
    }
    assert_eq!(harness.game().last_action, PauseAction::ExitGame);
    assert!(harness.game().pause.is_active());
}

#[test]
fn the_settings_pause_window_fits_a_short_view_and_every_row_is_drawn_where_the_mouse_takes_it() {
    for (width, height) in [(220, 120), (320, 160), (800, 600)] {
        let config = GameConfig { width, height, ..GameConfig::new("Short pause") };
        let mut harness = GameHarness::new(PauseSettingsHarnessGame::new(), config);
        harness.step(1.0 / 60.0, &[InputEvent::KeyPressed(KeyCode::Escape)]);
        harness.step(1.0 / 60.0, &[InputEvent::KeyReleased(KeyCode::Escape), InputEvent::MouseMoved(1.0, 1.0)]);

        let bounds = Rect::new(0.0, 0.0, width as f32, height as f32);
        let panel = PauseMenu::panel_in("PAUSED", bounds, 5);
        let window = panel.panel_rect();
        assert!(window.y >= 0.0 && window.bottom() <= bounds.height, "{width}x{height}: {window:?}");
        let exit = panel.row_rect(4);
        let drawn = harness.ui_commands().iter().find_map(|command| match command {
            ui::DrawCommand::Text { data, .. } if data.text == "Exit Game" => Some(data.position),
            ui::DrawCommand::TextPlaceholder { text, position, .. } if text == "Exit Game" => Some(*position),
            _ => None,
        });
        let drawn = drawn.unwrap_or_else(|| panic!("{width}x{height}: Exit Game is drawn"));
        assert!((exit.y..=exit.bottom()).contains(&drawn.y), "{width}x{height}: {drawn} in {exit:?}");

        let pointer = exit.center();
        harness.step(1.0 / 60.0, &[InputEvent::MouseMoved(pointer.x, pointer.y), InputEvent::MouseButtonPressed(MouseButton::Left)]);
        assert_eq!(harness.game().last_action, PauseAction::ExitGame, "{width}x{height}");
    }
}

#[test]
fn the_plain_pause_window_fits_a_short_view_and_takes_no_mouse_in_one_with_no_room() {
    let short = Vec2::new(320.0, 120.0);
    let panel = PauseMenu::panel("PAUSED", short);
    let window = panel.panel_rect();
    assert!(window.y >= 0.0 && window.bottom() <= short.y, "{window:?}");
    for row in 0..4 {
        assert_eq!(panel.row_at(panel.row_rect(row).center()), Some(row as u8));
    }

    let style = MenuStyle::from_theme(&ChaosTheme::for_mode(ChaosMode::Normal));
    for height in [0.0, 6.0] {
        let view = Vec2::new(320.0, height);
        let panel = PauseMenu::panel("PAUSED", view);
        assert_eq!(panel.row_at(panel.row_rect(3).center()), None);
        let mut ui = UIContext::new();
        ui.begin_frame(&InputHandler::new(), view);
        PauseMenu::new().draw_labeled(&mut ui, view, &style, &PauseMenuLabels::default());
        ui.end_frame();
        let has_text = ui.draw_list().commands().iter().any(|command| {
            matches!(command, ui::DrawCommand::Text { .. } | ui::DrawCommand::TextPlaceholder { .. })
        });
        assert!(!has_text, "no row is drawn at no height");
    }
}

#[cfg(feature = "player-menu")]
#[test]
fn a_mode_without_outfits_leaves_the_players_row_out_and_the_next_mode_has_it_back() {
    let mut pause = PauseMenu::new().with_players();
    let offered = pause.items.clone();
    assert_eq!(offered[1], PauseItem::Players);
    pause.offer_players(false);
    assert_eq!(pause.items, PauseMenu::new().items);
    pause.offer_players(false);
    pause.offer_players(true);
    pause.offer_players(true);
    assert_eq!(pause.items, offered);
}
