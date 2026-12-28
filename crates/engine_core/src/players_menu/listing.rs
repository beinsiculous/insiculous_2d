//! What a game's players can wear, as a list the site reads to offer the same choices.

use super::{Choice, GearRules, SheetLook};

/// Art laid over a look's own sheet, with cells no larger than the look's.
#[derive(Clone, Debug)]
pub struct ListedLayer {
    /// Its sheet, relative to the asset base.
    pub sheet: String,
    /// The top left corner of its cell in the look's, in pixels.
    pub corner: [u32; 2],
    /// Colors in the file and what each becomes, as for `AssetManager::load_dyed_sheet`.
    pub dyes: Vec<([u8; 3], [u8; 3])>,
}

/// How a piece of gear is drawn on a look.
#[derive(Clone, Debug)]
pub enum ListedGear {
    /// A sheet of the look wearing it, relative to the asset base.
    Sheet(String),
    /// Over the look, and over whatever is worn beneath it.
    Layer(ListedLayer),
}

/// One look, and the gear drawn for it.
#[derive(Clone, Debug)]
pub struct ListedLook {
    /// The look without gear.
    pub choice: Choice,
    /// Its sheet, relative to the asset base.
    pub sheet: String,
    /// What is drawn over the sheet while no gear is worn.
    pub bare: Option<ListedLayer>,
    /// Each piece of gear, in menu order.
    pub gear: Vec<(Choice, ListedGear)>,
}

/// Every look a game offers, in menu order. The first bare one is the default.
#[derive(Clone, Debug, Default)]
pub struct WardrobeListing {
    /// The looks.
    pub looks: Vec<ListedLook>,
    /// The clip whose first frame is the picture.
    pub clip: String,
    /// How the gear can be combined.
    pub rules: GearRules,
}

