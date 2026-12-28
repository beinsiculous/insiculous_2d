//! Clothes for a sprite: other sheets drawn over an entity's own, always on the same frame.

use common::SheetGrid;
use glam::Vec2;
use serde::{Deserialize, Serialize};

use crate::{ComponentMeta, DeriveComponentMeta};

/// Drawn just over the entity's [`Sprite`](crate::sprite_components::Sprite) with that sprite's
/// position, rotation, mirroring, colour and visibility, so it cannot fall out of step with it.
///
/// Its sheet numbers its cells as the wearer's does: the cell the wearer draws is the cell worn,
/// whether an animation, a stopped one or the game chose it. The cells may be smaller, which is the
/// point of it, since gear drawn in cells the wearer's size costs as much memory as a second wearer.
/// The engine's default `Game::render` honours it, except on a [`SpriteTiling`](crate::SpriteTiling)
/// sprite. The two blend one after the other, so a wearer faded by his alpha shows through his gear.
/// It names a loaded texture, so a scene does not save it. Several pieces at once are [`WornSprites`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, DeriveComponentMeta)]
pub struct WornSprite {
    /// The gear sheet's texture handle id.
    pub texture_handle: u32,
    /// How the gear sheet is cut into cells.
    pub grid: SheetGrid,
    /// How the wearer's sheet is.
    pub wearer_grid: SheetGrid,
    /// The gear cell's size, as a share of the wearer's cell.
    pub size: Vec2,
    /// From the centre of the wearer's cell to the centre of the gear's, as a share of the
    /// wearer's cell, before mirroring and rotation. Y points up.
    pub offset: Vec2,
}

impl Default for WornSprite {
    fn default() -> Self {
        Self { texture_handle: 0, grid: SheetGrid::new(1, 1), wearer_grid: SheetGrid::new(1, 1), size: Vec2::ONE, offset: Vec2::ZERO }
    }
}

impl WornSprite {
    /// Gear whose cell is `cell` pixels, centred `offset` pixels (Y up) from the centre of a
    /// wearer's cell of `wearer_cell` pixels.
    pub fn new(texture_handle: u32, grid: SheetGrid, cell: Vec2, wearer_grid: SheetGrid, wearer_cell: Vec2, offset: Vec2) -> Self {
        Self { texture_handle, grid, wearer_grid, size: cell / wearer_cell, offset: offset / wearer_cell }
    }

    /// The gear's region while the wearer draws `drawn` of his own sheet. `None` when that is not
    /// one cell of it, or the gear has no such cell.
    pub fn region(&self, drawn: [f32; 4]) -> Option<[f32; 4]> {
        self.grid.uv_rect_checked(self.wearer_grid.cell_at(drawn)?)
    }
}

/// Several pieces of gear on one entity, the innermost first: each is drawn over those before it, and
/// all of them as [`WornSprite`] says. A piece without the cell the wearer draws is left out and the
/// rest are still drawn. An entity with a [`WornSprite`] too wears that one innermost.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, DeriveComponentMeta)]
pub struct WornSprites(pub Vec<WornSprite>);

impl FromIterator<WornSprite> for WornSprites {
    fn from_iter<Pieces: IntoIterator<Item = WornSprite>>(pieces: Pieces) -> Self {
        Self(pieces.into_iter().collect())
    }
}

impl<'worn> IntoIterator for &'worn WornSprites {
    type Item = &'worn WornSprite;
    type IntoIter = std::slice::Iter<'worn, WornSprite>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}
