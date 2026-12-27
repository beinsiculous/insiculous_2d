//! What a game's players can wear, as a list the site reads to offer the same choices.

use super::{Choice, SheetLook};

/// One look, and the gear drawn for it. Each names the sheet its picture is cut from.
#[derive(Clone, Debug)]
pub struct ListedLook {
    /// The look without gear.
    pub choice: Choice,
    /// Its sheet, relative to the asset base.
    pub sheet: String,
    /// Each piece of gear and the sheet that shows it on this look.
    pub gear: Vec<(Choice, String)>,
}

/// Every look a game offers, in menu order. The first bare one is the default.
#[derive(Clone, Debug, Default)]
pub struct WardrobeListing {
    /// The looks.
    pub looks: Vec<ListedLook>,
    /// The clip whose first frame is the picture.
    pub clip: String,
}

impl WardrobeListing {
    /// List the same sheets a game gives [`Wardrobe::load_sheets`](super::Wardrobe::load_sheets).
    pub fn from_sheets(looks: &[SheetLook], clip: &str) -> Self {
        let looks = looks
            .iter()
            .map(|look| ListedLook {
                choice: look.choice,
                sheet: look.bare.path.to_owned(),
                gear: look.gear.iter().map(|(choice, sheet)| (*choice, sheet.path.to_owned())).collect(),
            })
            .collect();
        Self { looks, clip: clip.to_owned() }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod export {
    use std::{collections::HashSet, fs, io, path::Path};

    use image::RgbaImage;
    use serde::Serialize;

    use super::{Choice, WardrobeListing};
    use crate::{
        assets::{frame_picture::{frame_picture, SheetLayout}, AssetError},
        localization::Strings,
        players::Outfit,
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
        looks: Vec<Look>,
    }

    #[derive(Serialize)]
    struct Look {
        #[serde(flatten)]
        bare: Item,
        gear: Vec<Item>,
    }

    #[derive(Serialize)]
    struct Item {
        id: &'static str,
        label: String,
        /// Relative to the manifest.
        picture: String,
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
        fn item(&mut self, choice: Choice, outfit: Outfit, sheet: &str) -> Result<Item, WardrobeExportError> {
            let name = match &outfit.accessory {
                Some(gear) => format!("{}.{gear}.png", outfit.base),
                None => format!("{}.png", outfit.base),
            };
            if !outfit.valid() || !self.seen.insert(outfit) {
                return Err(WardrobeExportError::Choice(name));
            }
            let (picture, layout) = frame_picture(self.asset_base, sheet, &self.listing.clip)?;
            if *self.layout.get_or_insert_with(|| layout.clone()) != layout {
                return Err(WardrobeExportError::Layout(sheet.to_owned()));
            }
            let item = Item { id: choice.id, label: choice.text(self.strings).to_owned(), picture: format!("{PICTURE_FOLDER}/{name}") };
            self.pictures.push((name, picture));
            Ok(item)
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
            let mut writer = Writer { listing: self, asset_base, strings, seen: HashSet::new(), layout: None, pictures: Vec::new() };
            let mut looks = Vec::new();
            for look in &self.looks {
                let base = look.choice.id;
                let bare = writer.item(look.choice, Outfit::new(base, None), &look.sheet)?;
                let gear = look
                    .gear
                    .iter()
                    .map(|(choice, sheet)| writer.item(*choice, Outfit::new(base, Some(choice.id)), sheet))
                    .collect::<Result<_, _>>()?;
                looks.push(Look { bare, gear });
            }
            let mut text = serde_json::to_string_pretty(&Manifest { version: VERSION, looks })?;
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
    use crate::localization::Strings;

    const HAT: Choice = Choice::new("hat", "gear.hat", "Hat");

    fn listing(clip: &str) -> WardrobeListing {
        let look = |id| ListedLook {
            choice: Choice::new(id, "look", "A look"),
            sheet: "two_layers.png".to_owned(),
            gear: vec![(HAT, "two_layers.aseprite".to_owned())],
        };
        WardrobeListing { looks: vec![look("pear"), look("plum")], clip: clip.to_owned() }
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
        missing.looks[1].gear[0].1 = "absent.png".to_owned();
        assert!(matches!(write(&missing), Err(WardrobeExportError::Sheet(_))));
        let mut twice = listing("idle");
        twice.looks[1].choice = twice.looks[0].choice;
        assert!(matches!(write(&twice), Err(WardrobeExportError::Choice(_))));
        let mut unsafe_id = listing("idle");
        unsafe_id.looks[0].choice = Choice::new("../pear", "look", "A look");
        assert!(matches!(write(&unsafe_id), Err(WardrobeExportError::Choice(_))));
        let mut misfit = listing("idle");
        misfit.looks[1].gear[0].1 = "ref_indexed_background.png".to_owned();
        assert!(matches!(write(&misfit), Err(WardrobeExportError::Layout(_))));
        assert!(!folder.path().join("out").exists(), "a refused list leaves nothing behind");
    }
}
