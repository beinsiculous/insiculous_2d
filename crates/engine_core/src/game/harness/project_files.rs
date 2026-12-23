//! Local project enumeration for both native harnesses. Never send a query to Git.
use super::{checked_file, markdown, retained::directory_identity, source};
use std::{
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, &'static str>;
const UNAVAILABLE: &str = "Project unavailable or changed. Reopen project files.";
const LIMIT: &str = "Listing too large. Open a smaller source project.";
const GIT_ERROR: &str = "Cannot list files. Check Git and the trusted worktree.";
const MAX_PATH_BYTES: usize = 2 * 1024 * 1024;
const MAX_ENTRIES: usize = 20_000;
const MAX_DEPTH: usize = 32;
const MAX_HITS: usize = 200;
const MAX_SEARCH_BYTES: u64 = 64 * 1024 * 1024;
const GIT_ARGUMENTS: &[&str] = &[
    "--no-optional-locks",
    "-c",
    "core.fsmonitor=false",
    "ls-files",
    "-z",
    "--cached",
    "--others",
    "--exclude-standard",
    "--",
    ".",
];

pub(super) struct Budget {
    pub cancel: Arc<AtomicBool>,
    deadline: Instant,
}

impl Budget {
    pub fn new() -> Self {
        Self {
            cancel: Arc::default(),
            deadline: Instant::now() + Duration::from_secs(15),
        }
    }

    pub fn check(&self) -> Result<()> {
        if self.cancel.load(Ordering::Relaxed) {
            Err("Cancelled.")
        } else if Instant::now() >= self.deadline {
            Err("Timed out. Try a smaller source project.")
        } else {
            Ok(())
        }
    }
}

#[derive(Clone, PartialEq)]
pub(super) struct Project {
    requested: PathBuf,
    pub root: PathBuf,
    identity: (u64, u64),
    pub git: bool,
}

fn exists(path: &Path) -> Result<bool> {
    match path.symlink_metadata() {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err(UNAVAILABLE),
    }
}

impl Project {
    pub fn inspect(requested: PathBuf) -> Result<Self> {
        let root = requested.canonicalize().map_err(|_| UNAVAILABLE)?;
        if root
            .to_str()
            .ok_or(UNAVAILABLE)?
            .chars()
            .any(char::is_control)
        {
            return Err(UNAVAILABLE);
        }
        let identity = directory_identity(&root).ok_or(UNAVAILABLE)?;
        let git = Self::uses_git(root.ancestors())?;
        Ok(Self {
            requested,
            root,
            identity,
            git,
        })
    }

    fn uses_git<'a>(ancestors: impl Iterator<Item = &'a Path>) -> Result<bool> {
        let mut git = false;
        let mut ignores = false;
        for ancestor in ancestors {
            if exists(&ancestor.join(".git"))? {
                git = true;
                break;
            }
            ignores |= exists(&ancestor.join(".gitignore"))?;
        }
        if !git && ignores {
            return Err("Cannot verify ignore rules outside a Git worktree.");
        }
        Ok(git)
    }

    pub fn verify(&self) -> Result<()> {
        if Self::inspect(self.requested.clone())? == *self {
            Ok(())
        } else {
            Err(UNAVAILABLE)
        }
    }

    pub fn operation(&self) -> String {
        if self.git {
            format!("git {}", GIT_ARGUMENTS.join(" "))
        } else {
            "List local source files without Git. Skip hidden and ignored trees.".into()
        }
    }
}

fn permitted(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    !name.starts_with('.')
        && !matches!(
            lower.as_str(),
            "target"
                | "dist"
                | "build"
                | "node_modules"
                | "vendor"
                | "review"
                | "out"
                | "coverage"
                | "__pycache__"
                | "config"
                | "compat"
                | "oracle"
                | "debug"
        )
        && ![
            "password",
            "private",
            "api_key",
            "apikey",
            "api-key",
            "id_rsa",
            "keyfile",
            "sensitive",
            "credential",
        ]
        .iter()
        .any(|part| lower.contains(part))
        && !lower.split(['.', '-', '_', ' ']).any(|part| {
            part.ends_with("token")
                || part.ends_with("tokens")
                || part.ends_with("secret")
                || part.ends_with("secrets")
                || part.starts_with("token") && !part.starts_with("tokeniz")
                || part.starts_with("secret") && !part.starts_with("secretar")
        })
        && (lower.ends_with(".rs")
            || !lower
                .split(['.', '-', '_', ' '])
                .any(|part| matches!(part, "key" | "keys" | "auth" | "config")))
}

pub(super) fn eligible(path: &str) -> bool {
    markdown::project_reference(path, 1).is_some() && path.split('/').all(permitted)
}

