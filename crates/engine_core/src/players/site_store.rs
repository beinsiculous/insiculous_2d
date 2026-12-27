//! Saves local players onto the website's profiles, by way of the page that shows the game.
//!
//! The page owns the profiles, so each save says only what changed, and names the profile it is for:
//! another tab may have switched the active one since the game read them.

use std::{cell::RefCell, rc::Rc};

use serde_json::{json, Map, Value};

#[cfg(any(target_arch = "wasm32", all(test, feature = "player-menu")))]
use super::{model::Document, SiteProfiles};
use super::{Players, Profile, SaveStatus};

/// The page's answer: the profile it saved to, or why it saved nothing.
pub(super) type Reply = Rc<RefCell<Option<Result<String, String>>>>;
/// Hands the page one request, as JSON.
pub(super) type Saver = Rc<dyn Fn(String) -> Reply>;

pub(super) struct SiteStore {
    saver: Saver,
    /// Each profile as the page last had it. One that is missing here is new to the page.
    stored: Vec<Profile>,
    sent: Vec<(Profile, Reply)>,
    /// Players this browser saved for this game before profiles held them. Only ever read.
    pub(super) earlier: Players,
}

impl SiteStore {
    /// The store, with the site's profiles as players. The active one plays first, and nobody is
    /// second until they say who they are.
    #[cfg(any(target_arch = "wasm32", all(test, feature = "player-menu")))]
    pub(super) fn open(site: &SiteProfiles, saver: Saver, earlier: Players) -> (Self, Players) {
        let active = site.active().map(|profile| profile.id.as_str());
        let players = Players::from_document(Document::from_site(site.profiles(), active));
        let store = Self {
            saver,
            stored: players.profiles().to_vec(),
            sent: Vec::new(),
            earlier,
        };
        (store, players)
    }

    /// Send whatever the page does not have yet.
    pub(super) fn save(&mut self, players: &Players) -> SaveStatus {
        for profile in players.profiles() {
            let stored = self
                .stored
                .iter()
                .find(|stored| stored.id() == profile.id());
            if stored != Some(profile) {
                let reply = (self.saver)(request(profile, stored).to_string());
                self.sent.push((profile.clone(), reply));
            }
        }
        if self.sent.is_empty() {
            SaveStatus::Ready
        } else {
            SaveStatus::Saving
        }
    }

    /// The outcome once every request is answered. A new profile takes the name the page gave it.
    pub(super) fn poll(&mut self, players: &mut Players) -> Option<SaveStatus> {
        if self.sent.is_empty() || self.sent.iter().any(|(_, reply)| reply.borrow().is_none()) {
            return None;
        }
        let mut status = SaveStatus::Saved;
        for (mut profile, reply) in std::mem::take(&mut self.sent) {
            let is_new = self.stored.iter().all(|stored| stored.id() != profile.id());
            // Another profile's name here would send every later change to the wrong person.
            let answer = reply.take().map(|answer| {
                answer.and_then(|name| match is_new {
                    true if players.profiles().iter().any(|other| other.name() == name) => {
                        Err(format!("{name} is someone else"))
                    }
                    false if name != profile.name() => {
                        Err(format!("{} came back as {name}", profile.name()))
                    }
                    _ => Ok(name),
                })
            });
            match answer {
                Some(Ok(name)) => {
                    players.take_site_name(profile.id(), &name);
                    profile.take_site_name(&name);
                    self.stored.retain(|stored| stored.id() != profile.id());
                    self.stored.push(profile);
                }
                Some(Err(reason)) => {
                    log::warn!("The website did not save a player: {reason}");
                    status = SaveStatus::Retry;
                }
                None => {}
            }
        }
        Some(status)
    }
}

fn request(profile: &Profile, stored: Option<&Profile>) -> Value {
    let mut request = Map::new();
    request.insert("profile".into(), json!(stored.map(Profile::name)));
    if let Some(code) = profile
        .code()
        .filter(|code| stored.and_then(Profile::code) != Some(code))
    {
        request.insert("code".into(), json!(code));
    }
    if let Some(color) = profile
        .color()
        .filter(|color| stored.and_then(Profile::color) != Some(*color))
    {
        request.insert("color".into(), json!(color));
    }
    if profile.has_look() && stored.map(Profile::outfit) != Some(profile.outfit()) {
        request.insert("look".into(), json!(profile.outfit()));
    }
    Value::Object(request)
}

/// Read what the page's save function resolved to.
#[cfg(any(target_arch = "wasm32", test))]
pub(super) fn parse_answer(text: &str) -> Result<String, String> {
    let answer: Value = serde_json::from_str(text).map_err(|error| error.to_string())?;
    match (answer["profile"].as_str(), answer["error"].as_str()) {
        (Some(profile), None) if !profile.is_empty() => Ok(profile.to_owned()),
        (_, Some(reason)) => Err(reason.to_owned()),
        _ => Err("the page's answer names no profile".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_names_a_profile_or_a_reason() {
        assert_eq!(
            parse_answer(r#"{"profile":"loud-red-pan"}"#),
            Ok("loud-red-pan".into())
        );
        assert_eq!(parse_answer(r#"{"error":"full"}"#), Err("full".into()));
        for text in ["", "null", "{}", r#"{"profile":""}"#, r#"{"profile":7}"#] {
            assert!(parse_answer(text).is_err(), "{text}");
        }
    }
}
