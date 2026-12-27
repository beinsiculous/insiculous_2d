//! The game supplies the available pairs after validating its sheets.
use crate::{
    assets::{sprite_sheet::SpriteSheet, AssetManager},
    localization::Strings,
    players::{Outfit, Players, Seat},
};
use glam::Vec2;
use ui::{Color, ImageRotation, Rect, UIContext};

/// One stable key and a label resolved at draw time.
#[derive(Clone, Copy, Debug)]
pub struct Choice {
    /// Saved identifiers use 1–64 ASCII letters, digits, underscores or hyphens.
    /// Preview poses instead name a game-defined action.
    pub id: &'static str,
    /// Locale key.
    pub key: &'static str,
    /// Fallback for games without tables.
    pub label: &'static str,
}

impl Choice {
    /// Define an option using the same ID for all locales.
    pub const fn new(id: &'static str, key: &'static str, label: &'static str) -> Self {
        Self { id, key, label }
    }
    pub(super) fn text(self, strings: &Strings) -> &str {
        strings.tr_or(self.key, self.label)
    }
}

/// Each base can always be worn bare.
pub struct Base {
    /// Look without equipment.
    pub choice: Choice,
    /// Only items available in all required roles.
    pub gear: Vec<Choice>,
}

/// A game's available looks and a sequence of poses to sample.
pub struct Catalog {
    pub(super) bases: Vec<Base>,
    pub(super) poses: Vec<Choice>,
    pub(super) default: Outfit,
    guest_defaults: [Option<Outfit>; 2],
    pub(super) missing: bool,
}

impl Catalog {
    /// Empty catalogs should leave the title and pause menus unchanged.
    pub fn new(bases: Vec<Base>, poses: Vec<Choice>) -> Option<Self> {
        let default = Outfit::new(bases.first()?.choice.id, None);
        poses.first()?;
        for (index, base) in bases.iter().enumerate() {
            if !Outfit::new(base.choice.id, None).valid()
                || bases[..index]
                    .iter()
                    .any(|other| other.choice.id == base.choice.id)
                || base.gear.iter().enumerate().any(|(slot, gear)| {
                    !Outfit::new(base.choice.id, Some(gear.id)).valid()
                        || base.gear[..slot].iter().any(|other| other.id == gear.id)
                })
            {
                return None;
            }
        }
        Some(Self {
            bases,
            poses,
            default,
            guest_defaults: [None, None],
            missing: false,
        })
    }

    /// Show a session notice when an optional variant failed to load.
    pub fn with_missing_art(mut self, missing: bool) -> Self {
        self.missing = missing;
        self
    }

    pub(super) fn set_guest_base(&mut self, seat: Seat, base: Choice) {
        self.guest_defaults[seat as usize] = self
            .bases
            .iter()
            .find(|available| available.choice.id == base.id)
            .map(|available| Outfit::new(available.choice.id, None));
    }

    pub(super) fn starting_look(&self, seat: Seat) -> Option<&Outfit> {
        self.guest_defaults.iter().any(Option::is_some).then(|| {
            self.guest_defaults[seat as usize]
                .as_ref()
                .unwrap_or(&self.default)
        })
    }

    pub(super) fn look<'a>(&'a self, players: &'a Players, seat: Seat) -> &'a Outfit {
        if players.chosen_look(seat).is_none() {
            return self.starting_look(seat).unwrap_or(&self.default);
        }
        players.resolved(seat, &self.default, |look| {
            self.bases.iter().any(|base| {
                base.choice.id == look.base
                    && look
                        .accessory
                        .as_ref()
                        .is_none_or(|gear| base.gear.iter().any(|item| item.id == gear))
            })
        })
    }

    pub(super) fn indices(&self, look: &Outfit) -> (usize, usize) {
        let base = self
            .bases
            .iter()
            .position(|base| base.choice.id == look.base)
            .unwrap_or(0);
        let gear = self.bases[base]
            .gear
            .iter()
            .position(|item| Some(item.id) == look.accessory.as_deref())
            .map_or(0, |index| index + 1);
        (base, gear)
    }
}

