//! Keep the catalog and the art that passed the game's compatibility checks together.
use super::{Base, Catalog, Choice, Entry, Outcome, PlayersMenu, Preview};
use crate::{
    contexts::GameContext,
    players::{Outfit, Roster, Seat},
};
use ui::UIContext;

mod identity;
mod sheets;
pub use sheets::SheetLook;

/// An outfit can be one sheet, a pair of roles, or a game's own composite.
pub struct Wardrobe<Art> {
    menu: PlayersMenu,
    outfits: Vec<(Outfit, Art)>,
    local: [bool; 2],
    /// Seats this wardrobe filled in `ctx.identities`, which are its to empty.
    seated: [bool; 2],
}

/// Apply the visual change even when the menu consumed this frame.
#[must_use]
pub struct WardrobeUpdate {
    /// Skip game input and simulation, including on the frame the menu closes.
    pub consumed: bool,
    /// Refresh live and detached sprites after Apply, a local/remote
    /// handoff or the start of a new editor play session.
    pub refresh: bool,
    /// The players asked for by [`Wardrobe::ready_to_play`] are ready: start the match now.
    pub begin: bool,
}

impl<Art> Wardrobe<Art> {
    /// Offer only complete outfits. A missing bare look removes that base and
    /// all its gear. The first available bare look supplies the fallback.
    /// List only compatible gear for each base. A failed load of a listed
    /// combination raises the missing art notice. Return None for no catalog.
    pub fn load(
        roster: Roster,
        bases: impl IntoIterator<Item = Base>,
        poses: &[Choice],
        mut load: impl FnMut(&Outfit) -> Option<Art>,
    ) -> Option<Self> {
        let mut outfits = Vec::new();
        let mut available = Vec::new();
        let mut missing = false;
        for Base {
            choice,
            gear: accessories,
        } in bases
        {
            let bare = Outfit::new(choice.id, None);
            let Some(art) = load(&bare) else {
                missing = true;
                continue;
            };
            outfits.push((bare, art));
            let mut gear = Vec::new();
            for item in accessories {
                let look = Outfit::new(choice.id, Some(item.id));
                if let Some(art) = load(&look) {
                    outfits.push((look, art));
                    gear.push(item);
                } else {
                    missing = true;
                }
            }
            available.push(Base { choice, gear });
        }
        let catalog = Catalog::new(available, poses.to_vec())?.with_missing_art(missing);
        Some(Self {
            menu: PlayersMenu::new(roster, catalog),
            outfits,
            local: [false; 2],
            seated: [false; 2],
        })
    }

    /// Choose a bare starting look for a local guest. Preview and gameplay
    /// share this look, which follows the guest through a profile trade.
    /// Explicit choices and named players take priority.
    /// Missing art, CPU and remote actors use the ordinary catalog default.
    /// Configure before the first update. This never changes a save.
    #[must_use]
    pub fn with_guest_base(mut self, seat: Seat, base: Choice) -> Self {
        self.menu.catalog.set_guest_base(seat, base);
        self
    }

    /// Call on local confirmation at title or in response to a pause request.
    /// On success, stop dispatch for this frame. The host keeps its pause
    /// timing in force on opening, while editing and on return to pause.
    pub fn open(&mut self, ctx: &mut GameContext, entry: Entry) -> bool {
        self.menu.open(ctx, entry)
    }

    /// Whether to draw the player editor instead of the rest of the game's UI.
    pub fn is_open(&self) -> bool {
        self.menu.is_open()
    }

    /// Call before other input on every frame, even with the editor closed.
    /// CPU and absent seats are false. Remote controllers are filtered here.
    /// The title editor lets both local players prepare future looks.
    /// Equipped art and labels always follow the humans in the current mode.
    pub fn update(&mut self, ctx: &mut GameContext, humans: [bool; 2]) -> WardrobeUpdate {
        let local = PlayersMenu::local_seats(ctx, Entry::Pause(humans));
        let changed = local != self.local;
        self.local = local;
        if self.menu.is_open() && matches!(self.menu.entry, Entry::Pause(_)) {
            // A mode change during editing must revoke access to an absent seat.
            self.menu.entry = Entry::Pause(humans);
        }
        let outcome = self.menu.update(ctx);
        let refresh = changed || outcome == Outcome::Applied || ctx.play_started();
        if refresh {
            // A code changed from pause waits for the next match, so no match gains two alike.
            self.seat_players(ctx, !matches!(self.menu.entry, Entry::Pause(_)));
        }
        WardrobeUpdate {
            consumed: outcome != Outcome::Inactive,
            refresh,
            begin: outcome == Outcome::Applied && matches!(self.menu.entry, Entry::FirstPlay(_)),
        }
    }

    fn local_seat(&self, index: usize) -> Option<Seat> {
        self.local
            .get(index)
            .copied()
            .filter(|local| *local)
            .map(|_| [Seat::One, Seat::Two][index])
    }

    fn art(&self, look: &Outfit) -> &Art {
        &self
            .outfits
            .iter()
            .find(|(outfit, _)| outfit == look)
            .unwrap_or(&self.outfits[0])
            .1
    }

    /// Committed art for the zero-based gameplay slot, or the bare default
    /// before the first update and for non-local actors.
    pub fn equipped(&self, index: usize) -> &Art {
        self.art(self.menu.look(self.local_seat(index)))
    }

    /// The disambiguated HUD label for a local, named player on a private screen.
    /// With codes it is the name alone: draw it beside `ctx.identities.label`, which tells two
    /// players of one name apart.
    pub fn label(&self, index: usize) -> Option<String> {
        self.menu.hud_label(self.local_seat(index))
    }

    /// Give the game the actual art for its draft, independently of the
    /// outfits being worn in the paused world.
    pub fn draw(
        &self,
        ctx: &mut GameContext,
        draw: impl FnOnce(&mut UIContext, Preview<'_>, &Art),
    ) {
        self.menu.draw(ctx, |ui, preview| {
            let art = self.art(preview.look);
            draw(ui, preview, art);
        });
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod first_play_tests;
#[cfg(test)]
mod tests;
