//! Identity is independent of control bindings and of the gameplay role of a seat.

use serde::{Deserialize, Serialize};

#[cfg(any(target_arch = "wasm32", all(test, feature = "player-menu")))]
use super::SiteProfile;
use super::{PlayerCode, PlayerColor, PlayerIdentity};

/// Maximum number of named players in one game on this device.
pub const PROFILE_LIMIT: usize = 16;
/// Names use single-scalar glyphs from the common arcade fonts.
pub const NAME_LIMIT: usize = 16;
/// Shared repertoire for text input and the controller character picker.
pub const NAME_CHARACTERS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789 -'ÀÁÂÃÄÅÆÇÈÉÊËÌÍÎÏÑÒÓÔÕÖØÙÚÛÜÝßàáâãäåæçèéêëìíîïñòóôõöøùúûüýÿ";
const ID_LENGTH: usize = 64;

fn valid_key(key: &str) -> bool {
    (1..=ID_LENGTH).contains(&key.len())
        && key
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.trim() == name
        && name.chars().count() <= NAME_LIMIT
        && name
            .chars()
            .all(|character| NAME_CHARACTERS.contains(character))
}

/// An outfit is a pair of game-defined identifiers. No accessory means bare.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Outfit {
    /// Stable base identifier, independent of its translated label.
    pub base: String,
    /// Optional compatible piece of gear.
    pub accessory: Option<String>,
}

impl Outfit {
    /// Build a look from catalog keys.
    pub fn new(base: &str, accessory: Option<&str>) -> Self {
        Self {
            base: base.into(),
            accessory: accessory.map(str::to_owned),
        }
    }

    pub(crate) fn valid(&self) -> bool {
        valid_key(&self.base) && self.accessory.as_deref().is_none_or(valid_key)
    }
}

/// Stable within one roster, even across renames and removals.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileId(u32);

/// A saved local player.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    id: ProfileId,
    name: String,
    outfit: Outfit,
    #[serde(
        default,
        deserialize_with = "read_or_none",
        skip_serializing_if = "Option::is_none"
    )]
    code: Option<PlayerCode>,
    #[serde(
        default,
        deserialize_with = "read_or_none",
        skip_serializing_if = "Option::is_none"
    )]
    color: Option<PlayerColor>,
}

/// A code or color this build does not know is asked for again. It must not cost the whole roster.
fn read_or_none<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).ok())
}

impl Profile {
    /// Identity used by seat selection and removal confirmation.
    pub fn id(&self) -> ProfileId {
        self.id
    }
    /// User-entered nickname without the disambiguating number.
    pub fn name(&self) -> &str {
        &self.name
    }
    /// Stable number remains visible even when two names look identical.
    pub fn label(&self) -> String {
        format!("{} ({})", self.name, self.id.0)
    }
    /// What they go by in play. A player saved by an earlier version has none.
    pub fn code(&self) -> Option<&PlayerCode> {
        self.code.as_ref()
    }
    /// The color they chose.
    pub fn color(&self) -> Option<PlayerColor> {
        self.color
    }
    /// Everything a seat shows of them.
    pub fn identity(&self) -> PlayerIdentity {
        PlayerIdentity {
            code: self.code.clone(),
            color: self.color,
            outfit: self.has_look().then(|| self.outfit.clone()),
        }
    }
    /// Whether they have chosen a look for this game. Only a website profile can lack one.
    pub fn has_look(&self) -> bool {
        !self.outfit.base.is_empty()
    }
    pub(super) fn take_site_name(&mut self, name: &str) {
        self.name = name.to_owned();
    }
    /// Stored IDs, including items missing from the current catalog.
    pub fn outfit(&self) -> &Outfit {
        &self.outfit
    }
}

/// The two local human positions. CPU and remote roles bypass the roster.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Seat {
    /// First human.
    One,
    /// Second human.
    Two,
}

