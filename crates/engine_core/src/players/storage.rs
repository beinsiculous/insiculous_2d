//! A stale roster must never resurrect a deleted player or displace a peer edit.

use super::{model::Document, SaveStatus};
use crate::save_store;
use std::{
    cell::Cell,
    path::{Path, PathBuf},
    rc::Rc,
};

const MAX_BYTES: usize = 32 * 1024;

pub(super) fn slot(slug: &str) -> Option<PathBuf> {
    if slug.is_empty()
        || slug.len() > 64
        || !slug
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    {
        return None;
    }
    #[cfg(target_arch = "wasm32")]
    return Some(format!("beinsiculous.games.{slug}.players").into());
    #[cfg(not(target_arch = "wasm32"))]
    Some(
        PathBuf::from(crate::user_settings::io::default_game_settings_path(slug))
            .with_file_name(format!("{slug}.players.json")),
    )
}

fn read(path: &Path) -> std::io::Result<Option<String>> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::io::{ErrorKind, Read};
        let file = match std::fs::File::open(path) {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let mut text = String::new();
        file.take(MAX_BYTES as u64 + 1).read_to_string(&mut text)?;
        Ok(Some(text))
    }
    #[cfg(target_arch = "wasm32")]
    {
        // A browser string with an unpaired surrogate decodes lossily. Refuse
        // recovery rather than backing up altered text over the only original.
        let text = save_store::read(path)?;
        if text
            .as_deref()
            .is_some_and(|value| value.contains('\u{fffd}'))
        {
            return Err(std::io::Error::other("Roster may contain invalid Unicode"));
        }
        Ok(text)
    }
}

pub(super) fn load(path: &Path) -> (Document, Option<String>, SaveStatus) {
    let empty = Document::default();
    if !save_store::is_durable() {
        return (empty, None, SaveStatus::Unavailable);
    }
    let text = match read(path) {
        Ok(Some(text)) if text.len() <= MAX_BYTES => text,
        Ok(None) => return (empty, None, SaveStatus::Ready),
        _ => return (empty, None, SaveStatus::Unavailable),
    };
    // Unknown schemas may represent valid data. Never offer to reset them.
    let version = serde_json::from_str::<serde_json::Value>(&text)
        .ok()
        .and_then(|value| value.get("version").cloned());
    if version.is_some_and(|number| number != 1) {
        return (empty, None, SaveStatus::Unsupported);
    }
    match serde_json::from_str::<Document>(&text) {
        Ok(document) if document.valid() => (document, Some(text), SaveStatus::Ready),
        _ => (empty, Some(text), SaveStatus::Damaged),
    }
}

pub(super) fn encode(document: &Document) -> Option<String> {
    if !document.valid() {
        return None;
    }
    serde_json::to_string_pretty(document)
        .ok()
        .filter(|text| text.len() <= MAX_BYTES)
}

fn checked_write(path: &Path, text: &str) -> std::io::Result<()> {
    save_store::write(path, text)?;
    if read(path)?.as_deref() != Some(text) {
        return Err(std::io::Error::other("Roster write did not reach storage"));
    }
    Ok(())
}

const BACKUP_LIMIT: usize = 8;

fn preserve_original(path: &Path, original: &str) -> std::io::Result<bool> {
    let mut free = None;
    for generation in 1..=BACKUP_LIMIT {
        let mut name = path.as_os_str().to_os_string();
        name.push(".damaged");
        if generation > 1 {
            name.push(format!(".{generation}"));
        }
        let backup = PathBuf::from(name);
        match read(&backup)? {
            Some(saved) if saved == original => return Ok(true),
            None if free.is_none() => free = Some(backup),
            _ => {}
        }
    }
    let Some(backup) = free else { return Ok(false) };
    checked_write(&backup, original)?;
    Ok(true)
}

fn transaction(
    path: &Path,
    baseline: Option<&str>,
    text: &str,
    recover: bool,
) -> std::io::Result<SaveStatus> {
    if !save_store::is_durable() {
        return Ok(SaveStatus::Unavailable);
    }
    if read(path)?.as_deref() != baseline {
        return Ok(SaveStatus::Conflict);
    }
    if recover {
        let Some(original) = baseline else {
            return Ok(SaveStatus::Unavailable);
        };
        if !preserve_original(path, original)? {
            return Ok(SaveStatus::BackupsFull);
        }
    }
    checked_write(path, text)?;
    Ok(SaveStatus::Saved)
}

pub(super) type Completion = Rc<Cell<Option<SaveStatus>>>;

pub(super) fn save(
    path: PathBuf,
    baseline: Option<String>,
    text: String,
    recover: bool,
) -> Completion {
    let done = Completion::default();
    let on_failure = if recover {
        SaveStatus::Damaged
    } else {
        SaveStatus::Retry
    };
    #[cfg(not(target_arch = "wasm32"))]
    done.set(Some(
        save_store::with_slot_lock(&path, || {
            transaction(&path, baseline.as_deref(), &text, recover)
        })
        .unwrap_or(on_failure),
    ));
    #[cfg(target_arch = "wasm32")]
    {
        let result = done.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let status =
                super::web::locked(path.to_string_lossy().into_owned(), on_failure, move || {
                    transaction(&path, baseline.as_deref(), &text, recover).unwrap_or(on_failure)
                })
                .await
                .unwrap_or(SaveStatus::Unavailable);
            result.set(Some(status));
        });
    }
    done
}
