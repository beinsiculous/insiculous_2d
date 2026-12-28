//! What a game's players can wear, as a list the site reads to offer the same choices.

use super::{Choice, GearRules, SheetLook};
use crate::players::GearSlot;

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
    /// What a slot shows until a piece takes its place, such as a chicken's own crest.
    pub usual: Vec<(GearSlot, ListedLayer)>,
    /// Each piece of gear, in menu order.
    pub gear: Vec<(Choice, ListedGear)>,
}

/// One cell of a look's picture.
#[derive(Clone, Debug)]
pub struct ListedCell {
    /// The clip whose first frame it shows.
    pub clip: String,
    /// How many cells from the left and from the top of the picture it goes.
    pub place: [u32; 2],
}

/// Every look a game offers, in menu order. The first bare one is the default.
#[derive(Clone, Debug, Default)]
pub struct WardrobeListing {
    /// The looks.
    pub looks: Vec<ListedLook>,
    /// What the picture shows: one cell of the sheet, or several for a character built out of them.
    pub cells: Vec<ListedCell>,
    /// How the gear can be combined.
    pub rules: GearRules,
}

impl WardrobeListing {
    /// How many cells across and down the picture is.
    #[cfg(not(target_arch = "wasm32"))]
    fn span(&self) -> [u32; 2] {
        [0, 1].map(|axis| self.cells.iter().map(|cell| cell.place[axis]).max().map_or(1, |last| last + 1))
    }

    /// A picture of one cell: the first frame of `clip`.
    pub fn one_cell(clip: &str) -> Vec<ListedCell> {
        vec![ListedCell { clip: clip.to_owned(), place: [0, 0] }]
    }

    /// List the same sheets a game gives [`Wardrobe::load_sheets`](super::Wardrobe::load_sheets).
    pub fn from_sheets(looks: &[SheetLook], clip: &str) -> Self {
        let looks = looks
            .iter()
            .map(|look| ListedLook {
                choice: look.choice,
                sheet: look.bare.path.to_owned(),
                bare: None,
                usual: Vec::new(),
                gear: look.gear.iter().map(|(choice, sheet)| (*choice, ListedGear::Sheet(sheet.path.to_owned()))).collect(),
            })
            .collect();
        Self { looks, cells: Self::one_cell(clip), rules: GearRules::default() }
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
        /// What each slot shows while it is empty.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        usual: Vec<Usual>,
        gear: Vec<Item>,
    }

    #[derive(Serialize)]
    struct Usual {
        slot: GearSlot,
        layer: String,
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
            let mut frames = Vec::new();
            for cell in &self.listing.cells {
                let (frame, layout) = frame_picture(self.asset_base, sheet, &cell.clip)?;
                if *self.layout.get_or_insert_with(|| layout.clone()) != layout {
                    return Err(WardrobeExportError::Layout(sheet.to_owned()));
                }
                frames.push((frame, [0, 0]));
            }
            let size = frames.first().map_or((1, 1), |(frame, _)| frame.dimensions());
            Ok(self.lay_out(&frames, size))
        }

        /// One picture of the listed cells, each `size`, from a frame for each and its corner in its cell.
        fn lay_out(&self, frames: &[(RgbaImage, [u32; 2])], size: (u32, u32)) -> RgbaImage {
            let [across, down] = self.listing.span();
            let mut picture = RgbaImage::new(across * size.0, down * size.1);
            for (cell, (frame, [left, top])) in self.listing.cells.iter().zip(frames) {
                let [column, row] = cell.place;
                imageops::replace(&mut picture, frame, (column * size.0 + left).into(), (row * size.1 + top).into());
            }
            picture
        }