/// Localizable reasons an edit was refused.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EditError {
    /// The nickname is empty, too long or unsupported.
    Name,
    /// The code is empty, too long or unsupported.
    Code,
    /// Both local players would have this code.
    SharedCode,
    /// The roster or its ID space is full.
    Full,
    /// The selected ID no longer exists.
    Missing,
    /// Invalid key syntax.
    Outfit,
    /// A previous save is still running.
    Busy,
    /// This draft belongs to another roster or an earlier edit.
    Stale,
    /// The persisted document would violate a size or consistency limit.
    Invalid,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Document {
    version: u32,
    next_id: u32,
    profiles: Vec<Profile>,
    seats: [Option<ProfileId>; 2],
}

impl Default for Document {
    fn default() -> Self {
        Self {
            version: 1,
            next_id: 1,
            profiles: Vec::new(),
            seats: [None; 2],
        }
    }
}

impl Document {
    /// A session's players, one for each website profile. Never written to a players file, whose
    /// names are shorter.
    #[cfg(any(target_arch = "wasm32", all(test, feature = "player-menu")))]
    pub(super) fn from_site(site: &[SiteProfile], active: Option<&str>) -> Self {
        let profiles: Vec<_> = (1..)
            .zip(site)
            .map(|(number, profile)| Profile {
                id: ProfileId(number),
                name: profile.id.clone(),
                outfit: profile
                    .identity
                    .outfit
                    .clone()
                    .unwrap_or_else(|| Outfit::new("", None)),
                code: profile.identity.code.clone(),
                color: profile.identity.color,
            })
            .collect();
        let first = profiles
            .iter()
            .find(|profile| Some(profile.name.as_str()) == active)
            .map(Profile::id);
        Self {
            version: 1,
            next_id: profiles.len() as u32 + 1,
            profiles,
            seats: [first, None],
        }
    }

    pub(super) fn valid(&self) -> bool {
        self.version == 1
            && self.next_id > 0
            && self.profiles.len() <= PROFILE_LIMIT
            && self.profiles.iter().enumerate().all(|(index, profile)| {
                profile.id.0 > 0
                    && profile.id.0 < self.next_id
                    && valid_name(&profile.name)
                    && profile.outfit.valid()
                    && !self.profiles[..index]
                        .iter()
                        .any(|other| other.id == profile.id)
            })
            && (self.seats[0].is_none() || self.seats[0] != self.seats[1])
            && self
                .seats
                .iter()
                .flatten()
                .all(|id| self.profiles.iter().any(|profile| profile.id == *id))
    }
}

/// An editable local roster. Dropping the draft cancels all edits.
#[derive(Clone, PartialEq, Eq)]
pub struct Players {
    pub(super) document: Document,
    guest_looks: [Option<Outfit>; 2],
    pub(super) revision: std::rc::Rc<()>,
}

impl Players {
    pub(super) fn from_document(document: Document) -> Self {
        Self {
            document,
            guest_looks: [None, None],
            revision: std::rc::Rc::new(()),
        }
    }

    /// Profiles in creation order.
    pub fn profiles(&self) -> &[Profile] {
        &self.document.profiles
    }

    /// A guest has no profile.
    pub fn selected(&self, seat: Seat) -> Option<&Profile> {
        let id = self.document.seats[seat as usize]?;
        self.profiles().iter().find(|profile| profile.id == id)
    }

    pub(crate) fn chosen_look(&self, seat: Seat) -> Option<&Outfit> {
        match self.selected(seat) {
            Some(profile) => profile.has_look().then(|| profile.outfit()),
            None => self.guest_looks[seat as usize].as_ref(),
        }
    }

