//! One actor sheet per outfit. Games with multiple roles can load their own art bundle.
use super::{Base, Choice, Roster, Wardrobe};
use crate::{
    assets::{sheet_spec::SheetSpec, sprite_sheet::SpriteSheet, AssetManager},
    players_menu::matching_sheet,
    sheet_file::sidecar_path_for,
};

use common::{asset_path::is_aseprite_path, SheetGrid};
use std::path::Path;

/// One bare look and its compatible, fully drawn accessories.
/// The first bare sheet is the required fallback. Its bounds determine placement
/// for the entire set. Draw every pose on that anchor, even if an accessory
/// extends the opaque area. Swapping textures never moves the collider.
#[derive(Clone, Copy)]
pub struct SheetLook {
    /// Saved identifier and localized name of the base.
    pub choice: Choice,
    /// The complete character without an accessory.
    pub bare: SheetSpec,
    /// A sheet for each allowed accessory on this base, in menu order.
    pub gear: &'static [(Choice, SheetSpec)],
}

impl SheetLook {
    /// For the optional asset preloader. The required sheet and its sidecar
    /// must still load even if another look reuses their path. Only use this
    /// for wardrobe files. Exclude paths the game also requires elsewhere.
    pub fn optional_asset(looks: &[Self], path: &str) -> bool {
        let Some(first) = looks.first() else {
            return false;
        };
        let path = Path::new(path);
        let matches = |sheet: &SheetSpec| {
            let source = Path::new(sheet.path);
            source == path || (!is_aseprite_path(source) && sidecar_path_for(source) == path)
        };
        !matches(&first.bare)
            && looks.iter().any(|look| {
                matches(&look.bare) || look.gear.iter().any(|(_, sheet)| matches(sheet))
            })
    }
}

impl<Art> Wardrobe<Art> {
    /// Close the player editor and discard any unapplied draft (used when the
    /// editor stops a play session).
    pub fn close(&mut self, ctx: &mut crate::contexts::GameContext) {
        self.menu.close(ctx);
    }
}

