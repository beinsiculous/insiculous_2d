//! The website's profiles, as the page mirrors them for a game to read.
//!
//! The site owns this document and rebuilds it from its own settings, so the engine only ever reads
//! it. `fixtures/player-identity-v1/player.json` is the shape, which the site's writer is held to.

use serde_json::Value;

use super::{Outfit, PlayerCode, PlayerColor, PlayerIdentity};

/// Outside the `beinsiculous.games.` prefix, where a page drops writes that are not a game's own.
#[cfg(target_arch = "wasm32")]
const KEY: &str = "beinsiculous.player";
const VERSION: u64 = 1;
const MAX_BYTES: usize = 256 * 1024;

/// One website profile, with its look for the game that read it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SiteProfile {
    /// The three-word name, which is also what a page is told to save to.
    pub id: String,
    /// What the profile has chosen so far.
    pub identity: PlayerIdentity,
}

/// Every website profile in this browser. Empty on native, and when the page has written nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SiteProfiles {
    profiles: Vec<SiteProfile>,
    active: Option<usize>,
}

impl SiteProfiles {
    /// Read the profiles with their looks for the game at `slug`.
    pub fn for_game(slug: &str) -> Self {
        #[cfg(target_arch = "wasm32")]
        if let Ok(Some(text)) = crate::save_store::read(std::path::Path::new(KEY)) {
            return Self::parse(&text, slug);
        }
        Self::parse("", slug)
    }

    /// A document that cannot be read holds no profiles. Within one, a bad value is dropped alone.
    pub(crate) fn parse(text: &str, slug: &str) -> Self {
        if text.is_empty() || text.len() > MAX_BYTES {
            return Self::default();
        }
        let document: Value = match serde_json::from_str(text) {
            Ok(document) => document,
            Err(error) => {
                log::warn!("The website's player profiles cannot be read: {error}");
                return Self::default();
            }
        };
        if document["version"].as_u64() != Some(VERSION) {
            log::warn!("The website's player profiles are version {}, not {VERSION}", document["version"]);
            return Self::default();
        }
        let mut profiles: Vec<SiteProfile> = Vec::new();
        for entry in document["profiles"].as_array().into_iter().flatten() {
            let Some(id) = entry["id"].as_str().filter(|id| !id.is_empty()) else { continue };
            if profiles.iter().all(|profile| profile.id != id) {
                profiles.push(SiteProfile { id: id.to_owned(), identity: identity(entry, slug) });
            }
        }
        let active = document["active"].as_str().and_then(|id| profiles.iter().position(|profile| profile.id == id));
        Self { profiles, active }
    }

    /// Every profile, in the site's order.
    pub fn profiles(&self) -> &[SiteProfile] {
        &self.profiles
    }

    /// The profile the website is switched to, who plays first.
    pub fn active(&self) -> Option<&SiteProfile> {
        self.active.map(|index| &self.profiles[index])
    }
}

fn identity(entry: &Value, slug: &str) -> PlayerIdentity {
    PlayerIdentity {
        code: entry["code"].as_str().and_then(PlayerCode::parse),
        color: entry["color"].as_str().and_then(PlayerColor::from_id),
        outfit: Outfit::read(&entry["looks"][slug]),
    }
}

#[cfg(test)]
mod tests {
    use super::super::GearSlot;
    use super::*;

    const DOCUMENT: &str = include_str!("../../fixtures/player-identity-v1/player.json");

    #[test]
    fn the_sites_document_gives_each_profile_its_code_color_and_look_for_this_game() {
        let site = SiteProfiles::parse(DOCUMENT, "toast-busters");
        assert_eq!(site.profiles().len(), 3);
        let active = site.active().unwrap();
        assert_eq!(active.id, "brave-little-toaster");
        assert_eq!(active.identity, PlayerIdentity::from_text("EM", "sky", r#"{"base":"grape","accessory":"gingham"}"#));
        let worn = site.profiles()[1].identity.outfit.as_ref().unwrap();
        assert_eq!((worn.base.as_str(), worn.accessory.as_deref()), ("strawberry", None));
        assert_eq!(worn.piece(GearSlot::Neck), Some("gold"));
        assert_eq!(worn.piece(GearSlot::Head), Some("crown"));
        assert_eq!(worn.piece(GearSlot::Body), None);
        assert_eq!(site.profiles()[2].identity, PlayerIdentity::default());

        let tong = SiteProfiles::parse(DOCUMENT, "tong");
        assert_eq!(tong.active().unwrap().identity.outfit, Some(Outfit::new("ice", None)));
        assert_eq!(SiteProfiles::parse(DOCUMENT, "bratdog").active().unwrap().identity.outfit, None);
    }

    #[test]
    fn a_document_that_cannot_be_read_holds_no_profiles() {
        for text in ["", "{", "[]", "null", r#"{"version":2,"profiles":[{"id":"a"}]}"#, r#"{"version":1}"#] {
            assert_eq!(SiteProfiles::parse(text, "tong"), SiteProfiles::default(), "{text}");
        }
        assert_eq!(SiteProfiles::parse(&" ".repeat(MAX_BYTES + 1), "tong"), SiteProfiles::default());
    }

    #[test]
    fn a_bad_value_is_dropped_without_the_rest_of_the_profile() {
        let text = r#"{"version":1,"active":"gone","profiles":[
            {"id":"a","code":"toolong","color":"sky","looks":{"tong":{"base":"../ice"}}},
            {"id":"a","code":"XX"}, {"code":"YY"}, 7,
            {"id":"b","code":"BB","color":9,"looks":{"tong":{"base":"ice","accessory":4}}}]}"#;
        let site = SiteProfiles::parse(text, "tong");
        assert_eq!(site.active(), None);
        assert_eq!(site.profiles().len(), 2);
        assert_eq!(site.profiles()[0].identity, PlayerIdentity::from_text("", "sky", ""));
        assert_eq!(site.profiles()[1].identity, PlayerIdentity::from_text("BB", "", ""));
    }
}
