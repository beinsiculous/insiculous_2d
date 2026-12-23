//! Mirrored in the engine and MIDI Evil. Only the local selection supplies a destination.
mod replacements;
mod workflow;
use super::{bridge::Attachment, markdown::Reference, source::Original};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::{io::Write, ops::RangeInclusive, path::PathBuf, sync::Arc};
pub(super) use workflow::Workflow;

const INVALID: &str = "Expected one complete replacement block. Nothing changed.";
const STALE: &str = "File changed or unavailable. Reopen it.";
const FAILED: &str = "Could not save replacement.";
const PAGE: usize = 6;

#[derive(Clone)]
pub(super) struct Excerpt {
    original: Arc<Original>,
    target: Reference,
    root: PathBuf,
    pub(super) range: RangeInclusive<usize>,
    pub propose: bool,
    pub slot: u8,
}

impl Excerpt {
    pub(super) fn from_source(
        original: Arc<Original>,
        target: Reference,
        range: RangeInclusive<usize>,
        propose: bool,
    ) -> Result<Self, &'static str> {
        let root = original
            .path
            .ancestors()
            .nth(std::path::Path::new(&target.path).components().count())
            .ok_or(STALE)?
            .to_owned();
        if propose
            && (original.identity.is_none()
                || original.metadata.permissions().readonly()
                || original.text.replace("\r\n", "").contains('\r')
                || (original.text.contains("\r\n")
                    && original.text.replace("\r\n", "").contains('\n')))
        {
            return Err("Needs writable, single-link text with consistent endings.");
        }
        Ok(Self {
            original,
            target,
            root,
            range,
            propose,
            slot: 0,
        })
    }

    pub fn stage(
        original: Arc<Original>,
        target: Reference,
        range: RangeInclusive<usize>,
        propose: bool,
    ) -> Result<Attachment, &'static str> {
        let selected = original
            .text
            .lines()
            .skip(*range.start())
            .take(range.clone().count())
            .collect::<Vec<_>>()
            .join("\n");
        if selected.lines().any(|line| line.chars().count() > 512) {
            return Err("Select lines of at most 512 characters each.");
        }
        if selected
            .chars()
            .any(|letter| letter.is_control() && !matches!(letter, '\t' | '\n'))
        {
            return Err("Selection contains unsupported control characters.");
        }
        let excerpt = Self::from_source(original, target, range, propose)?;
        let summary = format!("{}\n{selected}", excerpt.location());
        if summary.len() > 4096 {
            return Err("Reduce selection to 4096 bytes including the path.");
        }
        Ok(Attachment {
            summary,
            png_hex: None,
            selection: Some(super::bridge::Selection::Source(excerpt)),
        })
    }

    fn location(&self) -> String {
        format!(
            "{}:{}-{}",
            self.target.path,
            self.range.start() + 1,
            self.range.end() + 1
        )
    }

    pub fn review(self, answer: &str) -> Result<Review, &'static str> {
        let normalized = answer.replace("\r\n", "\n");
        let deletion = normalized.trim() == "```\n```";
        let replacement = if deletion {
            ""
        } else {
            normalized
                .trim()
                .strip_prefix("```\n")
                .and_then(|body| body.strip_suffix("\n```"))
                .ok_or(INVALID)?
        };
        if !self.propose
            || replacement.len() > 4096
            || replacement.contains("```")
            || replacement
                .chars()
                .any(|letter| letter.is_control() && !matches!(letter, '\n' | '\t'))
        {
            return Err(INVALID);
        }
        let change = replacements::Change::bind(self, 1, replacement, deletion)?;
        let file = replacements::compose(vec![&change])?;
        Ok(Review::new(
            change.target,
            file.output,
            file.forward,
            Some(file.reverse),
        ))
    }

    pub fn current(&self) -> Result<(), &'static str> {
        let latest = super::source::load(&self.root, &self.target).map_err(|_| STALE)?;
        if latest.root_identity.is_none()
            || latest.root_identity != self.original.root_identity
            || latest.path != self.original.path
            || latest.identity.is_none()
            || latest.identity != self.original.identity
            || latest.text != self.original.text
            || latest.metadata.permissions().readonly()
        {
            return Err(STALE);
        }
        Ok(())
    }

    // Trusted single-writer project. Atomic rename prevents partial files, but another
    // writer must not race the final comparison and rename.
    fn write(&self, output: &str, restoring: bool) -> Result<Option<Arc<Original>>, &'static str> {
        if !self.propose
            || output.len() as u64 > super::source::LIMIT
            || !restoring
                && output
                    .chars()
                    .any(|letter| letter.is_control() && !matches!(letter, '\t' | '\n' | '\r'))
            || output.replace("\r\n", "").contains('\r')
        {
            return Err(INVALID);
        }
        self.current()?;
        let path = &self.original.path;
        let mut temporary =
            tempfile::NamedTempFile::new_in(path.parent().ok_or(STALE)?).map_err(|_| FAILED)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let created = temporary.as_file().metadata().map_err(|_| FAILED)?;
            let original = &self.original.metadata;
            if created.uid() != original.uid() || created.gid() != original.gid() {
                return Err("Owner or group would change. Save refused.");
            }
        }
        temporary.write_all(output.as_bytes()).map_err(|_| FAILED)?;
        temporary
            .as_file()
            .set_permissions(self.original.metadata.permissions())
            .map_err(|_| FAILED)?;
        temporary.as_file().sync_all().map_err(|_| FAILED)?;
        self.current()?;
        let saved = temporary.persist(path).map_err(|_| FAILED)?;
        let identity = super::checked_file::identity(&saved);
        drop(saved);
        // A deletion can remove the entire file body, including the referenced line.
        let mut target = self.target.clone();
        target.line = 1;
        Ok(super::source::load(&self.root, &target)
            .ok()
            .filter(|latest| {
                identity.is_some()
                    && latest.identity == identity
                    && latest.text == output
                    && latest.path == *path
            }))
    }
}

