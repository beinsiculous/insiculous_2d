//! High-score persistence: engine owns the storage, games own the meaning.
//!
//! [`Scores`] keeps the top [`MAX_SCORES_PER_MODE`] entries per game-defined
//! mode string (e.g. `"single"` / `"coop"`), persisted through a
//! [`crate::save_store::JsonSaveSlot`] as pretty JSON — a file like
//! `saves/pong_scores.json` natively, a localStorage key like
//! `beinsiculous.games.tong.scores` on the web (contract: `docs/WEB_SAVES.md`).
//! Wired to `GameConfig::with_score_save_path` and exposed to games as
//! `ctx.scores`.
//!
//! Persistence follows the achievements posture: write-through on
//! [`Scores::submit`], saves merge with what's already in the slot (a tab's
//! save preserves entries another tab persisted earlier; same-instant saves
//! can still race, non-atomically), and every failure is logged, never
//! panicked.
//!
//! # Example
//! ```
//! use engine_core::prelude::*;
//!
//! let mut scores = Scores::in_memory();
//! assert!(scores.submit("solo", 100));
//! assert!(scores.submit("solo", 250));
//! assert_eq!(scores.best("solo"), Some(250));
//! assert_eq!(scores.top("solo").len(), 2);
//! ```

use std::collections::HashMap;
use std::path::PathBuf;

use crate::save_store::{unix_seconds, JsonSaveSlot, MergeOnLoad, SaveError};
use serde::{Deserialize, Serialize};

/// How many entries each mode's list keeps (score-descending).
pub const MAX_SCORES_PER_MODE: usize = 10;

/// One recorded score.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScoreEntry {
    /// The score value; the game defines its meaning and scale.
    pub score: u64,
    /// Unix seconds when the score was submitted.
    pub at: u64,
}

/// Errors from score persistence.
pub type ScoresError = SaveError;

/// The on-disk / localStorage JSON shape.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct ScoresFile {
    modes: HashMap<String, Vec<ScoreEntry>>,
}

impl MergeOnLoad for ScoresFile {
    fn merge_from_disk(&mut self, disk: Self) {
        for (mode, entries) in disk.modes {
            let list = self.modes.entry(mode).or_default();
            for entry in entries {
                if !list.contains(&entry) {
                    list.push(entry);
                }
            }
            sort_and_truncate(list);
        }
    }
}

/// Top-N high-score lists per game-defined mode, with optional persistence.
pub struct Scores {
    slot: JsonSaveSlot<ScoresFile>,
}

impl Scores {
    /// Create score lists with no persistence (in-memory only).
    pub fn in_memory() -> Self {
        Self {
            slot: JsonSaveSlot::in_memory(),
        }
    }

    /// Create score lists that persist to the given slot, loading any
    /// existing entries. A missing slot is "no scores yet"; a corrupt one
    /// warns and starts fresh (it is replaced on the next qualifying submit).
    pub fn with_save_path(path: impl Into<PathBuf>) -> Self {
        Self::with_slot(JsonSaveSlot::with_path(path))
    }

    /// Create score lists that persist to `path` and also load the entries a
    /// renamed game saved at `former_path`, deduplicated, ranked and capped per
    /// mode like any merge. The former slot is never written
    /// ([`JsonSaveSlot::with_path_and_former`]).
    pub fn with_save_path_and_former(path: impl Into<PathBuf>, former_path: impl Into<PathBuf>) -> Self {
        Self::with_slot(JsonSaveSlot::with_path_and_former(path, former_path))
    }

    fn with_slot(slot: JsonSaveSlot<ScoresFile>) -> Self {
        let mut scores = Self { slot };
        for list in scores.slot.data_mut().modes.values_mut() {
            sort_and_truncate(list);
        }
        scores
    }

    /// Record `score` under `mode`. Returns true when it entered the top
    /// [`MAX_SCORES_PER_MODE`] (persisting write-through, errors logged);
    /// a non-qualifying score changes nothing and returns false. On a full
    /// list, matching the lowest entry does NOT qualify — a tie doesn't
    /// displace the score it ties with; among entries that are in, equal
    /// scores rank oldest-first.
    #[must_use]
    pub fn submit(&mut self, mode: &str, score: u64) -> bool {
        let at = unix_seconds();
        let list = self.slot.data_mut().modes.entry(mode.to_string()).or_default();
        if list.len() >= MAX_SCORES_PER_MODE
            && list.last().is_some_and(|lowest| score <= lowest.score)
        {
            return false;
        }
        // Equal scores keep the older entry first: insert after existing ties.
        let index = list.partition_point(|e| e.score >= score);
        list.insert(index, ScoreEntry { score, at });
        list.truncate(MAX_SCORES_PER_MODE);

        if let Err(e) = self.slot.save_with_merge() {
            log::warn!("Failed to save scores: {}", e);
        }
        true
    }

