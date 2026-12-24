use glam::Vec2;
use input::{
    GameAction, GamepadButton, InputEvent, PlayerId, PlayerSource, REMOTE_ACTION_1,
    REMOTE_ACTION_MOVE_DOWN,
};
use ui::{Rect, UiLayer};
use winit::event::MouseButton;
use winit::keyboard::KeyCode;

use crate::chaos_mode::ChaosMode;
use crate::chaos_theme::ChaosTheme;
use crate::contexts::GameContext;
use crate::game::Game;
use crate::game_config::GameConfig;
use crate::menu_panel::MenuStyle;
use crate::test_support::GameHarness;
use crate::user_settings::{CombinedSaveStatus, ScreenShakeLevel};

use super::descriptor::{
    ActionLabel, CustomSettingOption, CustomSettingSpec, SettingsDescriptor, SettingsTab,
};
use super::layout::SettingsLayout;
use super::rows::format_save_status;
use super::{SettingsMenu, SettingsMenuUpdate};

struct SettingsTestGame {
    menu: SettingsMenu,
    last_update: SettingsMenuUpdate,
    block_above_modal: Option<Rect>,
    custom_bounds: Option<Rect>,
}

impl SettingsTestGame {
    fn new(descriptor: SettingsDescriptor) -> Self {
        let mut menu = SettingsMenu::new(descriptor);
        menu.open();
        Self {
            menu,
            last_update: SettingsMenuUpdate::default(),
            block_above_modal: None,
            custom_bounds: None,
        }
    }
}

impl Game for SettingsTestGame {
    fn update(&mut self, ctx: &mut GameContext) {
        if let Some(bounds) = self.custom_bounds {
            ctx.clip_engine_ui(bounds);
        }
        if let Some(blocker) = self.block_above_modal {
            ctx.ui.begin_overlay_in(UiLayer::DragGhost, blocker);
            ctx.ui.end_overlay();
        }
        self.last_update = self.menu.update(ctx);
        let style = MenuStyle::from_theme(&ChaosTheme::for_mode(ChaosMode::Normal));
        #[cfg(feature = "player-menu")]
        ctx.ui.set_menu_selection("PAUSED", "Settings");
        self.menu.draw_in_context(ctx, &style);
    }
}

pub(super) fn sample_descriptor() -> SettingsDescriptor {
    SettingsDescriptor::new()
        .with_player_count(2)
        .with_action(ActionLabel::new(
            GameAction::MoveUp,
            "settings.action.up",
            "Move Up",
        ))
        .with_action(ActionLabel::new(
            GameAction::MoveDown,
            "settings.action.down",
            "Move Down",
        ))
        .with_action(ActionLabel::new(
            GameAction::Action1,
            "settings.action.fire",
            "Fire",
        ))
        .with_custom_setting(CustomSettingSpec::toggle(
            "auto_fire",
            "settings.custom.auto_fire",
            "Auto Fire",
            false,
        ))
        .with_custom_setting(CustomSettingSpec::int_range(
            "starting_lives",
            "settings.custom.lives",
            "Starting Lives",
            1,
            5,
            1,
            3,
        ))
        .with_custom_setting(CustomSettingSpec::cycle(
            "difficulty",
            "settings.custom.difficulty",
            "Difficulty",
            vec![
                CustomSettingOption::new("easy", "settings.diff.easy", "Easy"),
                CustomSettingOption::new("hard", "settings.diff.hard", "Hard"),
            ],
            "easy",
        ))
}

fn tap_key(harness: &mut GameHarness<SettingsTestGame>, key: KeyCode) {
    harness.step(1.0 / 60.0, &[InputEvent::KeyPressed(key)]);
    harness.step(1.0 / 60.0, &[InputEvent::KeyReleased(key)]);
}

