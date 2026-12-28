//! The game supplies the available pairs after validating its sheets.
use crate::{
    assets::{sprite_sheet::SpriteSheet, AssetManager},
    localization::Strings,
    players::{GearSlot, Outfit, Players, Seat},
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

/// One place gear is worn in a game that lets its players mix pieces.
#[derive(Clone, Copy, Debug)]
pub struct Slot {
    /// Where the piece goes, which decides what it is drawn over.
    pub worn_on: GearSlot,
    /// What this game calls the slot.
    pub name: Choice,
    /// The ids of the gear that goes there, whichever looks have it.
    pub gear: &'static [&'static str],
}

/// How a game's gear can be combined. The default is one piece at a time, with no slot named.
#[derive(Clone, Copy, Debug, Default)]
pub struct GearRules {
    /// The slots, in menu order, each worn somewhere else. Every piece belongs to exactly one.
    pub slots: &'static [Slot],
    /// Pairs from different slots that are never worn together. Choosing one takes the other off.
    pub clashes: &'static [(&'static str, &'static str)],
}

impl GearRules {
    /// Whether every slot has a place of its own, as an outfit holds one piece for each.
    pub(super) fn are_distinct(&self) -> bool {
        self.slots.iter().enumerate().all(|(index, slot)| self.slots[..index].iter().all(|other| other.worn_on != slot.worn_on))
    }
}

const ONLY_SLOT: Choice = Choice::new("gear", "players.gear", "Gear");

/// A game's available looks and a sequence of poses to sample.
pub struct Catalog {
    pub(super) bases: Vec<Base>,
    pub(super) poses: Vec<Choice>,
    pub(super) default: Outfit,
    rules: GearRules,
    /// Every outfit that can be worn, the bare look of each base before the rest of it.
    outfits: Vec<Outfit>,
    guest_defaults: [Option<Outfit>; 2],
    pub(super) missing: bool,
}

impl Catalog {
    /// Empty catalogs should leave the title and pause menus unchanged.
    pub fn new(bases: Vec<Base>, poses: Vec<Choice>) -> Option<Self> {
        Self::with_rules(bases, poses, GearRules::default())
    }

    /// A catalog whose gear is worn in several slots at once. None when a piece has no slot,
    /// or two, or two slots are worn in one place.
    pub fn with_rules(bases: Vec<Base>, poses: Vec<Choice>, rules: GearRules) -> Option<Self> {
        let default = Outfit::new(bases.first()?.choice.id, None);
        poses.first()?;
        if !rules.are_distinct() {
            return None;
        }
        let slots_of = |gear: &str| rules.slots.iter().filter(|slot| slot.gear.contains(&gear)).count();
        for (index, base) in bases.iter().enumerate() {
            if !Outfit::new(base.choice.id, None).valid()
                || bases[..index]
                    .iter()
                    .any(|other| other.choice.id == base.choice.id)
                || base.gear.iter().enumerate().any(|(position, gear)| {
                    !Outfit::new(base.choice.id, Some(gear.id)).valid()
                        || base.gear[..position].iter().any(|other| other.id == gear.id)
                        || (!rules.slots.is_empty() && slots_of(gear.id) != 1)
                })
            {
                return None;
            }
        }
        let mut catalog = Self {
            bases,
            poses,
            default,
            rules,
            outfits: Vec::new(),
            guest_defaults: [None, None],
            missing: false,
        };
        catalog.outfits = catalog.combinations();
        Some(catalog)
    }

    /// Every outfit the rules allow, each after all of its own parts.
    fn combinations(&self) -> Vec<Outfit> {
        let mut all = Vec::new();
        for (index, base) in self.bases.iter().enumerate() {
            let mut outfits = vec![Outfit::new(base.choice.id, None)];
            for (place, _) in self.places() {
                for position in 0..outfits.len() {
                    for gear in self.gear(index, place) {
                        let mut outfit = outfits[position].clone();
                        outfit.put(place, Some(gear.id));
                        if self.goes_together(&outfit) {
                            outfits.push(outfit);
                        }
                    }
                }
            }
            all.extend(outfits);
        }
        all
    }

    fn goes_together(&self, outfit: &Outfit) -> bool {
        let is_worn = |id| outfit.pieces().any(|piece| piece == id);
        !self.rules.clashes.iter().any(|&(one, other)| is_worn(one) && is_worn(other))
    }

    pub(super) fn outfits(&self) -> &[Outfit] {
        &self.outfits
    }

    /// Offer only these outfits, dropping looks and gear that are in none of them. None when
    /// nothing is left.
    pub(super) fn keep(mut self, outfits: Vec<Outfit>) -> Option<Self> {
        self.missing |= outfits.len() < self.outfits.len();
        self.bases.retain(|base| outfits.iter().any(|outfit| outfit.base == base.choice.id));
        for base in &mut self.bases {
            base.gear.retain(|gear| {
                outfits.iter().any(|outfit| outfit.base == base.choice.id && outfit.pieces().any(|piece| piece == gear.id))
            });
        }
        self.default = Outfit::new(self.bases.first()?.choice.id, None);
        self.outfits = outfits;
        Some(self)
    }