    /// The best score recorded for `mode`, if any.
    pub fn best(&self, mode: &str) -> Option<u64> {
        self.slot.data().modes.get(mode).and_then(|l| l.first()).map(|e| e.score)
    }

    /// The top entries for `mode`, best first (empty for an unknown mode).
    pub fn top(&self, mode: &str) -> &[ScoreEntry] {
        self.slot.data().modes.get(mode).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Persist current score state to the configured slot.
    /// Returns `Ok(false)` with no action if no save path is configured.
    pub fn save(&self) -> Result<bool, ScoresError> {
        self.slot.save_with_merge()
    }

    /// Wipe all score state (and persist the empty state if a slot is set).
    /// A renamed game's former slot is not cleared — the engine never writes
    /// one — so a reload or the next boot folds its records back in.
    pub fn reset(&mut self) {
        self.slot.data_mut().modes.clear();
        if let Err(e) = self.slot.save_without_merge() {
            log::warn!("Failed to save scores after reset: {}", e);
        }
    }
}

/// Score-descending, ties oldest-first, capped at [`MAX_SCORES_PER_MODE`].
fn sort_and_truncate(list: &mut Vec<ScoreEntry>) {
    list.sort_by(|a, b| b.score.cmp(&a.score).then(a.at.cmp(&b.at)));
    list.truncate(MAX_SCORES_PER_MODE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_full_list_rejects_non_qualifying_and_evicts_lowest() {
        let mut scores = Scores::in_memory();
        assert!(scores.submit("solo", 100));
        assert!(scores.submit("solo", 300));
        assert!(scores.submit("solo", 200));
        let top: Vec<u64> = scores.top("solo").iter().map(|e| e.score).collect();
        assert_eq!(top, [300, 200, 100], "best first");
        assert_eq!(scores.best("solo"), Some(300));
        assert_eq!(scores.best("versus"), None, "unknown mode has no best");

        // Modes are independent lists.
        assert!(scores.submit("coop", 999));
        assert_eq!(scores.best("coop"), Some(999));
        assert_eq!(scores.best("solo"), Some(300));

        let mut scores = Scores::in_memory();
        for s in 1..=MAX_SCORES_PER_MODE as u64 {
            assert!(scores.submit("solo", s * 10));
        }
        assert!(!scores.submit("solo", 5), "below the lowest of a full list");
        assert_eq!(scores.top("solo").len(), MAX_SCORES_PER_MODE);

        assert!(scores.submit("solo", 55), "mid-list score qualifies");
        assert_eq!(scores.top("solo").len(), MAX_SCORES_PER_MODE, "list stays capped");
        assert_eq!(scores.best("solo"), Some(100));
        assert!(scores.top("solo").iter().all(|e| e.score != 10), "lowest entry evicted");
    }

    #[test]
    fn test_equal_scores_rank_the_earlier_entry_first() {
        // Exercise the comparator directly with distinct timestamps —
        // submit() in a test stamps both entries in the same unix second,
        // which would make an ordering assertion pass vacuously.
        let mut list = vec![
            ScoreEntry { score: 100, at: 2000 },
            ScoreEntry { score: 200, at: 3000 },
            ScoreEntry { score: 100, at: 1000 },
        ];
        sort_and_truncate(&mut list);
        assert_eq!(
            list,
            [
                ScoreEntry { score: 200, at: 3000 },
                ScoreEntry { score: 100, at: 1000 },
                ScoreEntry { score: 100, at: 2000 },
            ],
            "score-descending, equal scores oldest-first"
        );
    }

    #[test]
    fn test_persistence_round_trip() -> Result<(), std::io::Error> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("scores.json");
        {
            let mut scores = Scores::with_save_path(&path);
            assert!(scores.submit("solo", 42));
        }
        let restored = Scores::with_save_path(&path);
        assert_eq!(restored.best("solo"), Some(42));
        Ok(())
    }

    #[test]
    fn test_corrupt_file_warns_and_starts_fresh() -> Result<(), std::io::Error> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("scores.json");
        std::fs::write(&path, "not json")?;
        let mut scores = Scores::with_save_path(&path);
        assert_eq!(scores.top("solo").len(), 0);
        assert!(scores.submit("solo", 7), "fresh state accepts scores");
        Ok(())
    }