fn drawn_texts(harness: &GameHarness<SettingsTestGame>) -> Vec<String> {
    harness
        .ui_commands()
        .iter()
        .filter_map(|command| match command {
            ui::DrawCommand::TextPlaceholder { text, .. } => Some(text.clone()),
            ui::DrawCommand::Text { data, .. } => Some(data.text.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn audio_visual_and_per_game_override_controls_update_settings_and_apply_live() {
    let dir = std::env::temp_dir().join(format!(
        "insiculous_settings_menu_av_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let mut config = GameConfig::new("Settings Menu AV");
    config.studio_settings_path = Some(dir.join("studio.json").to_string_lossy().into_owned());
    config.game_settings_path = Some(dir.join("game.json").to_string_lossy().into_owned());

    let mut harness = GameHarness::new(SettingsTestGame::new(sample_descriptor()), config);
    harness.step(1.0 / 60.0, &[]);

    // Audio tab row 0 is Per-Game A/V Overrides; enable it with Enter.
    tap_key(&mut harness, KeyCode::Enter);
    harness.context(|_, ctx| {
        assert!(ctx.settings.uses_game_av_overrides());
        #[cfg(feature = "player-menu")]
        assert!(ctx.ui.menu_selection().contains("Per-Game A/V Overrides"));
    });

    // Move down to Master Volume (row 1) and step left twice (-10%).
    tap_key(&mut harness, KeyCode::ArrowDown);
    tap_key(&mut harness, KeyCode::ArrowLeft);
    tap_key(&mut harness, KeyCode::ArrowLeft);
    harness.context(|_, ctx| {
        #[cfg(feature = "player-menu")]
        assert_eq!(ctx.ui.menu_selection(), "Audio. Master Volume. 90%");
        assert!((ctx.settings.effective().master_volume - 0.90).abs() < 0.01);
        assert!((ctx.settings.studio().master_volume - 1.0).abs() < 0.01);
    });

    // Switch to Visual tab with Tab; step down to Screen Shake and cycle to Reduced.
    tap_key(&mut harness, KeyCode::Tab);
    assert_eq!(harness.game().menu.active_tab(), SettingsTab::Visual);
    // Rows: 0=Overrides, 1=Bloom, 2=BloomIntensity, 3=ScreenShake
    tap_key(&mut harness, KeyCode::ArrowDown);
    tap_key(&mut harness, KeyCode::ArrowDown);
    tap_key(&mut harness, KeyCode::ArrowDown);
    tap_key(&mut harness, KeyCode::ArrowRight);
    harness.context(|_, ctx| {
        assert_eq!(ctx.settings.effective().screen_shake, ScreenShakeLevel::Reduced);
        assert!((ctx.settings.screen_shake_multiplier() - 0.5).abs() < 0.01);
    });

    // Disable bloom on Visual tab (row 1).
    tap_key(&mut harness, KeyCode::ArrowUp);
    tap_key(&mut harness, KeyCode::ArrowUp);
    tap_key(&mut harness, KeyCode::Enter);
    harness.context(|_, ctx| {
        assert!(!ctx.settings.effective().bloom_enabled);
    });

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn gameplay_language_switch_applies_locale_immediately_and_updates_custom_settings() {
    let mut harness = GameHarness::new(
        SettingsTestGame::new(sample_descriptor()),
        GameConfig::new("Settings Menu Gameplay"),
    );
    harness.context(|_, ctx| {
        ctx.strings.insert_locale_source(
            "en",
            r#"LocaleFile(version: 1, display_name: "English", strings: {"settings.title": "SETTINGS"})"#,
        );
        ctx.strings.insert_locale_source(
            "pirate",
            r#"LocaleFile(version: 1, display_name: "Pirate", strings: {"settings.title": "SHIP RIGGIN'"})"#,
        );
        ctx.strings.set_locale("en");
    });
    harness.step(1.0 / 60.0, &[]);

    // Shift+Tab from Audio wraps directly to Gameplay.
    harness.step(
        1.0 / 60.0,
        &[
            InputEvent::KeyPressed(KeyCode::ShiftLeft),
            InputEvent::KeyPressed(KeyCode::Tab),
        ],
    );
    harness.step(
        1.0 / 60.0,
        &[
            InputEvent::KeyReleased(KeyCode::Tab),
            InputEvent::KeyReleased(KeyCode::ShiftLeft),
        ],
    );
    assert_eq!(harness.game().menu.active_tab(), SettingsTab::Gameplay);

    // Row 0 is Language; press Right -> switches to pirate immediately and sets locale_changed.
    harness.step(1.0 / 60.0, &[InputEvent::KeyPressed(KeyCode::ArrowRight)]);
    assert!(harness.game().last_update.locale_changed);
    harness.context(|_, ctx| {
        assert_eq!(ctx.strings.current_locale(), "pirate");
        assert_eq!(
            ctx.settings.studio().preferred_locale.as_deref(),
            Some("pirate")
        );
    });
    assert!(drawn_texts(&harness).iter().any(|text| text == "SHIP RIGGIN'"));
    harness.step(1.0 / 60.0, &[InputEvent::KeyReleased(KeyCode::ArrowRight)]);

    // Row 1: Auto Fire toggle; Row 2: Starting Lives int range; Row 3: Difficulty cycle.
    tap_key(&mut harness, KeyCode::ArrowDown);
    tap_key(&mut harness, KeyCode::Enter);
    tap_key(&mut harness, KeyCode::ArrowDown);
    tap_key(&mut harness, KeyCode::ArrowRight);
    tap_key(&mut harness, KeyCode::ArrowDown);
    tap_key(&mut harness, KeyCode::ArrowRight);
    harness.context(|_, ctx| {
        assert!(ctx.settings.custom_bool("auto_fire", false));
        assert_eq!(ctx.settings.custom_int("starting_lives", 3), 4);
        assert_eq!(ctx.settings.custom_text("difficulty", "easy"), "hard");
    });
}

#[test]
fn controls_capture_binds_keyboard_and_b_button_and_cancels_cleanly_on_escape() {
    let mut harness = GameHarness::new(
        SettingsTestGame::new(sample_descriptor()),
        GameConfig::new("Settings Menu Controls"),
    );
    harness.step(1.0 / 60.0, &[]);

    // Tab twice: Audio -> Visual -> Controls.
    tap_key(&mut harness, KeyCode::Tab);
    tap_key(&mut harness, KeyCode::Tab);
    assert_eq!(harness.game().menu.active_tab(), SettingsTab::Controls);

    // Controls rows: 0=Player, 1=Gamepad, 2=PauseReadOnly, 3=MoveUp, 4=MoveDown, 5=Fire.
    for _ in 0..3 {
        tap_key(&mut harness, KeyCode::ArrowDown);
    }

    // Arm capture for MoveUp with Enter (must NOT capture Enter itself).
    tap_key(&mut harness, KeyCode::Enter);
    assert!(harness.game().menu.is_capturing());

    #[cfg(feature = "player-menu")]
    harness.context(|_, ctx| {
        let label = ctx.ui.menu_selection();
        assert!(label.contains("Move Up") && label.contains("Press input"), "{label}");
    });

    // Cancel capture with Escape: exits capture WITHOUT closing SettingsMenu.
    tap_key(&mut harness, KeyCode::Escape);
    assert!(!harness.game().menu.is_capturing());
    assert!(harness.game().menu.is_open());

    // Re-arm capture for MoveUp and bind KeyQ.
    tap_key(&mut harness, KeyCode::Enter);
    assert!(harness.game().menu.is_capturing());
    tap_key(&mut harness, KeyCode::KeyQ);
    assert!(!harness.game().menu.is_capturing());
    harness.context(|_, ctx| {
        let bindings = ctx.players.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveUp);
        assert!(bindings.contains(&PlayerSource::Keyboard(KeyCode::KeyQ)));
    });

    // Move to Fire (row 5), arm capture, and bind GamepadButton::B (must bind, not cancel).
    tap_key(&mut harness, KeyCode::ArrowDown);
    tap_key(&mut harness, KeyCode::ArrowDown);
    tap_key(&mut harness, KeyCode::Enter);
    assert!(harness.game().menu.is_capturing());
    harness.step(
        1.0 / 60.0,
        &[InputEvent::GamepadButtonPressed(0, GamepadButton::B)],
    );
    harness.step(
        1.0 / 60.0,
        &[InputEvent::GamepadButtonReleased(0, GamepadButton::B)],
    );
    assert!(!harness.game().menu.is_capturing());
    assert!(harness.game().menu.is_open());
    harness.context(|_, ctx| {
        let bindings = ctx.players.player(PlayerId::P1).expect("P1").bindings(GameAction::Action1);
        assert!(bindings.contains(&PlayerSource::PadButton(GamepadButton::B)));
    });
}

#[test]
fn a_fixed_control_is_refused_as_a_binding_and_the_banner_says_what_it_does() {
    let right_button = PlayerSource::Mouse(MouseButton::Right);
    let descriptor = sample_descriptor().with_fixed_control(right_button, "test.bite", "Bite");
    let mut harness = GameHarness::new(SettingsTestGame::new(descriptor), GameConfig::new("Fixed Control"));
    harness.step(1.0 / 60.0, &[]);
    tap_key(&mut harness, KeyCode::Tab);
    tap_key(&mut harness, KeyCode::Tab);
    for _ in 0..3 {
        tap_key(&mut harness, KeyCode::ArrowDown);
    }
    let before = harness.context(|_, ctx| ctx.players.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveUp).to_vec());

    tap_key(&mut harness, KeyCode::Enter);
    assert!(harness.game().menu.is_capturing());
    harness.step(1.0 / 60.0, &[InputEvent::MouseButtonPressed(MouseButton::Right)]);

    assert!(!harness.game().menu.is_capturing());
    let banner = harness.game().menu.banner.as_ref().expect("the refusal is said");
    assert!(banner.is_warning);
    assert_eq!(banner.text, "RMB is fixed to Bite");
    let after = harness.context(|_, ctx| ctx.players.player(PlayerId::P1).expect("P1").bindings(GameAction::MoveUp).to_vec());
    assert_eq!(after, before);
}

#[test]
fn protected_corrupt_slot_stays_read_only_until_explicit_replace() {
    let dir = std::env::temp_dir().join(format!(
        "insiculous_settings_menu_protected_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let studio_path = dir.join("studio.json");
    std::fs::write(&studio_path, r#"{"version": 99, "master_volume": 0.5}"#).expect("write v99");

    let mut config = GameConfig::new("Protected Slot");
    config.studio_settings_path = Some(studio_path.to_string_lossy().into_owned());

    let mut harness = GameHarness::new(SettingsTestGame::new(sample_descriptor()), config);
    harness.step(1.0 / 60.0, &[]);

    harness.context(|_, ctx| {
        assert!(matches!(
            ctx.settings.combined_save_status(),
            CombinedSaveStatus::ProtectedReadOnly(_)
        ));
    });
    assert!(drawn_texts(&harness)
        .iter()
        .any(|text| text.contains("Reset / Replace File")));

    // Row 0 when protected is ReplaceProtectedFiles: press Enter to authorize replacement.
    tap_key(&mut harness, KeyCode::Enter);
    harness.step(1.0 / 60.0, &[]);
    harness.context(|_, ctx| {
        assert!(ctx.settings.studio_load_status().is_writable());
        assert_eq!(ctx.settings.combined_save_status(), CombinedSaveStatus::Saved);
    });

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn party_room_remote_input_and_higher_modal_blocker_cannot_drive_settings() {
    let mut harness = GameHarness::new(
        SettingsTestGame::new(sample_descriptor()),
        GameConfig::new("Isolation Test"),
    );
    harness.step(1.0 / 60.0, &[]);

    // Send remote Party Room down + confirm: must be completely ignored.
    harness.step(
        1.0 / 60.0,
        &[InputEvent::RemotePlayerUpdated {
            player: PlayerId::P1,
            action_mask: REMOTE_ACTION_MOVE_DOWN | REMOTE_ACTION_1,
            move_x: 0.0,
            move_y: -1.0,
        }],
    );
    assert_eq!(harness.game().menu.selected_row, 0);
    assert!(harness.game().menu.is_open());

    // Place a DragGhost blocker covering the entire window and click the Visual tab: must ignore.
    let layout = SettingsLayout::compute(Rect::new(0.0, 0.0, 800.0, 600.0), false, false, 5);
    let visual_tab = layout.tab_rects[SettingsTab::Visual.index()];
    let click_pos = Vec2::new(
        visual_tab.x + visual_tab.width * 0.5,
        visual_tab.y + visual_tab.height * 0.5,
    );
    harness.game_mut().block_above_modal = Some(Rect::new(0.0, 0.0, 800.0, 600.0));
    harness.step(
        1.0 / 60.0,
        &[
            InputEvent::MouseMoved(click_pos.x, click_pos.y),
            InputEvent::MouseButtonPressed(MouseButton::Left),
        ],
    );
    assert_eq!(harness.game().menu.active_tab(), SettingsTab::Audio);

    // Clear the blocker and click Visual tab again: switches cleanly.
    harness.game_mut().block_above_modal = None;
    harness.step(1.0 / 60.0, &[InputEvent::MouseButtonReleased(MouseButton::Left)]);
    harness.step(1.0 / 60.0, &[InputEvent::MouseButtonPressed(MouseButton::Left)]);
    assert_eq!(harness.game().menu.active_tab(), SettingsTab::Visual);
}

#[test]
fn layout_fits_standard_compact_and_tiny_viewports_and_scrolls_selection_into_view() {
    for (width, height, expect_compact) in [
        (800.0, 600.0, false),
        (480.0, 360.0, false),
        (320.0, 240.0, true),
        (220.0, 170.0, true),
    ] {
        let bounds = Rect::new(10.0, 20.0, width, height);
        let layout = SettingsLayout::compute(bounds, true, true, 12);
        assert_eq!(layout.compact, expect_compact, "{width}x{height}");
        assert!(layout.panel.x >= bounds.x - 0.01);
        assert!(layout.panel.y >= bounds.y - 0.01);
        assert!(layout.panel.x + layout.panel.width <= bounds.x + bounds.width + 0.01);
        assert!(layout.panel.y + layout.panel.height <= bounds.y + bounds.height + 0.01);
        assert!(layout.body_viewport.height > 0.0);

        let scrolled = layout.ensure_visible(11, 0.0, 12);
        let last_row = layout.row_rect(11, scrolled);
        assert!(last_row.y + last_row.height <= layout.body_viewport.y + layout.body_viewport.height + 0.5);

        // A scrolled-out row above the viewport must never hit-test.
        let top_out_of_view = Vec2::new(
            layout.body_viewport.x + 10.0,
            layout.body_viewport.y - 10.0,
        );
        assert_eq!(layout.row_at(top_out_of_view, scrolled, 12), None);
    }

    let strings = crate::localization::Strings::empty();
    assert_eq!(format_save_status(CombinedSaveStatus::Saved, &strings), "Saved");
    assert_eq!(format_save_status(CombinedSaveStatus::Saving, &strings), "Saving...");
    assert_eq!(format_save_status(CombinedSaveStatus::SessionOnly, &strings), "Session only");
    assert_eq!(
        format_save_status(CombinedSaveStatus::SaveFailed, &strings),
        "Save failed — retrying"
    );
}

#[test]
fn reset_all_preferences_resolves_against_config_default_locale_and_notifies() {
    let mut config = GameConfig::new("Default Pirate Locale");
    config.locale = "pirate".to_string();
    let mut harness = GameHarness::new(SettingsTestGame::new(sample_descriptor()), config);
    harness.context(|_, ctx| {
        ctx.strings.insert_locale_source(
            "en",
            r#"LocaleFile(version: 1, display_name: "English", strings: {"settings.title": "SETTINGS"})"#,
        );
        ctx.strings.insert_locale_source(
            "pirate",
            r#"LocaleFile(version: 1, display_name: "Pirate", strings: {"settings.title": "SHIP RIGGIN'"})"#,
        );
        ctx.strings.set_locale("pirate");
    });
    harness.step(1.0 / 60.0, &[]);

    // Switch to Gameplay tab (Shift+Tab from Audio), select English (row 0 -> Right).
    harness.step(
        1.0 / 60.0,
        &[
            InputEvent::KeyPressed(KeyCode::ShiftLeft),
            InputEvent::KeyPressed(KeyCode::Tab),
        ],
    );
    harness.step(
        1.0 / 60.0,
        &[
            InputEvent::KeyReleased(KeyCode::Tab),
            InputEvent::KeyReleased(KeyCode::ShiftLeft),
        ],
    );
    tap_key(&mut harness, KeyCode::ArrowRight);
    harness.context(|_, ctx| {
        assert_eq!(ctx.strings.current_locale(), "en");
    });

    // Move to Reset All Preferences (row 4: Language + 3 custom rows) and press Enter.
    for _ in 0..4 {
        tap_key(&mut harness, KeyCode::ArrowDown);
    }
    harness.step(1.0 / 60.0, &[InputEvent::KeyPressed(KeyCode::Enter)]);
    assert!(
        harness.game().last_update.locale_changed,
        "resetting to non-English GameConfig::locale must report locale_changed immediately"
    );
    harness.context(|_, ctx| {
        assert_eq!(ctx.strings.current_locale(), "pirate");
    });
}

#[test]
fn short_banner_viewport_keeps_header_banner_body_and_back_button_disjoint() {
    for (width, height) in [(220.0, 120.0), (220.0, 150.0), (320.0, 160.0)] {
        let bounds = Rect::new(0.0, 0.0, width, height);
        let layout = SettingsLayout::compute(bounds, true, true, 8);
        let banner = layout.banner_rect.expect("banner present");
        let banner_btn = layout.banner_action_rect.expect("banner action present");

        assert!(layout.title_rect.y + layout.title_rect.height <= layout.tab_rects[0].y + 0.01);
        assert!(layout.tab_rects[0].y + layout.tab_rects[0].height <= banner.y + 0.01);
        assert!(banner.y + banner.height <= layout.body_viewport.y + 0.01);
        assert!(
            layout.body_viewport.y + layout.body_viewport.height <= layout.footer_rect.y + 0.01,
            "{width}x{height}: body {:?} overlaps footer {:?}",
            layout.body_viewport,
            layout.footer_rect
        );
        assert!(
            layout.body_viewport.y + layout.body_viewport.height
                <= layout.back_button_rect.y + 0.01,
            "{width}x{height}: body overlaps back button"
        );
        assert!(layout.body_viewport.height > 0.0);
        assert!(banner_btn.y >= banner.y - 0.01);
        assert!(banner_btn.y + banner_btn.height <= banner.y + banner.height + 0.01);
    }
}

#[test]
fn compact_control_rows_never_draw_the_binding_over_the_action_name() {
    let mut harness = GameHarness::new(
        SettingsTestGame::new(sample_descriptor()),
        GameConfig::new("compact rows").with_size(800, 600),
    );
    harness.game_mut().custom_bounds = Some(Rect::new(0.0, 0.0, 220.0, 400.0));
    harness.step(1.0 / 60.0, &[]);
    while harness.game().menu.active_tab() != SettingsTab::Controls {
        tap_key(&mut harness, KeyCode::Tab);
    }

    let drawn: Vec<(String, Vec2, f32)> = harness
        .ui_commands()
        .iter()
        .filter_map(|command| match command {
            ui::DrawCommand::TextPlaceholder { text, position, font_size, .. } => {
                Some((text.clone(), *position, *font_size))
            }
            ui::DrawCommand::Text { data, .. } => Some((data.text.clone(), data.position, data.font_size)),
            _ => None,
        })
        .collect();
    let texts: Vec<(String, f32, f32, f32)> = drawn
        .into_iter()
        .map(|(text, position, font_size)| {
            let width = harness.context(|_, ctx| ctx.ui.measure_text_styled(&text, font_size).x);
            (text, position.x, position.x + width, position.y)
        })
        .collect();
    let label = texts.iter().find(|(text, ..)| text.contains("Move Up")).expect("the action name is whole");
    let value = texts
        .iter()
        .find(|(text, left, _, baseline)| text != &label.0 && (baseline - label.3).abs() < 0.5 && *left > label.1)
        .expect("the binding is drawn on the action's row");
    assert!(label.2 <= value.1, "{label:?} runs into {value:?}");
}

#[test]
fn stepping_an_integer_setting_past_the_integer_range_stops_at_its_bounds() {
    let descriptor = SettingsDescriptor::new().with_custom_setting(CustomSettingSpec::int_range(
        "extreme", "settings.custom.extreme", "Extreme", i64::MIN, i64::MAX, i64::MAX, i64::MAX,
    ));
    let mut harness =
        GameHarness::new(SettingsTestGame::new(SettingsDescriptor::new()), GameConfig::new("integer bounds"));
    harness.context(|_, ctx| {
        super::rows::step_custom_setting(&descriptor, ctx.settings, 0, 1);
        assert_eq!(ctx.settings.custom_int("extreme", 0), i64::MAX);
        for _ in 0..4 {
            super::rows::step_custom_setting(&descriptor, ctx.settings, 0, -1);
        }
        assert_eq!(ctx.settings.custom_int("extreme", 0), i64::MIN);
    });
}
