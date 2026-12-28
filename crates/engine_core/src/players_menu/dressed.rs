//! A character in the menus and on the score, with what he wears laid over him as it is in play.
use super::Preview;
use crate::assets::sprite_sheet::SpriteSheet;
use ecs::WornSprite;
use glam::Vec2;
use ui::{Color, Rect, UIContext};

/// Draw one cell of `sheet` upright over `bounds`, and the same cell of each piece `worn` over that,
/// innermost first.
pub fn draw_dressed_cell<'worn>(
    ui: &mut UIContext,
    bounds: Rect,
    sheet: &SpriteSheet,
    worn: impl IntoIterator<Item = &'worn WornSprite>,
    cell: u32,
    is_mirrored: bool,
) {
    let turned = |[left, top, width, height]: [f32; 4]| if is_mirrored { [left + width, top, -width, height] } else { [left, top, width, height] };
    let drawn = sheet.grid.uv_rect(cell);
    ui.image_region(bounds, sheet.texture.id, Color::WHITE, turned(drawn));
    for piece in worn {
        let Some(region) = piece.region(drawn) else { continue };
        // The screen's Y points down.
        let offset = piece.offset * Vec2::new(if is_mirrored { -1.0 } else { 1.0 }, -1.0);
        let place = Rect::centered(bounds.center() + offset * bounds.size(), piece.size * bounds.size());
        ui.image_region(place, piece.texture_handle, Color::WHITE, turned(region));
    }
}

impl Preview<'_> {
    /// Draw an upright single-sheet preview, at an integer scale when the viewport permits, with what he wears.
    pub fn draw_dressed<'worn>(
        &self,
        ui: &mut UIContext,
        sheet: &SpriteSheet,
        worn: impl IntoIterator<Item = &'worn WornSprite>,
        clip: &str,
        cell_pixels: Vec2,
    ) {
        if let Some(cell) = self.cell(sheet, clip) {
            draw_dressed_cell(ui, self.fitted(ui, cell_pixels), sheet, worn, cell, false);
        }
    }
}