pub(super) fn diff_rows(old: &str, new: &str) -> Vec<String> {
    let mut rows = Vec::new();
    for (sign, body) in [('-', old), ('+', new)] {
        if body.is_empty() {
            rows.push(
                if sign == '+' {
                    "+ [delete selected lines]"
                } else {
                    "- [no lines]"
                }
                .to_owned(),
            );
        }
        for line in body.split_inclusive('\n') {
            let quoted = format!("{} \"{}\"", sign, line.escape_default());
            for chunk in quoted.as_bytes().chunks(40) {
                rows.push(String::from_utf8_lossy(chunk).into_owned());
            }
        }
    }

    rows
}

pub(super) struct Undo {
    count: usize,
    reverse: Vec<String>,
    excerpt: Excerpt,
    before: Arc<Original>,
}

impl Undo {
    pub fn review(&self) -> Review {
        let mut review = Review::new(
            self.excerpt.clone(),
            self.before.text.clone(),
            self.reverse.clone(),
            None,
        );
        review.count = self.count;
        review.verify();
        review
    }
}

type Completion = Result<Option<Arc<Original>>, &'static str>;
pub(super) struct Review {
    count: usize,
    // Only forward changes can create undo records.
    change: Option<Vec<String>>,
    excerpt: Excerpt,
    output: String,
    saved: bool,
    checking: bool,
    rows: Vec<String>,
    page: usize,
    worker: Option<Receiver<Completion>>,
    result: Option<&'static str>,
}

