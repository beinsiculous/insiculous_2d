//! Keep the arcade embed reachable from the keyboard in both directions.
use crate::{PauseMenu, SettingsMenu};
use input::PlayerId;

/// Which controls read Tab in the current state of a standalone arcade game.
#[derive(Clone, Copy)]
pub enum TabUse<'a> {
    /// A menu or other screen with no game action bound to Tab.
    Menu,
    /// Check the bindings of just the local input slots the game reads this frame.
    Actions(&'a [PlayerId]),
    /// The game consumes Tab directly, outside the player action map.
    Custom,
}

/// Call unconditionally at the end of every standalone game update, after drawing
/// widgets, including on overlay and early-return paths. Desktop is a no-op.
/// Editors own their keyboard traversal. Pause releases gameplay bindings so
/// players can always get back to the page. Settings and focused fields own Tab.
pub fn route_page_tab(
    ctx: &crate::contexts::GameContext,
    title_settings: &SettingsMenu,
    pause: &PauseMenu,
    controls: TabUse<'_>,
) {
    #[cfg(target_arch = "wasm32")]
    super::access::page_tab(page_owns_tab(
        ctx.players,
        title_settings,
        pause,
        ctx.ui.wants_keyboard(),
        controls,
    ));
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (ctx, title_settings, pause, controls);
}

#[cfg(any(test, target_arch = "wasm32"))]
fn page_owns_tab(
    players: &input::InputSettings,
    title_settings: &SettingsMenu,
    pause: &PauseMenu,
    widget_focused: bool,
    controls: TabUse<'_>,
) -> bool {
    use input::PlayerSource;
    use winit::keyboard::KeyCode;

    if widget_focused || title_settings.is_open() || pause.settings_open() {
        return false;
    }
    if pause.is_active() {
        return true;
    }
    match controls {
        TabUse::Menu => true,
        TabUse::Custom => false,
        TabUse::Actions(seats) => !seats.iter().any(|&seat| {
            players.player(seat).is_some_and(|bindings| {
                bindings
                    .all_bindings()
                    .any(|(_, sources)| sources.contains(&PlayerSource::Keyboard(KeyCode::Tab)))
            })
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{prelude::*, test_support::GameHarness};
    use input::{GameAction, InputSettings, PlayerSource};

    #[test]
    fn only_active_bindings_and_custom_actions_keep_tab_in_play() {
        let mut players = InputSettings::default_two_player();
        players.ensure_local_players(4);
        let settings = SettingsMenu::new(SettingsDescriptor::new());
        let pause = PauseMenu::new();
        let page = |players: &InputSettings, controls: TabUse<'_>| {
            page_owns_tab(players, &settings, &pause, false, controls)
        };
        assert!(page(
            &players,
            TabUse::Actions(&[PlayerId::P1, PlayerId::P2])
        ));
        assert!(!page(&players, TabUse::Custom));
        for seat in [PlayerId(3), PlayerId(2), PlayerId::P2, PlayerId::P1] {
            players
                .player_mut(seat)
                .unwrap()
                .bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::Tab));
            assert!(!page_owns_tab(
                &players,
                &settings,
                &pause,
                false,
                TabUse::Actions(&[seat])
            ));
            if seat != PlayerId::P1 {
                assert!(page(&players, TabUse::Actions(&[PlayerId::P1])));
            }
        }
        assert!(page(&players, TabUse::Menu));
    }

    #[test]
    fn settings_and_text_traversal_take_priority_over_page_focus() {
        let players = InputSettings::default_two_player();
        let mut settings = SettingsMenu::new(SettingsDescriptor::new());
        let pause = PauseMenu::new();
        assert!(!page_owns_tab(
            &players,
            &settings,
            &pause,
            true,
            TabUse::Menu
        ));
        settings.open();
        assert!(!page_owns_tab(
            &players,
            &settings,
            &pause,
            false,
            TabUse::Menu
        ));
    }

    #[test]
    fn pause_releases_custom_tab_until_the_remap_screen_opens() {
        struct Host(PauseMenu);
        impl Game for Host {
            fn update(&mut self, ctx: &mut GameContext) {
                self.0.update_with_settings(ctx);
            }
        }
        let host = Host(PauseMenu::with_settings(SettingsDescriptor::new()));
        let mut run = GameHarness::new(host, GameConfig::default());
        let settings = SettingsMenu::new(SettingsDescriptor::new());
        let players = InputSettings::default_two_player();
        run.tap(KeyCode::Escape);
        assert!(run.game().0.is_active());
        assert!(page_owns_tab(
            &players,
            &settings,
            &run.game().0,
            false,
            TabUse::Custom
        ));
        run.tap(KeyCode::ArrowDown);
        run.tap(KeyCode::Enter);
        assert!(run.game().0.settings_open());
        assert!(!page_owns_tab(
            &players,
            &settings,
            &run.game().0,
            false,
            TabUse::Menu
        ));
    }
}