/// Only admit a texture with exactly the reference sheet's sampling, dimensions and timeline.
/// A shared grid implies identical normalized rectangles for every frame.
pub fn matching_sheet(
    assets: &AssetManager,
    reference: &SpriteSheet,
    candidate: &SpriteSheet,
) -> bool {
    assets.same_size_and_filters(reference.texture, candidate.texture)
        && reference.grid == candidate.grid
        && reference.clips == candidate.clips
}

/// Switch between validated variants while retaining the currently displayed pose.
pub fn wear(sprite: &mut ecs::sprite_components::Sprite, sheet: &SpriteSheet) {
    sprite.texture_handle = sheet.texture.id;
}

/// One preview sample. For composite actors, use the same cell dimensions and
/// rotation for every layer. Pad smaller parts with transparency so the layers
/// scale together and snap to the same physical pixels.
pub struct Preview<'a> {
    /// The human role being edited.
    pub seat: Seat,
    /// Validated pair from the draft.
    pub look: &'a Outfit,
    /// Current game-defined preview action.
    pub pose: Choice,
    /// Preview-only time, independent of simulation time.
    pub seconds: f32,
    /// Signed single-frame steps from the sampled pose.
    pub frame_offset: i32,
    /// Clipped area in UI points.
    pub bounds: Rect,
}

impl Preview<'_> {
    /// Loop the requested clip for inspection, including normally one-shot poses.
    pub fn cell(&self, sheet: &SpriteSheet, clip: &str) -> Option<u32> {
        let animation = &sheet.clips.iter().find(|(name, _)| name == clip)?.1;
        let frames = animation.frame_indices.len();
        if frames == 0 || !animation.fps.is_finite() || animation.fps <= 0.0 {
            return None;
        }
        let position = (self.seconds * animation.fps).floor() as i64;
        let index =
            (position.saturating_add(i64::from(self.frame_offset))).rem_euclid(frames as i64);
        animation.frame_indices.get(index as usize).copied()
    }

    /// Draw a single-sheet preview at an integer scale when the viewport permits.
    pub fn draw(&self, ui: &mut UIContext, sheet: &SpriteSheet, clip: &str, cell_pixels: Vec2) {
        self.draw_rotated(ui, sheet, clip, cell_pixels, ImageRotation::Upright);
    }

    /// Fit a turned pose to the preview using the same atlas cell as the live sprite.
    /// Supply the original, unturned cell size.
    pub fn draw_rotated(
        &self,
        ui: &mut UIContext,
        sheet: &SpriteSheet,
        clip: &str,
        cell_pixels: Vec2,
        rotation: ImageRotation,
    ) {
        let Some(cell) = self.cell(sheet, clip) else {
            return;
        };
        ui.image_region_rotated(
            self.fitted(ui, rotation.oriented_size(cell_pixels)),
            sheet.texture.id,
            Color::new(1., 1., 1., 1.),
            sheet.grid.uv_rect(cell),
            rotation,
        );
    }

    /// Where a cell this many pixels in size is drawn: at an integer scale when the viewport
    /// permits, in the middle, on whole physical pixels.
    pub(super) fn fitted(&self, ui: &UIContext, cell_pixels: Vec2) -> Rect {
        let fit = (self.bounds.width / cell_pixels.x).min(self.bounds.height / cell_pixels.y);
        let scale = if fit >= 1.0 { fit.floor() } else { fit };
        // A half-pixel origin can put the pixel centers on texel boundaries.
        // Keep the nearest full pixel that still fits the preview.
        let size = cell_pixels * scale;
        let target = Rect::centered(self.bounds.center(), size);
        let density = ui.pixels_per_point();
        let origin = target.position() * density;
        let margin = ((self.bounds.size() - size) * 0.5).max(Vec2::ZERO);
        let adjustment = ((origin.round() - origin) / density).clamp(-margin, margin);
        target.translate(adjustment)
    }
}