    #[test]
    fn test_concurrent_stores_merge_instead_of_clobbering() -> Result<(), std::io::Error> {
        // Two stores on the same slot = the browser's two-tabs scenario.
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("scores.json");
        let mut tab_a = Scores::with_save_path(&path);
        let mut tab_b = Scores::with_save_path(&path);
        assert!(tab_a.submit("solo", 100));
        assert!(tab_b.submit("solo", 200)); // writes last, must merge 100 back in

        let restored = Scores::with_save_path(&path);
        let top: Vec<u64> = restored.top("solo").iter().map(|e| e.score).collect();
        assert_eq!(top, [200, 100], "tab A's score must survive tab B's save");

        // A rejected submit never touches the file ...
        let mut full = Scores::with_save_path(&path);
        for s in 1..=MAX_SCORES_PER_MODE as u64 {
            assert!(full.submit("solo", 1000 + s * 10));
        }
        let before = std::fs::read_to_string(&path)?;
        assert!(!full.submit("solo", 1));
        assert_eq!(std::fs::read_to_string(&path)?, before);

        // ... and an explicit reset still clears despite merge-on-save.
        full.reset();
        let restored = Scores::with_save_path(&path);
        assert_eq!(restored.best("solo"), None, "an explicit clear must actually clear");
        Ok(())
    }

    #[test]
    fn game_progress_fixtures_match_the_native_score_shape() {
        // Paired with insiculous_web/tests/fixtures/game-progress-v1 and its Node-driven reader tests.
        let site: ScoresFile = serde_json::from_str(include_str!("../fixtures/game-progress-v1/site-scores.json"))
            .expect("site merge output deserializes");
        assert_eq!(site.modes["__proto__"][0].score, 9_007_199_254_740_991);
        assert_eq!(site.modes["__proto__"][1].at, 0);
        assert_eq!(site.modes["constructor"][0].score, 50);
        assert!(site.modes["unicode😀"].is_empty());

        let rust_text = include_str!("../fixtures/game-progress-v1/rust-scores.json");
        let rust: ScoresFile = serde_json::from_str(rust_text).expect("Rust fixture deserializes");
        assert_eq!(rust.modes["solo"][0].score, 100);
        assert_eq!(format!("{}\n", serde_json::to_string_pretty(&rust).expect("serialize")), rust_text);

        for text in [
            include_str!("../fixtures/game-progress-v1/invalid-score-number.json"),
            include_str!("../fixtures/game-progress-v1/invalid-score-underflow.json"),
        ] {
            assert!(serde_json::from_str::<ScoresFile>(text).is_err());
        }
    }

    #[test]
    fn game_progress_fixture_digest_matches_the_web_contract() {
        // Both repositories pin this literal so changing only one fixture copy fails its own CI.
        const EXPECTED_FNV1A64: u64 = 0x27b628dc483aabf0;
        const FIXTURES: [(&str, &[u8]); 7] = [
            ("invalid-achievement-unicode.json", include_bytes!("../fixtures/game-progress-v1/invalid-achievement-unicode.json")),
            ("invalid-score-number.json", include_bytes!("../fixtures/game-progress-v1/invalid-score-number.json")),
            ("invalid-score-underflow.json", include_bytes!("../fixtures/game-progress-v1/invalid-score-underflow.json")),
            ("rust-achievements.json", include_bytes!("../fixtures/game-progress-v1/rust-achievements.json")),
            ("rust-scores.json", include_bytes!("../fixtures/game-progress-v1/rust-scores.json")),
            ("site-achievements.json", include_bytes!("../fixtures/game-progress-v1/site-achievements.json")),
            ("site-scores.json", include_bytes!("../fixtures/game-progress-v1/site-scores.json")),
        ];
        let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/game-progress-v1");
        let mut names = std::fs::read_dir(directory)
            .expect("fixture directory")
            .map(|entry| entry.expect("fixture entry").file_name().into_string().expect("UTF-8 fixture name"))
            .collect::<Vec<_>>();
        names.sort();
        assert_eq!(names, FIXTURES.map(|(name, _)| name.to_string()));

        let mut digest = 14_695_981_039_346_656_037_u64;
        for (name, contents) in FIXTURES {
            for byte in name.bytes().chain([0]).chain(contents.iter().copied()).chain([255]) {
                digest ^= u64::from(byte);
                digest = digest.wrapping_mul(1_099_511_628_211);
            }
        }
        assert_eq!(digest, EXPECTED_FNV1A64);
    }
}