impl WardrobeListing {
    /// List the same sheets a game gives [`Wardrobe::load_sheets`](super::Wardrobe::load_sheets).
    pub fn from_sheets(looks: &[SheetLook], clip: &str) -> Self {
        let looks = looks
            .iter()
            .map(|look| ListedLook {
                choice: look.choice,
                sheet: look.bare.path.to_owned(),
                bare: None,
                gear: look.gear.iter().map(|(choice, sheet)| (*choice, ListedGear::Sheet(sheet.path.to_owned()))).collect(),
            })
            .collect();
        Self { looks, clip: clip.to_owned(), rules: GearRules::default() }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod export {
    use std::{collections::HashSet, fs, io, path::Path};

    use image::{imageops, RgbaImage};
    use serde::Serialize;

    use super::{Choice, ListedGear, ListedLayer, ListedLook, WardrobeListing};
    use crate::{
        assets::{frame_picture::{dyed_frame, frame_picture, SheetLayout}, AssetError},
        localization::Strings,
        players::{GearSlot, Outfit},
        save_store,
    };

    /// The folder beside the manifest that holds the pictures.
    const PICTURE_FOLDER: &str = "wardrobe";
    const VERSION: u32 = 1;

    /// Why a wardrobe could not be written.
    #[derive(Debug, thiserror::Error)]
    pub enum WardrobeExportError {
        /// `Game::list_wardrobe` returned nothing, so the site would offer nothing.
        #[error("the game lists no looks: does it implement Game::list_wardrobe?")]
        Empty,
        /// An id that a save cannot hold, or the same choice twice.
        #[error("{0} is not a valid id, or is listed twice")]
        Choice(String),
        /// A sheet is missing or lacks the clip.
        #[error(transparent)]
        Sheet(#[from] AssetError),
        /// A sheet the game would refuse, since it cannot stand in for the first look's.
        #[error("{0} is not laid out like the first look")]
        Layout(String),
        /// A layer's cell reaches outside the look's, or a piece belongs to no slot or two.
        #[error("{0} does not fit: check its corner and its slot")]
        Fit(String),
        /// Two slots are worn in one place, where an outfit holds one piece.
        #[error("two slots are worn in the same place")]
        Slots,
        /// A picture could not be encoded.
        #[error(transparent)]
        Picture(#[from] image::ImageError),
        /// The manifest could not be encoded.
        #[error(transparent)]
        Document(#[from] serde_json::Error),
        /// A file could not be written.
        #[error(transparent)]
        Write(#[from] io::Error),
    }

    #[derive(Serialize)]
    struct Manifest {
        version: u32,
        /// Where gear is worn, in menu order. Absent when a player wears one piece at a time.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        slots: Vec<ListedSlot>,
        /// Pairs of gear that are never worn together.
        #[serde(skip_serializing_if = "<[_]>::is_empty")]
        clashes: &'static [(&'static str, &'static str)],
        looks: Vec<Look>,
    }

    #[derive(Serialize)]
    struct ListedSlot {
        id: GearSlot,
        label: String,
    }

    #[derive(Serialize)]
    struct Look {
        #[serde(flatten)]
        bare: Item,
        /// The look for layers to go over, where its own picture has something on it.
        #[serde(skip_serializing_if = "Option::is_none")]
        body: Option<String>,
        gear: Vec<Item>,
    }

    #[derive(Serialize)]
    struct Item {
        id: &'static str,
        label: String,
        /// The look, wearing this alone if it is gear. Relative to the manifest.
        picture: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        slot: Option<GearSlot>,
        /// The gear alone, in a picture the size of the look's.
        #[serde(skip_serializing_if = "Option::is_none")]
        layer: Option<String>,
    }

    struct Writer<'a> {
        listing: &'a WardrobeListing,
        asset_base: &'a Path,
        strings: &'a Strings,
        seen: HashSet<Outfit>,
        layout: Option<SheetLayout>,
        pictures: Vec<(String, RgbaImage)>,
    }

    impl Writer<'_> {
        /// Check an outfit and name its picture.
        fn name(&mut self, outfit: Outfit) -> Result<String, WardrobeExportError> {
            let name = match &outfit.accessory {
                Some(gear) => format!("{}.{gear}", outfit.base),
                None => outfit.base.clone(),
            };
            match outfit.valid() && self.seen.insert(outfit) {
                true => Ok(name),
                false => Err(WardrobeExportError::Choice(name)),
            }
        }

        fn sheet(&mut self, sheet: &str) -> Result<RgbaImage, WardrobeExportError> {
            let (picture, layout) = frame_picture(self.asset_base, sheet, &self.listing.clip)?;
            if *self.layout.get_or_insert_with(|| layout.clone()) != layout {
                return Err(WardrobeExportError::Layout(sheet.to_owned()));
            }
            Ok(picture)
        }

        /// The layer alone, in a cell of `size`.
        fn layer(&self, layer: &ListedLayer, size: (u32, u32)) -> Result<RgbaImage, WardrobeExportError> {
            let frame = dyed_frame(self.asset_base, &layer.sheet, &self.listing.clip, &layer.dyes)?;
            let [left, top] = layer.corner;
            let is_inside = |corner: u32, length: u32, room: u32| corner.checked_add(length).is_some_and(|end| end <= room);
            if !is_inside(left, frame.width(), size.0) || !is_inside(top, frame.height(), size.1) {
                return Err(WardrobeExportError::Fit(layer.sheet.clone()));
            }
            let mut picture = RgbaImage::new(size.0, size.1);
            imageops::replace(&mut picture, &frame, left.into(), top.into());
            Ok(picture)
        }

        fn keep(&mut self, name: String, picture: RgbaImage) -> String {
            let file = format!("{name}.png");
            let path = format!("{PICTURE_FOLDER}/{file}");
            self.pictures.push((file, picture));
            path
        }

        fn look(&mut self, look: &ListedLook) -> Result<Look, WardrobeExportError> {
            let base = look.choice.id;
            let label = |choice: Choice, strings: &Strings| choice.text(strings).to_owned();
            let name = self.name(Outfit::new(base, None))?;
            let body = self.sheet(&look.sheet)?;
            let over = |layer: &RgbaImage| {
                let mut picture = body.clone();
                imageops::overlay(&mut picture, layer, 0, 0);
                picture
            };
            let (picture, own_body) = match &look.bare {
                Some(layer) => {
                    let layer = self.layer(layer, body.dimensions())?;
                    (over(&layer), Some(self.keep(format!("{base}.only.body"), body.clone())))
                }
                None => (body.clone(), None),
            };
            let bare = Item { id: base, label: label(look.choice, self.strings), picture: self.keep(name, picture), slot: None, layer: None };
            let mut gear = Vec::new();
            for (choice, art) in &look.gear {
                let name = self.name(Outfit::new(base, Some(choice.id)))?;
                let mut slots = self.listing.rules.slots.iter().filter(|slot| slot.gear.contains(&choice.id));
                let slot = slots.next().map(|slot| slot.worn_on);
                if slots.next().is_some() || slot.is_none() != self.listing.rules.slots.is_empty() {
                    return Err(WardrobeExportError::Fit(name));
                }
                let (picture, layer) = match art {
                    ListedGear::Sheet(sheet) => (self.sheet(sheet)?, None),
                    ListedGear::Layer(layer) => {
                        let layer = self.layer(layer, body.dimensions())?;
                        (over(&layer), Some(self.keep(format!("{name}.layer"), layer)))
                    }
                };
                // Pieces from two slots can only be put together from layers.
                if slot.is_some() && layer.is_none() {
                    return Err(WardrobeExportError::Fit(name));
                }
                gear.push(Item { id: choice.id, label: label(*choice, self.strings), picture: self.keep(name, picture), slot, layer });
            }
            Ok(Look { bare, body: own_body, gear })
        }
    }

    impl WardrobeListing {
        /// Write the list to `path` and a picture of every look and piece of gear into a
        /// `wardrobe` folder beside it. A look the game could not load fails the export
        /// before anything is written.
        pub fn write(&self, path: &Path, asset_base: &Path, strings: &Strings) -> Result<(), WardrobeExportError> {
            if self.looks.is_empty() {
                return Err(WardrobeExportError::Empty);
            }
            if !self.rules.are_distinct() {
                return Err(WardrobeExportError::Slots);
            }
            let mut writer = Writer { listing: self, asset_base, strings, seen: HashSet::new(), layout: None, pictures: Vec::new() };
            let looks = self.looks.iter().map(|look| writer.look(look)).collect::<Result<_, _>>()?;
            let slots = self.rules.slots.iter().map(|slot| ListedSlot { id: slot.worn_on, label: slot.name.text(strings).to_owned() });
            let manifest = Manifest { version: VERSION, slots: slots.collect(), clashes: self.rules.clashes, looks };
            let mut text = serde_json::to_string_pretty(&manifest)?;
            text.push('\n');
            let folder = path.with_file_name(PICTURE_FOLDER);
            fs::create_dir_all(&folder)?;
            for (name, picture) in writer.pictures {
                picture.save(folder.join(name))?;
            }
            Ok(save_store::write(path, &text)?)
        }
    }
}
#[cfg(not(target_arch = "wasm32"))]
pub use export::WardrobeExportError;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::{localization::Strings, players::GearSlot, players_menu::Slot};

    const HAT: Choice = Choice::new("hat", "gear.hat", "Hat");

    fn listing(clip: &str) -> WardrobeListing {
        let look = |id| ListedLook {
            choice: Choice::new(id, "look", "A look"),
            sheet: "two_layers.png".to_owned(),
            bare: None,
            gear: vec![(HAT, ListedGear::Sheet("two_layers.aseprite".to_owned()))],
        };
        WardrobeListing { looks: vec![look("pear"), look("plum")], clip: clip.to_owned(), rules: GearRules::default() }
    }

    fn write(listing: &WardrobeListing, folder: &Path) -> Result<(), WardrobeExportError> {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/aseprite");
        listing.write(&folder.join("out/wardrobe.json"), &fixtures, &Strings::default())
    }

    #[test]
    fn the_list_names_every_choice_and_a_picture_of_one_frame_for_each() {
        let folder = tempfile::tempdir().unwrap();
        write(&listing("idle"), folder.path()).unwrap();
        let out = folder.path().join("out");
        let written: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(out.join("wardrobe.json")).unwrap()).unwrap();
        assert_eq!(written["version"], 1);
        assert_eq!(written["looks"][1]["id"], "plum");
        assert_eq!(
            written["looks"][0]["gear"][0],
            serde_json::json!({"id": "hat", "label": "Hat", "picture": "wardrobe/pear.hat.png"})
        );
        let bare = image::open(out.join("wardrobe/pear.png")).unwrap().into_rgba8();
        assert_eq!(bare.dimensions(), (16, 16));
        assert!(bare.pixels().any(|pixel| pixel.0[3] > 0), "the picture is not empty");
        let from_master = image::open(out.join("wardrobe/pear.hat.png")).unwrap().into_rgba8();
        assert_eq!(bare, from_master, "a sheet and the master it was exported from show the same frame");
    }

    #[test]
    fn a_list_the_site_could_not_use_fails_the_export() {
        let folder = tempfile::tempdir().unwrap();
        let write = |listing: &WardrobeListing| write(listing, folder.path());
        assert!(matches!(write(&WardrobeListing::default()), Err(WardrobeExportError::Empty)));
        assert!(matches!(write(&listing("no such clip")), Err(WardrobeExportError::Sheet(_))));
        let mut missing = listing("idle");
        missing.looks[1].gear[0].1 = ListedGear::Sheet("absent.png".to_owned());
        assert!(matches!(write(&missing), Err(WardrobeExportError::Sheet(_))));
        let mut twice = listing("idle");
        twice.looks[1].choice = twice.looks[0].choice;
        assert!(matches!(write(&twice), Err(WardrobeExportError::Choice(_))));
        let mut unsafe_id = listing("idle");
        unsafe_id.looks[0].choice = Choice::new("../pear", "look", "A look");
        assert!(matches!(write(&unsafe_id), Err(WardrobeExportError::Choice(_))));
        let mut misfit = listing("idle");
        misfit.looks[1].gear[0].1 = ListedGear::Sheet("ref_indexed_background.png".to_owned());
        assert!(matches!(write(&misfit), Err(WardrobeExportError::Layout(_))));
        assert!(!folder.path().join("out").exists(), "a refused list leaves nothing behind");
    }
    #[test]
    fn gear_for_slots_is_listed_as_layers_that_go_over_one_body() {
        const SLOTS: [Slot; 2] = [
            Slot { worn_on: GearSlot::Neck, name: Choice::new("neck", "slot.neck", "Collar"), gear: &["bow"] },
            Slot { worn_on: GearSlot::Head, name: Choice::new("head", "slot.head", "Hat"), gear: &["hat"] },
        ];
        let folder = tempfile::tempdir().unwrap();
        let layer = |dyes: &[([u8; 3], [u8; 3])]| ListedLayer { sheet: "two_layers.png".to_owned(), corner: [0, 0], dyes: dyes.to_vec() };
        let mut slotted = listing("idle");
        slotted.rules = GearRules { slots: &SLOTS, clashes: &[("bow", "hat")] };
        slotted.looks.truncate(1);
        slotted.looks[0].bare = Some(layer(&[]));
        slotted.looks[0].gear = vec![(Choice::new("bow", "gear.bow", "Bow"), ListedGear::Layer(layer(&[]))), (HAT, ListedGear::Layer(layer(&[])))];
        write(&slotted, folder.path()).unwrap();
        let out = folder.path().join("out");
        let written: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(out.join("wardrobe.json")).unwrap()).unwrap();
        assert_eq!(written["slots"], serde_json::json!([{"id": "neck", "label": "Collar"}, {"id": "head", "label": "Hat"}]));
        assert_eq!(written["clashes"], serde_json::json!([["bow", "hat"]]));
        assert_eq!(written["looks"][0]["body"], "wardrobe/pear.only.body.png");
        assert_eq!(
            written["looks"][0]["gear"][1],
            serde_json::json!({"id": "hat", "label": "Hat", "picture": "wardrobe/pear.hat.png", "slot": "head", "layer": "wardrobe/pear.hat.layer.png"})
        );
        for file in ["pear.png", "pear.only.body.png", "pear.bow.png", "pear.bow.layer.png"] {
            assert_eq!(image::open(out.join("wardrobe").join(file)).unwrap().into_rgba8().dimensions(), (16, 16), "{file}");
        }

        let other = tempfile::tempdir().unwrap();
        let mut outside = slotted.clone();
        for corner in [[1, 0], [u32::MAX, 0]] {
            outside.looks[0].bare = Some(ListedLayer { corner, ..layer(&[]) });
            assert!(matches!(write(&outside, other.path()), Err(WardrobeExportError::Fit(_))));
        }
        let mut doubled = slotted.clone();
        doubled.rules.slots = &[SLOTS[0], Slot { gear: &["hat"], ..SLOTS[0] }];
        assert!(matches!(write(&doubled, other.path()), Err(WardrobeExportError::Slots)));
        slotted.looks[0].gear.push((Choice::new("cape", "gear.cape", "Cape"), ListedGear::Layer(layer(&[]))));
        assert!(matches!(write(&slotted, other.path()), Err(WardrobeExportError::Fit(_))), "a piece with no slot");
    }
}
