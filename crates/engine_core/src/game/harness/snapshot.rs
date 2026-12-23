//! Mirrored in the engine and MIDI Evil. Only explicit actions touch local history.
use serde_json::{Value, json};
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Action {
    Save,
    Restore,
    Delete,
}

#[derive(Clone)]
pub(super) struct Scope {
    pub app: &'static str,
    pub project: Option<PathBuf>,
}

type Turns = Vec<(String, String)>;
pub(super) type Outcome = Result<Turns, &'static str>;
const FAILED: &str = "Snapshot unavailable. Check local storage and permissions.";
const INVALID: &str = "Invalid snapshot or wrong project.";
const MAX_BYTES: u64 = 1_000_000;

// Reserve before spawning. Dismissing a panel must never let a later delete
// finish before a previously confirmed save, even across a project reset.
static BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub(super) struct Permit(());
impl Permit {
    pub fn acquire() -> Option<Self> {
        if BUSY.swap(true, std::sync::atomic::Ordering::Acquire) {
            None
        } else {
            Some(Self(()))
        }
    }
}
impl Drop for Permit {
    fn drop(&mut self) {
        BUSY.store(false, std::sync::atomic::Ordering::Release)
    }
}

fn directory() -> Option<PathBuf> {
    let absolute = |name| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    let base = if cfg!(windows) {
        absolute("LOCALAPPDATA")
    } else {
        absolute("XDG_STATE_HOME")
            .or_else(|| absolute("HOME").map(|home| home.join(".local/state")))
    };
    base.map(|path| path.join("insiculous-f8"))
}

pub(super) fn run(scope: Scope, claude: bool, action: Action, history: Vec<Value>) -> Outcome {
    let directory = directory().ok_or(FAILED)?;
    let project = scope.project.as_deref().map(project_key).transpose()?;
    let identity = json!([scope.app, project, claude]);
    access(&directory, &identity, action, history)
}

// An open song can be moved before its snapshot is deleted. Preserve the
// path the app opened, including distinct names that display identically.
fn project_key(path: &Path) -> Result<Value, &'static str> {
    let absolute = std::path::absolute(path).map_err(|_| "Project path unavailable.")?;
    if let Some(name) = absolute.to_str() {
        return Ok(json!(name));
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        Ok(json!({"unix":absolute.as_os_str().as_bytes()}))
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        Ok(json!({"windows":absolute.as_os_str().encode_wide().collect::<Vec<_>>()}))
    }
    #[cfg(not(any(unix, windows)))]
    Err("Unsupported project path.")
}

fn access(directory: &Path, identity: &Value, action: Action, history: Vec<Value>) -> Outcome {
    if action == Action::Save {
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder
            .recursive(true)
            .create(directory)
            .map_err(|_| FAILED)?;
    }
    let missing = |error: std::io::Error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            "No saved snapshot."
        } else {
            FAILED
        }
    };
    let metadata = directory.symlink_metadata().map_err(missing)?;
    if !metadata.is_dir() {
        return Err(FAILED);
    }
    #[cfg(unix)]
    if std::os::unix::fs::MetadataExt::mode(&metadata) & 0o077 != 0 {
        return Err(FAILED);
    }
    // The stored scope guards against filename collisions when a file is readable.
    let key = identity
        .to_string()
        .bytes()
        .fold(0xcbf29ce484222325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
        });
    let path = directory.join(format!("{key:016x}.json"));
    match path.symlink_metadata() {
        Ok(metadata) => {
            if !metadata.is_file() {
                return Err(INVALID);
            }
            let mut bytes = Vec::new();
            fs::File::open(&path)
                .map_err(missing)?
                .take(MAX_BYTES + 1)
                .read_to_end(&mut bytes)
                .map_err(|_| FAILED)?;
            let data = if bytes.len() as u64 > MAX_BYTES {
                None
            } else {
                serde_json::from_slice::<Value>(&bytes).ok()
            };
            let scope = data.as_ref().and_then(|data| data.get("scope"));
            if scope.is_some_and(|stored| stored != identity)
                || (action == Action::Restore && scope.is_none())
            {
                return Err(INVALID);
            }
            // Confirmed save and delete may reclaim a corrupt regular file.
            if action == Action::Delete {
                fs::remove_file(path).map_err(|_| FAILED)?;
                return Ok(Vec::new());
            }
            if action == Action::Restore {
                return decode(&data.ok_or(INVALID)?["turns"]);
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound && action == Action::Save => {}
        Err(error) => return Err(missing(error)),
    }
    let data = json!({"scope":identity,"turns":history});
    decode(&data["turns"])?;
    let bytes = data.to_string();
    if bytes.len() as u64 > MAX_BYTES {
        return Err(INVALID);
    }
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| FAILED)?
        .as_nanos();
    let temporary = path.with_extension(format!("{}.{timestamp}.tmp", std::process::id()));
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options
        .create_new(true)
        .write(true)
        .open(&temporary)
        .map_err(|_| FAILED)?;
    let result = file
        .write_all(bytes.as_bytes())
        .and_then(|_| file.sync_all());
    drop(file);
    if result.and_then(|_| fs::rename(&temporary, path)).is_err() {
        let _ = fs::remove_file(temporary);
        return Err(FAILED);
    }
    Ok(Vec::new())
}

