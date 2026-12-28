//! What a player wears in one game: a look, and at most one piece of gear in each place.
//!
//! The site's `parseLook`, in `src/lib/shared/player-code.js`, reads and writes the same record.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::model::valid_key;

/// Where on a character a piece of gear goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GearSlot {
    /// Over everything else.
    Head,
    /// Over the body piece.
    Neck,
    /// Next to the character.
    Body,
}

impl GearSlot {
    /// Every slot, from the one next to the character outward.
    pub const BACK_TO_FRONT: [Self; 3] = [Self::Body, Self::Neck, Self::Head];
}

/// A look, by game-defined identifiers. Nothing worn means bare.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Outfit {
    /// Stable base identifier, independent of its translated label.
    pub base: String,
    /// The one piece of gear in a game that names no slots. A game that does moves a piece saved
    /// here to the slot it belongs in as it reads it.
    pub accessory: Option<String>,
    /// The piece on the head.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<String>,
    /// The piece at the neck.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub neck: Option<String>,
    /// The piece on the body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
}

impl Outfit {
    /// Build a look from catalog keys, for a game that names no slots.
    pub fn new(base: &str, accessory: Option<&str>) -> Self {
        Self { base: base.into(), accessory: accessory.map(str::to_owned), ..Self::default() }
    }

    /// The same look with `piece` in `slot`, or nothing there.
    #[must_use]
    pub fn with(mut self, slot: GearSlot, piece: Option<&str>) -> Self {
        self.put(Some(slot), piece);
        self
    }

    /// What is worn in `slot`.
    pub fn piece(&self, slot: GearSlot) -> Option<&str> {
        self.piece_in(Some(slot))
    }

    /// Every piece worn, in the order they are drawn over the character.
    pub fn pieces(&self) -> impl Iterator<Item = &str> {
        std::iter::once(None).chain(GearSlot::BACK_TO_FRONT.map(Some)).filter_map(|place| self.piece_in(place))
    }

    /// What is worn in a slot, or without one as the only accessory.
    pub(crate) fn piece_in(&self, place: Option<GearSlot>) -> Option<&str> {
        match place {
            None => &self.accessory,
            Some(GearSlot::Head) => &self.head,
            Some(GearSlot::Neck) => &self.neck,
            Some(GearSlot::Body) => &self.body,
        }
        .as_deref()
    }

    pub(crate) fn put(&mut self, place: Option<GearSlot>, piece: Option<&str>) {
        let field = match place {
            None => &mut self.accessory,
            Some(GearSlot::Head) => &mut self.head,
            Some(GearSlot::Neck) => &mut self.neck,
            Some(GearSlot::Body) => &mut self.body,
        };
        *field = piece.map(str::to_owned);
    }

    /// Whether `other` is this same look in at least the same gear.
    #[cfg(feature = "player-menu")]
    pub(crate) fn is_part_of(&self, other: &Self) -> bool {
        let is_worn = |place| self.piece_in(place).is_none_or(|piece| other.piece_in(place) == Some(piece));
        self.base == other.base && std::iter::once(None).chain(GearSlot::BACK_TO_FRONT.map(Some)).all(is_worn)
    }

    pub(crate) fn valid(&self) -> bool {
        valid_key(&self.base) && self.pieces().all(valid_key)
    }

    /// The look in a document someone else wrote. A piece that is not text costs the whole look.
    pub(super) fn read(look: &Value) -> Option<Self> {
        let piece = |name: &str| match &look[name] {
            Value::Null => Some(None),
            Value::String(id) => Some(Some(id.clone())),
            _ => None,
        };
        let outfit = Self {
            base: look["base"].as_str()?.to_owned(),
            accessory: piece("accessory")?,
            head: piece("head")?,
            neck: piece("neck")?,
            body: piece("body")?,
        };
        outfit.valid().then_some(outfit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn one_piece_is_saved_as_it_always_was() {
        let outfit = Outfit::new("grape", Some("gingham"));
        assert_eq!(serde_json::to_string(&outfit).unwrap(), r#"{"base":"grape","accessory":"gingham"}"#);
        assert_eq!(outfit.pieces().collect::<Vec<_>>(), ["gingham"]);
    }

    #[test]
    fn three_pieces_come_back_and_are_drawn_from_the_body_out() {
        let outfit = Outfit::new("grape", None)
            .with(GearSlot::Head, Some("crown"))
            .with(GearSlot::Neck, Some("gold"))
            .with(GearSlot::Body, Some("apron"));
        let saved = json!({"base": "grape", "accessory": null, "head": "crown", "neck": "gold", "body": "apron"});
        assert_eq!(serde_json::to_value(&outfit).unwrap(), saved);
        assert_eq!(serde_json::from_value::<Outfit>(saved.clone()).unwrap(), outfit);
        assert_eq!(Outfit::read(&saved), Some(outfit.clone()));
        assert_eq!(outfit.pieces().collect::<Vec<_>>(), ["apron", "gold", "crown"]);
        assert_eq!(outfit.piece(GearSlot::Neck), Some("gold"));
    }

    #[test]
    fn a_look_with_a_piece_that_is_not_an_id_is_no_look() {
        for look in [json!({}), json!({"base": "a", "head": 4}), json!({"base": "a", "neck": "../b"}), json!({"base": ""})] {
            assert_eq!(Outfit::read(&look), None, "{look}");
        }
    }
}