fn git_names(project: &Project, budget: &Budget, omitted: &mut usize) -> Result<Vec<String>> {
    let mut command = Command::new("git");
    command
        .current_dir(&project.root)
        .args(GIT_ARGUMENTS)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .env_clear();
    for name in [
        "PATH",
        "HOME",
        "XDG_CONFIG_HOME",
        "USERPROFILE",
        "SystemRoot",
        "SystemDrive",
        "PATHEXT",
    ] {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    command
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_NO_LAZY_FETCH", "1");
    budget.check()?;
    let mut child = command.spawn().map_err(|_| GIT_ERROR)?;
    let result = (|| {
        let stdout = child.stdout.take().ok_or(GIT_ERROR)?;
        let reader = std::thread::Builder::new()
            .name("project-names".into())
            .spawn(move || {
                let mut bytes = Vec::new();
                stdout
                    .take(MAX_PATH_BYTES as u64 + 1)
                    .read_to_end(&mut bytes)
                    .map_err(|_| GIT_ERROR)?;
                Ok::<_, &'static str>(bytes)
            })
            .map_err(|_| GIT_ERROR)?;
        let status = loop {
            budget.check()?;
            if let Some(status) = child.try_wait().map_err(|_| GIT_ERROR)? {
                break status;
            }
            std::thread::park_timeout(Duration::from_millis(20));
        };
        while !reader.is_finished() {
            budget.check()?;
            std::thread::park_timeout(Duration::from_millis(10));
        }
        let bytes = reader.join().map_err(|_| GIT_ERROR)??;
        if bytes.len() > MAX_PATH_BYTES {
            return Err(LIMIT);
        }
        if !status.success() || (!bytes.is_empty() && bytes.last() != Some(&0)) {
            return Err(GIT_ERROR);
        }
        let mut paths = Vec::new();
        for (index, raw) in bytes
            .split(|byte| *byte == 0)
            .filter(|raw| !raw.is_empty())
            .enumerate()
        {
            if index >= MAX_ENTRIES {
                return Err(LIMIT);
            }
            match std::str::from_utf8(raw) {
                Ok(name) if eligible(name) => paths.push(name.to_owned()),
                _ => *omitted += 1,
            }
        }
        Ok(paths)
    })();
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    result
}

#[cfg(windows)]
fn linked(metadata: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    metadata.file_attributes() & 0x400 != 0
}

#[cfg(not(windows))]
fn linked(metadata: &std::fs::Metadata) -> bool {
    metadata.is_symlink()
}

fn safe_directory(project: &Project, path: &Path) -> Result<bool> {
    Ok(
        directory_identity(path).ok_or(UNAVAILABLE)?.0 == project.identity.0
            && !exists(&path.join(".git"))?
            && (project.git || !exists(&path.join(".gitignore"))?),
    )
}

fn plain_names(project: &Project, budget: &Budget, omitted: &mut usize) -> Result<Vec<String>> {
    let mut pending = vec![(project.root.clone(), String::new(), 0)];
    let mut paths = Vec::new();
    let mut count = 0;
    let mut bytes = 0;
    while let Some((directory, prefix, depth)) = pending.pop() {
        budget.check()?;
        if depth > MAX_DEPTH {
            return Err(LIMIT);
        }
        if depth > 0
            && (directory
                .symlink_metadata()
                .map_or(true, |metadata| linked(&metadata))
                || !safe_directory(project, &directory).unwrap_or(false))
        {
            *omitted += 1;
            continue;
        }
        let entries = match std::fs::read_dir(directory) {
            Ok(entries) => entries,
            Err(_) if depth == 0 => return Err(UNAVAILABLE),
            Err(_) => {
                *omitted += 1;
                continue;
            }
        };
        for entry in entries {
            budget.check()?;
            count += 1;
            if count > MAX_ENTRIES {
                return Err(LIMIT);
            }
            let Ok(entry) = entry else {
                *omitted += 1;
                continue;
            };
            let name = entry.file_name();
            bytes += prefix.len() + name.len() + 1;
            if bytes > MAX_PATH_BYTES {
                return Err(LIMIT);
            }
            let Some(name) = name.to_str().filter(|name| permitted(name)) else {
                *omitted += 1;
                continue;
            };
            let path = entry.path();
            let Ok(metadata) = path.symlink_metadata() else {
                *omitted += 1;
                continue;
            };
            if linked(&metadata) {
                *omitted += 1;
                continue;
            }
            let relative = format!("{prefix}{name}");
            if metadata.is_dir() {
                pending.push((path, format!("{relative}/"), depth + 1));
            } else if metadata.is_file() && eligible(&relative) {
                paths.push(relative);
            } else {
                *omitted += 1;
            }
        }
    }
    Ok(paths)
}

pub(super) struct Listing {
    pub paths: Arc<[String]>,
    pub omitted: usize,
}

pub(super) fn list(project: &Project, budget: &Budget) -> Result<Listing> {
    project.verify()?;
    let mut omitted = 0;
    let mut paths = if project.git {
        git_names(project, budget, &mut omitted)?
    } else {
        plain_names(project, budget, &mut omitted)?
    };
    let mut accepted = Vec::new();
    paths.sort_unstable();
    paths.dedup();
    for name in paths {
        budget.check()?;
        if inspect_file(project, &name).is_ok() {
            accepted.push(name);
        } else {
            omitted += 1;
        }
    }
    project.verify()?;
    Ok(Listing {
        paths: accepted.into(),
        omitted,
    })
}

const FILTERED: &str = "File not found, unavailable or excluded. Check the relative path.";

fn inspect_file(project: &Project, name: &str) -> Result<u64> {
    if !eligible(name) {
        return Err(FILTERED);
    }
    let mut path = project.root.clone();
    let mut parts = name.split('/').peekable();
    while let Some(part) = parts.next() {
        path.push(part);
        let metadata = path.symlink_metadata().map_err(|_| FILTERED)?;
        if linked(&metadata) {
            return Err(FILTERED);
        }
        if parts.peek().is_some() {
            if !metadata.is_dir() || !safe_directory(project, &path)? {
                return Err(FILTERED);
            }
        } else if metadata.len() > source::LIMIT {
            return Err("File exceeds the 512 KiB preview limit.");
        } else if !metadata.is_file() {
            return Err(FILTERED);
        }
    }
    let file = checked_file::open(&path).ok_or(FILTERED)?;
    let identity = checked_file::identity(&file).ok_or(FILTERED)?;
    if identity.0 != project.identity.0 {
        return Err(FILTERED);
    }
    Ok(file.metadata().map_err(|_| FILTERED)?.len())
}

#[derive(Clone)]
pub(super) struct Hit {
    pub target: markdown::Reference,
    pub clipped: bool,
    identity: (u64, u64, i64, i64),
}

pub(super) struct Matches {
    pub hits: Vec<Hit>,
    pub notice: String,
}

pub(super) fn search(
    project: &Project,
    paths: &[String],
    filter: &str,
    query: &str,
    budget: &Budget,
) -> Result<Matches> {
    if query.trim().is_empty() {
        return Err("Enter a search query.");
    }
    project.verify()?;
    let mut remaining = MAX_SEARCH_BYTES;
    let mut hits = Vec::new();
    let mut skipped = 0;
    let mut notice = "Search complete";
    'files: for name in paths.iter().filter(|name| name.contains(filter)) {
        budget.check()?;
        let Ok(length) = inspect_file(project, name) else {
            skipped += 1;
            continue;
        };
        if length > remaining {
            notice = "64 MiB limit · narrow the path filter";
            break;
        }
        remaining -= length;
        let Ok(original) = source::read_text(&project.root, name, Some(project.identity.0)) else {
            skipped += 1;
            continue;
        };
        let Some(identity) = original.identity else {
            skipped += 1;
            continue;
        };
        for (index, line) in original.text.lines().enumerate() {
            if index % 512 == 0 {
                budget.check()?;
            }
            if line.contains(query) {
                hits.push(Hit {
                    target: markdown::Reference {
                        path: name.clone(),
                        line: index + 1,
                    },
                    clipped: line.chars().nth(512).is_some(),
                    identity,
                });
                if hits.len() == MAX_HITS {
                    notice = "200 hit limit · narrow the path filter";
                    break 'files;
                }
            }
        }
    }
    project.verify()?;
    Ok(Matches {
        hits,
        notice: format!("{notice} · {skipped} files skipped"),
    })
}

pub(super) fn open(
    project: &Project,
    target: &markdown::Reference,
    hit: Option<&Hit>,
    query: &str,
) -> Result<Arc<source::Original>> {
    project.verify()?;
    inspect_file(project, &target.path)?;
    let original = source::read_text(&project.root, &target.path, Some(project.identity.0))?;
    project.verify()?;
    if hit.is_some_and(|hit| {
        original.identity != Some(hit.identity)
            || !original
                .text
                .lines()
                .nth(target.line - 1)
                .is_some_and(|line| line.contains(query))
    }) {
        return Err("Search result changed. Search again.");
    }
    source::preview(original, target.line)
}

#[cfg(test)]
#[path = "project_tests.rs"]
mod tests;