impl Wardrobe<SpriteSheet> {
    /// Resolve a data-only sheet list using the game's already loaded fallback.
    /// The reference must be the first bare sheet. Changes swap textures only,
    /// so every optional sheet must preserve its dimensions, filter and animation.
    pub fn load_sheets(
        roster: Roster,
        assets: &mut AssetManager,
        reference: &SpriteSheet,
        looks: &[SheetLook],
        poses: &[Choice],
    ) -> Option<Self> {
        let required = &looks.first()?.bare;
        let (width, height) = assets.texture_size(reference.texture)?;
        if required.path != reference.path {
            log::error!(
                "Expected first player sheet {}, got {}",
                required.path,
                reference.path
            );
            return None;
        }
        let cell = required.cell;
        if ![cell.x, cell.y]
            .into_iter()
            .all(|axis| axis > 0. && axis.fract() == 0.)
            || cell.x > width as f32
            || cell.y > height as f32
            || SheetGrid::from_cell_size(width, height, cell.x as u32, cell.y as u32)
                != reference.grid
        {
            log::error!(
                "Player sheet {} has cell {cell:?}, grid {:?} and texture {width}x{height}",
                required.path,
                reference.grid,
            );
            return None;
        }
        let bases = looks.iter().map(|look| Base {
            choice: look.choice,
            gear: look.gear.iter().map(|(choice, _)| *choice).collect(),
        });
        Self::load(roster, bases, poses, |outfit| {
            let look = looks.iter().find(|look| look.choice.id == outfit.base)?;
            let sheet = match &outfit.accessory {
                None => &look.bare,
                Some(id) => &look.gear.iter().find(|(choice, _)| choice.id == id)?.1,
            };
            if sheet.cell != required.cell {
                log::warn!("Incompatible player cell size in {}", sheet.path);
                return None;
            }
            if sheet.path == reference.path {
                return Some(reference.clone());
            }
            match assets.load_sprite_sheet(sheet.path) {
                Ok(candidate) if matching_sheet(assets, reference, &candidate) => Some(candidate),
                Ok(_) => {
                    log::warn!("Incompatible player sheet {}", sheet.path);
                    None
                }
                Err(error) => {
                    log::warn!("Cannot load optional player sheet {}: {error}", sheet.path);
                    None
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        players::{Outfit, Seat},
        AssetConfig,
    };
    use glam::Vec2;

    const IDLE: Choice = Choice::new("idle", "pose.idle", "Idle");
    const HAT: Choice = Choice::new("hat", "gear.hat", "Hat");
    const PNG: SheetSpec = SheetSpec {
        path: "two_layers.png",
        cell: Vec2::splat(16.),
        bounds: (Vec2::ZERO, Vec2::splat(16.)),
    };
    const MASTER: SheetSpec = SheetSpec {
        path: "two_layers.aseprite",
        ..PNG
    };
    const LOOKS: [SheetLook; 2] = [
        SheetLook {
            choice: Choice::new("pear", "look.pear", "Pear"),
            bare: PNG,
            gear: &[(HAT, MASTER)],
        },
        SheetLook {
            choice: Choice::new("plum", "look.plum", "Plum"),
            bare: MASTER,
            gear: &[
                (HAT, PNG),
                (
                    Choice::new("bow", "gear.bow", "Bow"),
                    SheetSpec {
                        path: "ref_indexed_palette_alpha.png",
                        ..PNG
                    },
                ),
                (
                    Choice::new("mug", "gear.mug", "Mug"),
                    SheetSpec {
                        path: "missing.png",
                        ..PNG
                    },
                ),
                (
                    Choice::new("cap", "gear.cap", "Cap"),
                    SheetSpec {
                        cell: Vec2::splat(32.),
                        ..MASTER
                    },
                ),
            ],
        },
    ];

    fn assets() -> AssetManager {
        AssetManager::headless(AssetConfig {
            base_path: concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/aseprite").into(),
            ..AssetConfig::default()
        })
    }

    #[test]
    fn optional_paths_cover_masters_and_png_pairs_but_never_the_required_pair() {
        for path in [
            MASTER.path,
            "missing.sheet.ron",
            "ref_indexed_palette_alpha.png",
        ] {
            assert!(SheetLook::optional_asset(&LOOKS, path), "{path}");
        }
        for path in [
            PNG.path,
            "two_layers.sheet.ron",
            "missing.ron",
            "missing.png.bak",
            "else.png",
        ] {
            assert!(!SheetLook::optional_asset(&LOOKS, path), "{path}");
        }
        assert!(!SheetLook::optional_asset(&[], MASTER.path));
        assert!(!SheetLook::optional_asset(&LOOKS[1..], MASTER.path));
        assert!(SheetLook::optional_asset(
            &LOOKS[1..],
            "two_layers.sheet.ron"
        ));
    }

    #[test]
    fn both_source_formats_equip_by_base_and_omit_incompatible_options() {
        let mut assets = assets();
        let reference = assets.load_sprite_sheet(PNG.path).unwrap();
        let mut roster = Roster::default();
        let mut draft = roster.players().clone();
        draft
            .equip(Seat::One, Outfit::new("pear", Some("hat")))
            .unwrap();
        draft
            .equip(Seat::Two, Outfit::new("plum", Some("hat")))
            .unwrap();
        roster.apply(&draft).unwrap();
        let mut wardrobe =
            Wardrobe::load_sheets(roster, &mut assets, &reference, &LOOKS, &[IDLE]).unwrap();
        assert!(wardrobe.menu.catalog.missing);
        assert_eq!(wardrobe.menu.catalog.bases.len(), 2);
        assert!(wardrobe
            .menu
            .catalog
            .bases
            .iter()
            .all(|base| base.gear.len() == 1 && base.gear[0].id == HAT.id));
        wardrobe.local = [true, true];
        assert_eq!(wardrobe.equipped(0).path, MASTER.path);
        assert_eq!(wardrobe.equipped(1).texture, reference.texture);
    }

    #[test]
    fn partial_edges_are_valid_but_different_filters_are_incompatible() {
        let directory = tempfile::tempdir().unwrap();
        for (name, filter) in [("two_layers", "Nearest"), ("soft", "Linear")] {
            image::RgbaImage::new(35, 33)
                .save(directory.path().join(format!("{name}.png")))
                .unwrap();
            std::fs::write(
                directory.path().join(format!("{name}.sheet.ron")),
                format!(
                    r#"SheetFile(version: 1, cell: (16, 16), filter: {filter},
                    clips: [("idle", (frames: [0, 1], fps: 10.0))])"#
                ),
            )
            .unwrap();
        }
        let mut assets = AssetManager::headless(AssetConfig {
            base_path: directory.path().to_string_lossy().into_owned(),
            ..AssetConfig::default()
        });
        let reference = assets.load_sprite_sheet(PNG.path).unwrap();
        let soft = assets.load_sprite_sheet("soft.png").unwrap();
        assert_eq!(reference.grid, soft.grid);
        assert_eq!(reference.clips, soft.clips);
        assert!(!matching_sheet(&assets, &reference, &soft));
        let mut fallback = LOOKS[0];
        fallback.gear = &[(
            HAT,
            SheetSpec {
                path: "soft.png",
                ..PNG
            },
        )];
        let wardrobe = Wardrobe::load_sheets(
            Roster::default(),
            &mut assets,
            &reference,
            &[fallback],
            &[IDLE],
        )
        .unwrap();
        assert!(wardrobe.menu.catalog.bases[0].gear.is_empty());
    }

    #[test]
    fn a_different_cell_size_on_the_required_sheet_rejects_the_catalog() {
        let mut assets = assets();
        let reference = assets.load_sprite_sheet(PNG.path).unwrap();
        let mut looks = LOOKS;
        looks[0].bare.cell.y += 1.;
        assert!(
            Wardrobe::load_sheets(Roster::default(), &mut assets, &reference, &looks, &[IDLE])
                .is_none()
        );
    }

    #[test]
    fn mismatched_fallback_does_not_silently_change_the_required_look() {
        let mut assets = assets();
        let reference = assets.load_sprite_sheet(MASTER.path).unwrap();
        assert!(
            Wardrobe::load_sheets(Roster::default(), &mut assets, &reference, &LOOKS, &[IDLE])
                .is_none()
        );
    }
}