    /// Where gear is worn and what each place is called, in menu order. No slot means the only one.
    pub(super) fn places(&self) -> impl Iterator<Item = (Option<GearSlot>, Choice)> {
        let only = self.rules.slots.is_empty().then_some((None, ONLY_SLOT));
        only.into_iter().chain(self.rules.slots.iter().map(|slot| (Some(slot.worn_on), slot.name)))
    }

    /// The gear a base has for one place, in menu order.
    pub(super) fn gear(&self, base: usize, place: Option<GearSlot>) -> impl Iterator<Item = Choice> + '_ {
        let slot = self.rules.slots.iter().find(|slot| Some(slot.worn_on) == place);
        self.bases[base]
            .gear
            .iter()
            .filter(move |gear| slot.is_none_or(|slot| slot.gear.contains(&gear.id)))
            .copied()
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

    pub(super) fn look<'a>(&'a self, players: &Players, seat: Seat) -> &'a Outfit {
        match players.chosen_look(seat) {
            None => self.starting_look(seat).unwrap_or(&self.default),
            Some(saved) => self.find(saved).unwrap_or(&self.default),
        }
    }

    /// The outfit a saved look stands for here. None when a part of it is not offered.
    pub(super) fn find(&self, saved: &Outfit) -> Option<&Outfit> {
        let slot = saved
            .accessory
            .as_deref()
            .and_then(|gear| self.rules.slots.iter().find(|slot| slot.gear.contains(&gear)));
        let mut placed = saved.clone();
        if let Some(slot) = slot {
            let gear = placed.accessory.take();
            if placed.piece(slot.worn_on).is_none() {
                placed.put(Some(slot.worn_on), gear.as_deref());
            }
        }
        self.outfits.iter().find(|outfit| **outfit == placed)
    }

    /// `look` with `piece` in one place. Whatever cannot be worn with it comes off.
    pub(super) fn with_piece(&self, look: &Outfit, place: Option<GearSlot>, piece: Option<&str>) -> Outfit {
        let mut chosen = Outfit::new(&look.base, None);
        chosen.put(place, piece);
        self.add_others(chosen, look, Some(place))
    }

    /// Another base in the same gear, as far as it is made for that base.
    pub(super) fn with_base(&self, look: &Outfit, base: usize) -> Outfit {
        self.add_others(Outfit::new(self.bases[base].choice.id, None), look, None)
    }

    /// Add every piece of `look` that `outfit` has room for and can be worn with.
    fn add_others(&self, mut outfit: Outfit, look: &Outfit, chosen: Option<Option<GearSlot>>) -> Outfit {
        let mut whole = outfit.clone();
        for (place, _) in self.places().filter(|(place, _)| chosen != Some(*place)) {
            whole.put(place, look.piece_in(place));
        }
        // All of it may have art where some part of it has none.
        if self.outfits.contains(&whole) {
            return whole;
        }
        for (place, _) in self.places() {
            if chosen != Some(place) && look.piece_in(place).is_some() {
                let mut fuller = outfit.clone();
                fuller.put(place, look.piece_in(place));
                if self.outfits.contains(&fuller) {
                    outfit = fuller;
                }
            }
        }
        outfit
    }

    pub(super) fn base_index(&self, look: &Outfit) -> usize {
        self.bases
            .iter()
            .position(|base| base.choice.id == look.base)
            .unwrap_or(0)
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

    /// The same preview closer up, so that `part` of a cell fills the area and the rest of it lies
    /// outside. Both are in pixels, `part` from the cell's top left corner. For art with room
    /// around it, which the menu's clipping cuts away.
    #[must_use]
    pub fn close_up(&self, ui: &UIContext, part: Rect, cell_pixels: Vec2) -> Self {
        let density = ui.pixels_per_point();
        let fit = (self.bounds.width / part.width).min(self.bounds.height / part.height);
        let whole = (fit * density).floor();
        let scale = if whole >= 1.0 { whole / density } else { fit };
        let corner = self.bounds.center() - part.center() * scale;
        Self { bounds: Rect::from_pos_size(corner, cell_pixels * scale), ..*self }
    }

    /// Where a cell this many pixels in size is drawn: at an integer scale when the viewport
    /// permits, in the middle, on whole physical pixels. An area made to measure is filled.
    pub(super) fn fitted(&self, ui: &UIContext, cell_pixels: Vec2) -> Rect {
        let fit = (self.bounds.width / cell_pixels.x).min(self.bounds.height / cell_pixels.y);
        let density = ui.pixels_per_point();
        let physical = fit * density;
        let is_filled = (self.bounds.size() - cell_pixels * fit).abs().max_element() < 0.001;
        let is_measured = is_filled && (physical - physical.round()).abs() < 0.001 && physical >= 1.0;
        let scale = if fit >= 1.0 && !is_measured { fit.floor() } else { fit };
        // A half-pixel origin can put the pixel centers on texel boundaries.
        // Keep the nearest full pixel that still fits the preview.
        let size = cell_pixels * scale;
        let target = Rect::centered(self.bounds.center(), size);
        let origin = target.position() * density;
        let margin = ((self.bounds.size() - size) * 0.5).max(Vec2::ZERO);
        let adjustment = ((origin.round() - origin) / density).clamp(-margin, margin);
        target.translate(adjustment)
    }
}