fn decode(value: &Value) -> Outcome {
    let turns = value
        .as_array()
        .filter(|turns| (1..=4).contains(&turns.len()))
        .ok_or(INVALID)?;
    turns
        .iter()
        .map(|turn| {
            let field = |name: &str, limit| {
                turn[name]
                    .as_str()
                    .filter(|text| !text.trim().is_empty() && text.len() <= limit)
                    .map(String::from)
                    .ok_or(INVALID)
            };
            Ok((
                field("question", super::bridge::MAX_MESSAGE_BYTES)?,
                field("answer", super::bridge::MAX_REPLY_BYTES)?,
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    #[test]
    fn distinct_native_song_names_survive_removal() {
        use std::os::unix::ffi::OsStrExt;
        let root = tempfile::tempdir().unwrap();
        let first = root
            .path()
            .join(std::ffi::OsStr::from_bytes(b"song\xff.evil"));
        let other = root
            .path()
            .join(std::ffi::OsStr::from_bytes(b"song\xfe.evil"));
        fs::write(&first, "").unwrap();
        let identity = project_key(&first).unwrap();
        assert_ne!(identity, project_key(&other).unwrap());
        let folder = root.path().join("state");
        access(
            &folder,
            &identity,
            Action::Save,
            vec![json!({"question":"q","answer":"a"})],
        )
        .unwrap();
        fs::remove_file(&first).unwrap();
        access(
            &folder,
            &project_key(&first).unwrap(),
            Action::Delete,
            vec![],
        )
        .unwrap();
        assert_eq!(folder.read_dir().unwrap().count(), 0);
    }

    #[test]
    fn a_detached_worker_keeps_its_reservation() {
        let permit = Permit::acquire().unwrap();
        assert!(Permit::acquire().is_none());
        drop(permit);
        assert!(Permit::acquire().is_some());
    }

    #[test]
    fn explicit_storage_is_private_bounded_and_scoped() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("state");
        let scope = json!(["engine", "one", false]);
        let save = |text| {
            access(
                &folder,
                &scope,
                Action::Save,
                vec![json!({"question":"q","answer":text})],
            )
        };
        save("first").unwrap();
        save("last").unwrap();
        for other in [
            json!(["engine", "two", false]),
            json!(["engine", "one", true]),
            json!(["midi", "one", false]),
        ] {
            assert!(access(&folder, &other, Action::Restore, vec![]).is_err());
        }
        assert_eq!(
            access(&folder, &scope, Action::Restore, vec![]).unwrap(),
            [("q".into(), "last".into())]
        );
        assert!(decode(&json!([{"question":"q","answer":"x".repeat(32769)}])).is_err());
        assert!(decode(&json!(vec![json!({"question":"q","answer":"a"}); 5])).is_err());
        let file = folder.read_dir().unwrap().next().unwrap().unwrap().path();
        fs::write(&file, r#"{"scope":"another"}"#).unwrap();
        assert!(save("blocked").is_err());
        assert!(access(&folder, &scope, Action::Delete, vec![]).is_err());
        for damaged in [b"{".to_vec(), vec![0; MAX_BYTES as usize + 1]] {
            fs::write(&file, &damaged).unwrap();
            assert!(access(&folder, &scope, Action::Restore, vec![]).is_err());
            save("recovered").unwrap();
            fs::write(&file, &damaged).unwrap();
            access(&folder, &scope, Action::Delete, vec![]).unwrap();
            assert!(!file.exists());
        }
        assert!(access(&folder, &scope, Action::Restore, vec![]).is_err());
    }
}
