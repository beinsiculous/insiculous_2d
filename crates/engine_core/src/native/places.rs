//! The two directories a native game uses, whatever it runs on.

use std::path::PathBuf;

/// Where a game reads its assets, and where it keeps what a player would miss.
///
/// They are apart because a phone replaces the first with every update and lets a game write
/// only to the second.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GamePlaces {
    pub assets: PathBuf,
    pub saves: PathBuf,
}

impl GamePlaces {
    /// Both inside the game's root (see [`game_root_from`](crate::assets::game_root_from)),
    /// except an iPhone's saves, whose application folder is read-only. An Android game is
    /// given its places by [`android::run`](crate::native::android::run) instead.
    ///
    /// Games call this through the [`game_places!`](crate::game_places) macro.
    pub fn from_root(root: PathBuf) -> Self {
        #[cfg(target_os = "ios")]
        let saves = crate::user_settings::io::native_config_root().unwrap_or_else(|| root.clone()).join("saves");
        #[cfg(not(target_os = "ios"))]
        let saves = root.join("saves");
        Self { assets: root.join("assets"), saves }
    }

    /// The assets directory as [`GameConfig`](crate::GameConfig) takes it.
    pub fn asset_base(&self) -> String {
        self.assets.to_string_lossy().into_owned()
    }

    /// The path of the save document `name`.
    pub fn save_path(&self, name: &str) -> String {
        self.saves.join(name).to_string_lossy().into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_desktop_game_keeps_its_assets_and_saves_in_its_own_directory() {
        let places = GamePlaces::from_root(PathBuf::from("/games/snake"));
        assert_eq!(places.asset_base(), "/games/snake/assets");
        assert_eq!(places.save_path("scores.json"), "/games/snake/saves/scores.json");
    }
}
