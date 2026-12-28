//! Works a game's player screens by the names its controls have for a screen reader.
use super::GameHarness;
use crate::game::Game;
use crate::players::{Outfit, PlayerCode, PlayerColor, Roster, Seat};

impl<G: Game> GameHarness<G> {
    /// Choose the control called `name` on the player screen that is open.
    ///
    /// # Panics
    /// When the last frame showed no such control.
    pub fn choose_on_player_screen(&mut self, name: &str) {
        let is_there = self.runner.player_access.click(name);
        assert!(is_there, "no control is called {name}: {:?}", self.runner.player_access.control_names());
        self.step(1.0 / 60.0, &[]);
        self.step(1.0 / 60.0, &[]);
    }

    /// Dress a seat on the Profile screen that is open, then close it. `picks` are pairs of a screen
    /// and what is chosen on it; `seat` is `None` where only one player is asked about.
    ///
    /// # Panics
    /// When a screen has no such control.
    pub fn dress_on_player_screen(&mut self, seat: Option<Seat>, picks: &[[&str; 2]]) {
        if let Some(seat) = seat {
            let tab = format!("Player {} (", seat as usize + 1);
            let names = self.runner.player_access.control_names();
            let name = names.iter().find(|name| name.starts_with(&tab));
            self.choose_on_player_screen(name.unwrap_or_else(|| panic!("no tab for that seat: {names:?}")));
        }
        for name in picks.iter().flatten() {
            self.choose_on_player_screen(name);
        }
        self.choose_on_player_screen("Close");
        // Where nothing can be saved, a player is told so once.
        if self.player_screen_is_open() {
            self.choose_on_player_screen("Continue");
        }
        assert!(!self.player_screen_is_open());
    }

    /// Whether the last frame showed the creator or the Profile screen.
    pub fn player_screen_is_open(&self) -> bool {
        !self.runner.player_access.control_names().is_empty()
    }

    /// Press Enter until the creator is done with every player, and answer how often that took.
    pub fn press_through_the_creator(&mut self) -> usize {
        let mut presses = 0;
        while self.player_screen_is_open() {
            assert!(presses < 40, "the creator does not end: {:?}", self.runner.player_access.control_names());
            self.tap(input::prelude::KeyCode::Enter);
            presses += 1;
        }
        presses
    }

    /// Every text the last frame drew that calls a player by a seat, such as `P1` or `Player 2`.
    /// Empty when everybody goes by their code.
    pub fn texts_naming_a_seat(&self) -> Vec<String> {
        let names_a_seat = |text: &str| {
            let words: Vec<_> = text.split(|letter: char| !letter.is_alphanumeric()).filter(|word| !word.is_empty()).collect();
            let is_number = |word: &str| matches!(word.as_bytes(), [b'1'..=b'8']);
            words.iter().any(|word| word.strip_prefix(['P', 'p']).is_some_and(is_number))
                || words.windows(2).any(|pair| pair[0].eq_ignore_ascii_case("player") && is_number(pair[1]))
        };
        self.ui_commands()
            .iter()
            .filter_map(|command| match command {
                ui::DrawCommand::Text { data, .. } if names_a_seat(&data.text) => Some(data.text.clone()),
                ui::DrawCommand::TextPlaceholder { text, .. } if names_a_seat(text) => Some(text.clone()),
                _ => None,
            })
            .collect()
    }
}

/// A folder of a test's own for saved players, gone when it is dropped.
pub struct SavedPlayers(std::path::PathBuf);

impl SavedPlayers {
    /// `name` tells this test's folder from another's.
    ///
    /// # Panics
    /// When the folder cannot be made.
    pub fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("saved-players-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder for saved players");
        Self(folder)
    }

    /// The players saved so far.
    pub fn roster(&self) -> Roster {
        Roster::at(self.0.join("players.json"))
    }
}

impl Drop for SavedPlayers {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// Two players called ZAP and BOO, pink and mint, in these looks.
///
/// # Panics
/// When a look is not a valid one.
pub fn zap_and_boo(looks: [Outfit; 2]) -> Roster {
    let mut roster = Roster::default();
    let mut players = roster.players().clone();
    let who = [(Seat::One, "ZAP", PlayerColor::Pink), (Seat::Two, "BOO", PlayerColor::Mint)];
    for ((seat, code, color), look) in who.into_iter().zip(looks) {
        let id = players.create(code, look).expect("a new player");
        players.set_code(id, PlayerCode::parse(code).expect("a code")).expect("a player to name");
        players.set_color(id, color).expect("a player to color");
        players.select(seat, Some(id)).expect("a player to seat");
    }
    roster.apply(&players).expect("two valid players");
    roster
}