impl Review {
    pub(super) fn new(
        excerpt: Excerpt,
        output: String,
        rows: Vec<String>,
        change: Option<Vec<String>>,
    ) -> Self {
        Self {
            excerpt,
            output,
            rows,
            change,
            page: 0,
            count: 1,
            saved: false,
            checking: false,
            worker: None,
            result: None,
        }
    }
    pub fn busy(&self) -> bool {
        self.worker.is_some()
    }
    pub fn saving(&self) -> bool {
        self.busy() && !self.checking
    }
    pub fn confirming_write(&self) -> bool {
        self.page * PAGE >= self.rows.len()
    }
    pub fn instructions(&self) -> String {
        let target = if self.count > 1 {
            format!("{} changes in {}", self.count, self.excerpt.target.path)
        } else {
            self.excerpt.location()
        };
        let location = if !self.saved && self.change.is_none() {
            format!("Undo edit at {target}")
        } else {
            target
        };
        let pages = self.rows.len().div_ceil(PAGE);
        let start = self.page * PAGE;
        let detail = if let Some(result) = self.result {
            if result == FAILED {
                format!(
                    "{result} F6 retries the same replacement.\n{}",
                    self.excerpt.original.path.display()
                )
            } else {
                result.into()
            }
        } else if self.checking {
            "Checking the file…".into()
        } else if self.busy() {
            "Saving…".into()
        } else if self.page == pages {
            format!(
                "{}\n{}",
                if self.change.is_some() {
                    "Replace selected lines on disk?"
                } else {
                    "Restore file before this edit?"
                },
                self.excerpt
                    .original
                    .path
                    .to_string_lossy()
                    .escape_default()
            )
        } else {
            format!(
                "Review {} of {pages}   - old   + new   (escaped)\n{}",
                self.page + 1,
                self.rows[start..(start + PAGE).min(self.rows.len())].join("\n")
            )
        };
        format!("{location}\n{detail}")
    }
    pub fn action(&mut self, number: usize) {
        if self.busy() || (self.result.is_some() && self.result != Some(FAILED)) {
            return;
        }
        if !self.confirming_write() {
            if number == 3 {
                self.page += 1
            }
        } else if number == 6 {
            self.start(true);
        }
    }
    pub fn verify(&mut self) {
        self.start(false)
    }
    fn start(&mut self, write: bool) {
        let excerpt = self.excerpt.clone();
        let restoring = self.change.is_none();
        let output = write.then(|| self.output.clone());
        let (sender, receiver) = mpsc::channel();
        self.result = None;
        if std::thread::Builder::new()
            .spawn(move || {
                let result = match output {
                    Some(text) => excerpt.write(&text, restoring),
                    None => excerpt.current().map(|()| None),
                };
                let _ = sender.send(result);
            })
            .is_ok()
        {
            self.worker = Some(receiver);
            self.checking = !write;
        } else {
            self.result = Some(if write { FAILED } else { STALE });
        }
    }
    pub fn poll(&mut self, undo: &mut Option<Box<Undo>>) -> bool {
        let Some(receiver) = &self.worker else {
            return false;
        };
        self.result = match receiver.try_recv() {
            Ok(Ok(_)) if self.checking => None,
            Ok(Ok(saved)) => {
                self.saved = true;
                *undo = None;
                if let Some(reverse) = self.change.take() {
                    if let Some(original) = saved {
                        let mut excerpt = self.excerpt.clone();
                        let before = std::mem::replace(&mut excerpt.original, original);
                        excerpt.target.line = 1;
                        *undo = Some(Box::new(Undo {
                            count: self.count,
                            reverse,
                            excerpt,
                            before,
                        }));
                        Some(if cfg!(target_os = "macos") {
                            "Replacement saved. Esc, then Command+U to undo."
                        } else {
                            "Replacement saved. Esc, then Ctrl+U to undo."
                        })
                    } else {
                        Some(
                            "Write completed. Verify the file before continuing. Undo unavailable.",
                        )
                    }
                } else {
                    Some(if saved.is_some() {
                        "Original restored. Esc returns to chat."
                    } else {
                        "Restore completed. Verify the file before continuing."
                    })
                }
            }
            Ok(Err(error)) => Some(error),
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => Some("Worker stopped. Verify file before retrying."),
        };
        self.checking = false;
        self.worker = None;
        true
    }
}

#[cfg(test)]
mod tests;