    /// Reject a missing or incompatible pair without rewriting the player's preference.
    pub fn resolved<'a>(
        &'a self,
        seat: Seat,
        default: &'a Outfit,
        available: impl FnOnce(&Outfit) -> bool,
    ) -> &'a Outfit {
        self.chosen_look(seat)
            .filter(|look| available(look))
            .unwrap_or(default)
    }

    /// Append a profile without changing either seat.
    pub fn create(&mut self, name: &str, outfit: Outfit) -> Result<ProfileId, EditError> {
        let name = name.trim_matches(' ');
        if !valid_name(name) {
            return Err(EditError::Name);
        }
        if !outfit.valid() {
            return Err(EditError::Outfit);
        }
        if self.profiles().len() >= PROFILE_LIMIT {
            return Err(EditError::Full);
        }
        let id = ProfileId(self.document.next_id);
        self.document.next_id = id.0.checked_add(1).ok_or(EditError::Full)?;
        self.document.profiles.push(Profile {
            id,
            name: name.into(),
            outfit,
            code: None,
            color: None,
        });
        Ok(id)
    }

    /// Change only the nickname, preserving unknown equipment.
    pub fn rename(&mut self, id: ProfileId, name: &str) -> Result<(), EditError> {
        let name = name.trim_matches(' ');
        if !valid_name(name) {
            return Err(EditError::Name);
        }
        self.profile_mut(id)?.name = name.into();
        Ok(())
    }

    /// Change the code, whoever else has it: only players in one match must differ.
    pub fn set_code(&mut self, id: ProfileId, code: PlayerCode) -> Result<(), EditError> {
        self.profile_mut(id)?.code = Some(code);
        Ok(())
    }

    /// Change the color asked for.
    pub fn set_color(&mut self, id: ProfileId, color: PlayerColor) -> Result<(), EditError> {
        self.profile_mut(id)?.color = Some(color);
        Ok(())
    }

    /// A profile the website has just made is called what the website called it.
    pub(super) fn take_site_name(&mut self, id: ProfileId, name: &str) {
        if let Ok(profile) = self.profile_mut(id) {
            profile.take_site_name(name);
        }
    }

    fn profile_mut(&mut self, id: ProfileId) -> Result<&mut Profile, EditError> {
        self.document
            .profiles
            .iter_mut()
            .find(|profile| profile.id == id)
            .ok_or(EditError::Missing)
    }

    /// Selecting the other person's profile trades places, including a dressed guest.
    pub fn select(&mut self, seat: Seat, id: Option<ProfileId>) -> Result<(), EditError> {
        self.select_with_guest_base(seat, id, None)
    }

    pub(crate) fn select_with_guest_base(
        &mut self,
        seat: Seat,
        id: Option<ProfileId>,
        starting_look: Option<&Outfit>,
    ) -> Result<(), EditError> {
        let index = seat as usize;
        if let Some(selected) = id {
            if !self.profiles().iter().any(|profile| profile.id == selected) {
                return Err(EditError::Missing);
            }
            if self.document.seats[1 - index] == id {
                // Preserve the guest's appearance when the destination seat has a different default.
                if self.chosen_look(seat).is_none() {
                    self.guest_looks[index] = starting_look.cloned();
                }
                self.document.seats.swap(0, 1);
                self.guest_looks.swap(0, 1);
                return Ok(());
            }
        }
        if self.document.seats[index] != id {
            self.document.seats[index] = id;
            self.guest_looks[index] = None;
        }
        Ok(())
    }

    /// Change the current person's look, including temporary guest gear.
    pub fn equip(&mut self, seat: Seat, look: Outfit) -> Result<(), EditError> {
        if !look.valid() {
            return Err(EditError::Outfit);
        }
        if let Some(id) = self.document.seats[seat as usize] {
            self.profile_mut(id)?.outfit = look;
        } else {
            self.guest_looks[seat as usize] = Some(look);
        }
        Ok(())
    }

    /// Delete the ID confirmed by the player, returning its seat to Guest.
    pub fn remove_confirmed(&mut self, id: ProfileId) -> Result<(), EditError> {
        let index = self
            .profiles()
            .iter()
            .position(|profile| profile.id == id)
            .ok_or(EditError::Missing)?;
        self.document.profiles.remove(index);
        for selected in &mut self.document.seats {
            if *selected == Some(id) {
                *selected = None;
            }
        }
        Ok(())
    }
}
