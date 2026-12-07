//! A file the page imports into the open project: a song (`.mid` or `.midi`), a sample
//! (`.wav`), a SoundFont (`.sf2`) or an Aseprite master, written where its kind lives and persisted by the vfs
//! observer like every other write.
//!
//! **Nothing is written until the file is known good.** The name is held to
//! `[A-Za-z0-9._-]+` first — no quote breaks the `song open "…"` the page sends after, and
//! no whitespace reaches a `LICENSE` field the provenance gate splits on; a sample's or a
//! SoundFont's whitespace becomes `_` as a save's does, and a song's name is held to the
//! path rule Save uses. Then the whole file is refused by its size against the loader's
//! own limit, before any decode, and then decoded by the loader that will read it.
//!
//! **A taken name is replaced only when asked.** The page asks first, naming every song
//! whose sidecar names the file. The new score is written over the song's MIDI file and its
//! sidecar is kept: a re-imported score is the score changed outside, and the song follows
//! it with its map and the track diff's lines — at its next open, or at once when it is the
//! song the Conductor panel holds, whose document the host hands the bytes, since the browser has
//! no file watcher to tell it.

use std::path::Path;

use audio::{decode_sample_pcm, SAMPLE_BYTE_LIMIT, SOUND_FONT_BYTE_LIMIT};
use common::asset_path::is_aseprite_path;
use engine_core::aseprite::{validate_aseprite_import, MAX_ENCODED_BYTES};
use music_midi::{parse_song_file, parse_sound_font, InstrumentSource, SongData, MIDI_BYTE_LIMIT};
use serde::Serialize;

use editor::external_tools::{is_midi_path, midi_sidecar_path, sidecar_midi_path};

use crate::bridge::validate_bridge_path;

/// What an imported file is, told by its extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum UploadKind {
    Song,
    Sample,
    SoundFont,
    Sprite,
}

impl UploadKind {
    fn of(name: &str) -> Option<Self> {
        if is_midi_path(Path::new(name)) {
            return Some(UploadKind::Song);
        }
        if is_aseprite_path(Path::new(name)) {
            return Some(UploadKind::Sprite);
        }
        let extension = Path::new(name).extension()?.to_string_lossy().to_ascii_lowercase();
        match extension.as_str() {
            "wav" => Some(UploadKind::Sample),
            "sf2" => Some(UploadKind::SoundFont),
            _ => None,
        }
    }

    /// The largest file the loader that reads this kind accepts, in bytes.
    fn byte_limit(self) -> usize {
        match self {
            UploadKind::Song => MIDI_BYTE_LIMIT,
            UploadKind::Sample => SAMPLE_BYTE_LIMIT,
            UploadKind::SoundFont => SOUND_FONT_BYTE_LIMIT,
            UploadKind::Sprite => MAX_ENCODED_BYTES,
        }
    }

    /// Where a file of this kind is written, relative to the project root.
    fn folder(self) -> &'static str {
        match self {
            UploadKind::Song => "assets/music",
            UploadKind::Sample => "assets/music/imports",
            UploadKind::SoundFont => "assets/soundfonts",
            UploadKind::Sprite => "assets/sprites",
        }
    }
}

/// Where an imported file goes, once its name, size and contents passed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadPlan {
    pub kind: UploadKind,
    /// Relative to the project root: `assets/music/theme.mid`.
    pub destination: String,
}

/// What an import did, as the page reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UploadOutcome {
    /// `false` when the name was taken and no replace was asked: nothing was written.
    pub written: bool,
    pub kind: UploadKind,
    pub destination: String,
    /// Every song whose sidecar names the file, by its MIDI file under the asset folder.
    pub referenced_by: Vec<String>,
    /// For a taken song name with a sidecar: the score changed, and the map is kept.
    pub sidecar_lost: bool,
    /// The import wrote the MIDI file of the song open in the Conductor panel, which follows it.
    pub open_song_replaced: bool,
}

