//! Optional local arcade profiles. Games open one roster at startup, edit a clone
//! of its players, and submit only on Apply. Dropping a clone leaves play unchanged.

mod identity;
mod model;
mod outfit;
mod site;
mod site_store;
mod storage;
#[cfg(target_arch = "wasm32")]
pub(crate) mod web;
pub use identity::{PlayerCode, PlayerColor, PlayerIdentity, SeatIdentities, CODE_LIMIT};
pub use model::{
    EditError, Players, Profile, ProfileId, Seat, NAME_CHARACTERS, NAME_LIMIT,
    PROFILE_LIMIT,
};
pub use outfit::{GearSlot, Outfit};
pub use site::{SiteProfile, SiteProfiles};

use std::{path::PathBuf, rc::Rc};

/// Status for the host's localized notice. Play can continue in every state.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SaveStatus {
    /// Loaded successfully or no document exists yet.
    Ready,
    /// Browser lock request in flight. Keep Apply disabled.
    Saving,
    /// The last submitted bytes were read back successfully.
    Saved,
    /// In-memory roster, failed read, or oversized document.
    Unavailable,
    /// A different schema owns the slot.
    Unsupported,
    /// Invalid document preserved. Only confirmed recovery can replace it.
    Damaged,
    /// All recovery slots hold different backups. No data was overwritten.
    BackupsFull,
    /// A peer changed the roster. Reload explicitly before further saves.
    Conflict,
    /// Session-only after a failed write or lock request. Retry explicitly.
    Retry,
}

/// A game's active roster and last observed storage baseline.
pub struct Roster {
    path: Option<PathBuf>,
    players: Players,
    baseline: Option<String>,
    status: SaveStatus,
    pending: Option<(storage::Completion, String)>,
    site: Option<site_store::SiteStore>,
}

impl Default for Roster {
    fn default() -> Self {
        Self::open(None)
    }
}

impl Roster {
    /// Open an isolated game roster. Invalid slugs fall back to memory.
    pub fn for_game(slug: &str) -> Self {
        Self::open(storage::slot(slug))
    }

    /// The website's profiles, when the page showing this game saves changes to them. Everywhere
    /// else, the players saved for this game alone, as [`for_game`](Self::for_game) reads them.
    pub fn for_player_profiles(slug: &str) -> Self {
        let earlier = Self::for_game(slug);
        #[cfg(target_arch = "wasm32")]
        if let Some(saver) = web::page_saver() {
            return Self::at_site(&SiteProfiles::for_game(slug), saver, earlier.players);
        }
        earlier
    }

    #[cfg(any(target_arch = "wasm32", all(test, feature = "player-menu")))]
    pub(crate) fn at_site(site: &SiteProfiles, saver: site_store::Saver, earlier: Players) -> Self {
        let (store, players) = site_store::SiteStore::open(site, saver, earlier);
        Self {
            path: None,
            players,
            baseline: None,
            status: SaveStatus::Ready,
            pending: None,
            site: Some(store),
        }
    }

    /// Whether these are the website's profiles, which only the website names, copies and deletes.
    pub fn is_site(&self) -> bool {
        self.site.is_some()
    }

    /// The players this browser saved for this game before the website held them. None unless these
    /// are the website's profiles.
    pub fn earlier(&self) -> Option<&Players> {
        self.site.as_ref().map(|store| &store.earlier)
    }

    fn open(path: Option<PathBuf>) -> Self {
        let (document, baseline, status) = path.as_deref().map(storage::load).unwrap_or((
            model::Document::default(),
            None,
            SaveStatus::Unavailable,
        ));
        Self {
            path,
            players: Players::from_document(document),
            baseline,
            status,
            pending: None,
            site: None,
        }
    }

    /// [`for_game`](Self::for_game) at a file of a test's choosing.
    #[cfg(all(any(test, feature = "test-support"), not(target_arch = "wasm32")))]
    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self::open(Some(path.into()))
    }

    /// Whether a change could still be saved. False for a test's or the editor's players, and
    /// for a save this build must leave alone: damaged, unreadable or changed by someone else.
    pub fn can_save(&self) -> bool {
        (self.path.is_some() || self.is_site())
            && matches!(
                self.status,
                SaveStatus::Ready | SaveStatus::Saving | SaveStatus::Saved | SaveStatus::Retry
            )
    }

    /// Clone to edit, or borrow to render the committed look.
    pub fn players(&self) -> &Players {
        &self.players
    }

    /// Poll once per frame while the browser is saving.
    pub fn poll(&mut self) -> SaveStatus {
        if let Some(store) = &mut self.site {
            self.status = store.poll(&mut self.players).unwrap_or(self.status);
        }
        if let Some((completion, text)) = &mut self.pending {
            if let Some(status) = completion.take() {
                if status == SaveStatus::Saved {
                    self.baseline = Some(std::mem::take(text));
                }
                self.status = status;
                self.pending = None;
            }
        }
        self.status
    }

    /// Apply a complete draft in memory, then persist only changes to named players or seats.
    pub fn apply(&mut self, draft: &Players) -> Result<SaveStatus, EditError> {
        if self.poll() == SaveStatus::Saving {
            return Err(EditError::Busy);
        }
        if !Rc::ptr_eq(&self.players.revision, &draft.revision) {
            return Err(EditError::Stale);
        }
        if let Some(store) = &mut self.site {
            self.players = draft.clone();
            self.players.revision = Rc::new(());
            // What the page refused is sent again only by an explicit retry, even with a later change.
            if self.status != SaveStatus::Retry {
                self.status = store.save(&self.players);
            }
            return Ok(self.poll());
        }
        let changed = self.players.document != draft.document;
        let text = storage::encode(&draft.document).ok_or(EditError::Invalid)?;
        self.players = draft.clone();
        self.players.revision = Rc::new(());
        if changed && matches!(self.status, SaveStatus::Ready | SaveStatus::Saved) {
            self.submit(text, false);
        } else if !changed && self.status == SaveStatus::Saved {
            self.status = SaveStatus::Ready;
        }
        Ok(self.poll())
    }

    fn submit(&mut self, text: String, recover: bool) {
        if let Some(path) = self.path.clone() {
            let completion = storage::save(path, self.baseline.clone(), text.clone(), recover);
            self.pending = Some((completion, text));
            self.status = SaveStatus::Saving;
        }
    }

    /// Retry a failed write with all session edits. Never overrides a peer conflict.
    pub fn retry(&mut self) -> SaveStatus {
        if self.poll() == SaveStatus::Retry {
            if let Some(store) = &mut self.site {
                self.status = store.save(&self.players);
                return self.poll();
            }
            if let Some(text) = storage::encode(&self.players.document) {
                self.submit(text, false);
            }
        }
        self.poll()
    }

    /// After confirmation, preserve the damaged bytes separately before saving session data.
    pub fn recover_confirmed(&mut self) -> SaveStatus {
        if self.poll() == SaveStatus::Damaged {
            if let Some(text) = storage::encode(&self.players.document) {
                self.submit(text, true);
            }
        }
        self.poll()
    }

    /// At title only, discard session edits after explicit confirmation and a successful read.
    pub fn reload_confirmed(&mut self) -> SaveStatus {
        if self.poll() == SaveStatus::Saving {
            return SaveStatus::Saving;
        }
        let fresh = Self::open(self.path.clone());
        let status = fresh.status;
        if status == SaveStatus::Ready {
            *self = fresh;
        } else {
            self.status = status;
            self.baseline = fresh.baseline;
            self.players.revision = Rc::new(());
        }
        status
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