        /// The layer alone, in a picture whose cells are `size`.
        fn layer(&self, layer: &ListedLayer, size: (u32, u32)) -> Result<RgbaImage, WardrobeExportError> {
            let [left, top] = layer.corner;
            let is_inside = |corner: u32, length: u32, room: u32| corner.checked_add(length).is_some_and(|end| end <= room);
            let mut frames = Vec::new();
            for cell in &self.listing.cells {
                let frame = dyed_frame(self.asset_base, &layer.sheet, &cell.clip, &layer.dyes)?;
                if !is_inside(left, frame.width(), size.0) || !is_inside(top, frame.height(), size.1) {
                    return Err(WardrobeExportError::Fit(layer.sheet.clone()));
                }
                frames.push((frame, layer.corner));
            }
            Ok(self.lay_out(&frames, size))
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
            let [across, down] = self.listing.span();
            let cell = (body.width() / across, body.height() / down);
            let mut usual = Vec::new();
            for slot in GearSlot::BACK_TO_FRONT {
                for (_, layer) in look.usual.iter().filter(|(worn_on, _)| *worn_on == slot) {
                    usual.push((slot, self.layer(layer, cell)?));
                }
            }
            // The look with `piece` on, over whatever goes beneath it and under whatever goes above.
            let dressed = |piece: &RgbaImage, slot: Option<GearSlot>| {
                let mut picture = body.clone();
                let depth = |slot| GearSlot::BACK_TO_FRONT.iter().position(|other| Some(*other) == slot);
                let mut layers: Vec<_> = usual.iter().map(|(worn_on, layer)| (Some(*worn_on), layer)).filter(|(worn_on, _)| *worn_on != slot).collect();
                layers.push((slot, piece));
                layers.sort_by_key(|(worn_on, _)| depth(*worn_on));
                for (_, layer) in layers {
                    imageops::overlay(&mut picture, layer, 0, 0);
                }
                picture
            };
            let nothing = RgbaImage::new(body.width(), body.height());
            let (picture, own_body) = match &look.bare {
                None if usual.is_empty() => (body.clone(), None),
                bare => {
                    let bare = bare.as_ref().map(|layer| self.layer(layer, cell)).transpose()?.unwrap_or(nothing);
                    (dressed(&bare, None), Some(self.keep(format!("{base}.only.body"), body.clone())))
                }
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
                        let layer = self.layer(layer, cell)?;
                        // One piece at a time is never laid over another, so its own picture is enough.
                        let alone = slot.is_some().then(|| self.keep(format!("{name}.layer"), layer.clone()));
                        (dressed(&layer, slot), alone)
                    }
                };
                // Pieces from two slots can only be put together from layers.
                if slot.is_some() && layer.is_none() {
                    return Err(WardrobeExportError::Fit(name));
                }
                gear.push(Item { id: choice.id, label: label(*choice, self.strings), picture: self.keep(name, picture), slot, layer });
            }
            let usual = usual
                .into_iter()
                .map(|(slot, layer)| {
                    let name = format!("{base}.usual.{}", format!("{slot:?}").to_lowercase());
                    Usual { slot, layer: self.keep(name, layer) }
                })
                .collect();
            Ok(Look { bare, body: own_body, usual, gear })
        }
    }

    impl WardrobeListing {
        /// Write the list to `path` and a picture of every look and piece of gear into a
        /// `wardrobe` folder beside it. A look the game could not load fails the export
        /// before anything is written.
        pub fn write(&self, path: &Path, asset_base: &Path, strings: &Strings) -> Result<(), WardrobeExportError> {
            if self.looks.is_empty() || self.cells.is_empty() {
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
            usual: Vec::new(),
            gear: vec![(HAT, ListedGear::Sheet("two_layers.aseprite".to_owned()))],
        };
        WardrobeListing { looks: vec![look("pear"), look("plum")], cells: WardrobeListing::one_cell(clip), rules: GearRules::default() }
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
    fn a_character_of_several_cells_is_put_together_in_one_picture() {
        let folder = tempfile::tempdir().unwrap();
        let mut built = listing("idle");
        built.looks.truncate(1);
        built.looks[0].bare = Some(ListedLayer { sheet: "two_layers.png".to_owned(), corner: [0, 0], dyes: Vec::new() });
        built.cells = [[0, 1], [1, 1], [1, 0]].map(|place| ListedCell { clip: "idle".to_owned(), place }).to_vec();
        write(&built, folder.path()).unwrap();
        let read = |name: &str| image::open(folder.path().join("out/wardrobe").join(name)).unwrap().into_rgba8();
        let picture = read("pear.png");
        assert_eq!(picture.dimensions(), (32, 32));
        let cell = |left, top| image::imageops::crop_imm(&picture, left, top, 16, 16).to_image();
        assert!(cell(0, 0).pixels().all(|pixel| pixel.0[3] == 0), "no cell goes there");
        assert_eq!(cell(0, 16), cell(16, 0));
        assert!(cell(16, 16).pixels().any(|pixel| pixel.0[3] > 0));
        built.cells.clear();
        assert!(matches!(write(&built, folder.path()), Err(WardrobeExportError::Empty)));
    }

    #[test]
    fn a_slot_shows_its_usual_piece_until_another_takes_its_place() {
        const SLOTS: [Slot; 2] = [
            Slot { worn_on: GearSlot::Neck, name: Choice::new("neck", "slot.neck", "Collar"), gear: &["bow"] },
            Slot { worn_on: GearSlot::Head, name: Choice::new("head", "slot.head", "Hat"), gear: &["hat"] },
        ];
        let folder = tempfile::tempdir().unwrap();
        let layer = || ListedLayer { sheet: "two_layers.png".to_owned(), corner: [0, 0], dyes: Vec::new() };
        let mut crested = listing("idle");
        crested.rules = GearRules { slots: &SLOTS, clashes: &[] };
        crested.looks.truncate(1);
        crested.looks[0].usual = vec![(GearSlot::Head, layer()), (GearSlot::Neck, layer())];
        crested.looks[0].gear = vec![(HAT, ListedGear::Layer(layer()))];
        write(&crested, folder.path()).unwrap();
        let out = folder.path().join("out");
        let written: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(out.join("wardrobe.json")).unwrap()).unwrap();
        assert_eq!(
            written["looks"][0]["usual"],
            serde_json::json!([{"slot": "neck", "layer": "wardrobe/pear.usual.neck.png"}, {"slot": "head", "layer": "wardrobe/pear.usual.head.png"}])
        );
        assert_eq!(written["looks"][0]["body"], "wardrobe/pear.only.body.png");
        assert!(out.join("wardrobe/pear.usual.head.png").exists());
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