/// Check `file_name` and `bytes` for an import, writing nothing.
pub fn plan_upload(file_name: &str, bytes: &[u8]) -> Result<UploadPlan, String> {
    let kind = UploadKind::of(file_name)
        .ok_or_else(|| format!("Cannot import {file_name}. Use .mid, .midi, .wav, .sf2, .aseprite or .ase"))?;
    let mut name = upload_name(kind, file_name)?;
    if let (UploadKind::Sprite, Some(dot)) = (kind, name.rfind('.')) {
        name[dot + 1..].make_ascii_lowercase();
    }
    let destination = format!("{}/{name}", kind.folder());
    if kind == UploadKind::Song {
        let relative = destination.trim_start_matches("assets/");
        editor::song::saveable_song_path(Path::new(relative))?;
    }
    let limit = kind.byte_limit();
    if bytes.len() > limit {
        return Err(format!(
            "{name} is {} bytes, over the {} KiB this kind of file may hold",
            bytes.len(),
            limit / 1024
        ));
    }
    let refusal = |reason: String| format!("{name} cannot be imported: {reason}");
    match kind {
        UploadKind::Song => SongData::from_smf(bytes).map(drop).map_err(|error| refusal(error.to_string()))?,
        UploadKind::Sample => decode_sample_pcm(bytes.to_vec()).map(drop).map_err(|error| refusal(error.to_string()))?,
        UploadKind::SoundFont => parse_sound_font(&name, bytes).map(drop).map_err(|error| refusal(error.to_string()))?,
        UploadKind::Sprite => validate_aseprite_import(&name, bytes).map_err(|error| refusal(error.to_string()))?,
    }
    Ok(UploadPlan { kind, destination })
}

/// The filename after replacing whitespace in non-song names and validating
/// the characters allowed in asset paths.
fn upload_name(kind: UploadKind, file_name: &str) -> Result<String, String> {
    let name: String = match kind {
        UploadKind::Song => file_name.to_string(),
        UploadKind::Sample | UploadKind::SoundFont | UploadKind::Sprite => file_name
            .chars()
            .map(|character| if character.is_whitespace() { '_' } else { character })
            .collect(),
    };
    let allowed = |character: char| character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-');
    if name.chars().all(allowed) {
        return Ok(name);
    }
    Err(format!(
        "{file_name} cannot be imported under its name: use letters, digits, '.', '_' and '-' only"
    ))
}

/// Every song under the two song folders whose sidecar names the file at `destination`
/// (relative to the project root), by its MIDI file under the asset folder.
pub fn songs_referencing(project_root: &Path, destination: &str) -> Vec<String> {
    let asset_path = destination.trim_start_matches("assets/");
    let mut songs = Vec::new();
    for home in editor::song::HOME_DIRECTORIES {
        let folder = project_root.join("assets").join(home);
        for sidecar in common::vfs::list_files(&folder).unwrap_or_default() {
            let Some(midi) = sidecar_midi_path(&sidecar) else {
                continue;
            };
            let sidecar_name = sidecar.to_string_lossy();
            let Ok(text) = common::vfs::read_to_string(&sidecar) else {
                continue;
            };
            let Ok(file) = parse_song_file(&sidecar_name, &text) else {
                continue;
            };
            let named = file.soundfont == asset_path
                || file.instruments.iter().any(|instrument| match &instrument.source {
                    InstrumentSource::SoundFont { path, .. } | InstrumentSource::Sample { path, .. } => path == asset_path,
                });
            if let (true, Ok(relative)) = (named, midi.strip_prefix(project_root.join("assets"))) {
                songs.push(relative.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    songs.sort();
    songs.dedup();
    songs
}

/// Import `file_name` into the project at `project_root`: checked whole first, then
/// written — unless its name is taken and `replace` was not asked. A song's sidecar and any
/// journal it left are kept: the song follows the new score with them, and the outcome says
/// when it is `open_song`, the song the Conductor panel holds.
pub fn import_file(
    project_root: &Path,
    file_name: &str,
    bytes: &[u8],
    open_song: Option<&Path>,
    replace: bool,
) -> Result<UploadOutcome, String> {
    let mut plan = plan_upload(file_name, bytes)?;
    if plan.kind == UploadKind::Sprite {
        // An archive may already contain a mixed-case path used by scenes.
        let original_name = upload_name(plan.kind, file_name)?;
        let original_destination = format!("{}/{original_name}", plan.kind.folder());
        if original_destination != plan.destination
            && common::vfs::file_size(&validate_bridge_path(project_root, &original_destination)?).is_ok()
        {
            plan.destination = original_destination;
        }
    }
    let target = validate_bridge_path(project_root, &plan.destination)?;
    let taken = common::vfs::file_size(&target).is_ok();
    let sidecar = midi_sidecar_path(&target);
    let outcome = UploadOutcome {
        written: false,
        kind: plan.kind,
        destination: plan.destination.clone(),
        referenced_by: songs_referencing(project_root, &plan.destination),
        sidecar_lost: plan.kind == UploadKind::Song && common::vfs::file_size(&sidecar).is_ok(),
        open_song_replaced: false,
    };
    if taken && !replace {
        return Ok(outcome);
    }
    common::vfs::write(&target, bytes).map_err(|error| format!("writing {} failed: {error}", plan.destination))?;
    let open_song_replaced =
        plan.kind == UploadKind::Song && open_song.is_some_and(|open| open.components().eq(target.components()));
    Ok(UploadOutcome { written: true, open_song_replaced, ..outcome })
}

#[cfg(test)]
mod tests;
