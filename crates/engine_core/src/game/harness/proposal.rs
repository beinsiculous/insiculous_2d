//! Mirrored in the engine and MIDI Evil. Only the local selection supplies a destination.
use super::{bridge::Attachment, markdown::Reference, source::Original};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::{io::Write, ops::RangeInclusive, path::PathBuf, sync::Arc};

const INVALID: &str = "Expected one complete replacement block. Nothing changed.";
const STALE: &str = "File changed or unavailable. Reopen it.";
const FAILED: &str = "Could not save replacement.";
const PAGE: usize = 6;

#[derive(Clone)]
pub(super) struct Excerpt {
    original: Arc<Original>,
    target: Reference,
    root: PathBuf,
    range: RangeInclusive<usize>,
    pub propose: bool,
}

impl Excerpt {
    pub fn stage(
        original: Arc<Original>,
        target: Reference,
        range: RangeInclusive<usize>,
        propose: bool,
    ) -> Result<Attachment, &'static str> {
        let root = original
            .path
            .ancestors()
            .nth(std::path::Path::new(&target.path).components().count())
            .ok_or(STALE)?
            .to_owned();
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
        if propose
            && (original.identity.is_none()
                || original.metadata.permissions().readonly()
                || original.text.replace("\r\n", "").contains('\r')
                || (original.text.contains("\r\n")
                    && original.text.replace("\r\n", "").contains('\n')))
        {
            return Err("Needs writable, single-link text with consistent endings.");
        }
        let excerpt = Self {
            original,
            target,
            root,
            range,
            propose,
        };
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
        let original = &self.original;
        let ending = if original.text.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let mut lines = original.text.split_inclusive('\n');
        let start: usize = lines.by_ref().take(*self.range.start()).map(str::len).sum();
        let end = start
            + lines
                .take(self.range.clone().count())
                .map(str::len)
                .sum::<usize>();
        // A byte-order mark belongs to the file, even when the first line is deleted.
        let (start, replacement) = if start == 0 && original.text.starts_with('\u{feff}') {
            (
                '\u{feff}'.len_utf8(),
                replacement.strip_prefix('\u{feff}').unwrap_or(replacement),
            )
        } else {
            (start, replacement)
        };
        let old = &original.text[start..end];
        let mut new = replacement.replace('\n', ending);
        if !deletion && old.ends_with('\n') {
            new.push_str(ending);
        }
        if old == new {
            return Err("No changes proposed.");
        }
        let mut output = original.text.clone();
        output.replace_range(start..end, &new);
        if output.len() > 512 * 1024 {
            return Err("Result exceeds preview limit.");
        }
        let rows = diff_rows(old, &new);
        Ok(Review::new(
            self,
            output,
            rows,
            Some((start, end, new.len())),
        ))
    }

    fn current(&self) -> Result<(), &'static str> {
        let latest = super::source::load(&self.root, &self.target).map_err(|_| STALE)?;
        if latest.path != self.original.path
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
    fn write(&self, output: &str) -> Result<Option<Arc<Original>>, &'static str> {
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

fn diff_rows(old: &str, new: &str) -> Vec<String> {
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
    excerpt: Excerpt,
    before: Arc<Original>,
    start: usize,
    end: usize,
    inserted: usize,
}

impl Undo {
    pub fn review(&self) -> Review {
        let removed = &self.excerpt.original.text[self.start..self.start + self.inserted];
        let restored = &self.before.text[self.start..self.end];
        let mut review = Review::new(
            self.excerpt.clone(),
            self.before.text.clone(),
            diff_rows(removed, restored),
            None,
        );
        review.verify();
        review
    }
}

type Completion = Result<Option<Arc<Original>>, &'static str>;
pub(super) struct Review {
    // Only forward changes can create undo records.
    change: Option<(usize, usize, usize)>,
    excerpt: Excerpt,
    output: String,
    checking: bool,
    rows: Vec<String>,
    page: usize,
    worker: Option<Receiver<Completion>>,
    result: Option<&'static str>,
}

impl Review {
    fn new(
        excerpt: Excerpt,
        output: String,
        rows: Vec<String>,
        change: Option<(usize, usize, usize)>,
    ) -> Self {
        Self {
            excerpt,
            output,
            rows,
            change,
            page: 0,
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
    pub fn controls(&self) -> &'static [&'static str] {
        if self.busy() || (self.result.is_some() && self.result != Some(FAILED)) {
            &[]
        } else if !self.confirming_write() {
            &["F3 Next    Esc discard"]
        } else {
            &["F6 Apply    Esc discard"]
        }
    }
    pub fn instructions(&self) -> String {
        let location = if self.change.is_none() {
            format!("Undo edit at {}", self.excerpt.location())
        } else {
            self.excerpt.location()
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
        let output = write.then(|| self.output.clone());
        let (sender, receiver) = mpsc::channel();
        self.result = None;
        if std::thread::Builder::new()
            .spawn(move || {
                let result = match output {
                    Some(text) => excerpt.write(&text),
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
                *undo = None;
                if let Some((start, end, inserted)) = self.change {
                    if let Some(original) = saved {
                        let mut excerpt = self.excerpt.clone();
                        let before = std::mem::replace(&mut excerpt.original, original);
                        excerpt.target.line = 1;
                        *undo = Some(Box::new(Undo {
                            excerpt,
                            before,
                            start,
                            end,
                            inserted,
                        }));
                        Some(if cfg!(target_os = "macos") {
                            "Replacement saved. Esc, then Command+U to undo."
                        } else {
                            "Replacement saved. Esc, then Ctrl+U to undo."
                        })
                    } else {
                        Some("Saved. File could not be verified for undo.")
                    }
                } else {
                    Some("Original restored. Esc returns to chat.")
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
mod tests {
    use super::*;
    use std::fs;
    fn selection(text: &str) -> (tempfile::TempDir, Excerpt) {
        let directory = tempfile::tempdir().unwrap();
        let target = Reference {
            path: "sample.rs".into(),
            line: 2,
        };
        fs::write(directory.path().join("sample.rs"), text).unwrap();
        let original = super::super::source::load(directory.path(), &target).unwrap();
        let attachment = Excerpt::stage(original, target, 1..=2, true).unwrap();
        assert_eq!(attachment.summary, "sample.rs:2-3\nold\ncode");
        let Some(super::super::bridge::Selection::Source(source)) = attachment.selection else {
            panic!()
        };
        (directory, source)
    }
    #[test]
    fn editing_the_first_line_preserves_one_byte_order_mark() {
        let (_directory, mut excerpt) = selection("\u{feff}first\r\nold\r\ncode");
        excerpt.range = 0..=0;
        for replacement in ["new", "\u{feff}new"] {
            let reply = format!("\x60\x60\x60\n{replacement}\n\x60\x60\x60");
            assert_eq!(
                excerpt.clone().review(&reply).unwrap().output,
                "\u{feff}new\r\nold\r\ncode"
            );
        }
    }
    const ANSWER: &str = "```\n  new\n\tline\n```";
    #[test]
    fn only_a_separate_confirmation_after_review_can_save() {
        for ending in ["", "\r\n"] {
            let before = format!("private\r\nold\r\ncode{ending}");
            let (_directory, excerpt) = selection(&before);
            let path = excerpt.original.path.clone();
            let mut review = excerpt.review(ANSWER).unwrap();
            review.action(6);
            assert!(review.instructions().contains(r#"- "old\r\n""#));
            assert!(!review.busy());
            review.action(3);
            assert_eq!(fs::read_to_string(&path).unwrap(), before);
            assert!(review.instructions().contains("Replace selected"));
            review.action(6);
            for _ in 0..200 {
                if review.poll(&mut None) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert!(review.instructions().contains("saved"));
            assert_eq!(
                fs::read_to_string(path).unwrap(),
                format!("private\r\n  new\r\n\tline{ending}")
            );
        }
    }
    #[test]
    fn deletion_and_a_new_final_newline_have_distinct_reviews() {
        let (_directory, excerpt) = selection("private\nold\ncode");
        let deletion = excerpt.clone().review("```\n```").unwrap();
        assert_eq!(deletion.output, "private\n");
        assert!(deletion.instructions().contains("delete selected lines"));
        let newline = excerpt.review("```\nold\ncode\n\n```").unwrap();
        assert!(newline.instructions().contains(r#"- "code""#));
        assert!(newline.instructions().contains(r#"+ "code\n""#));
    }
    #[test]
    fn reject_malformed_replies_and_outside_edits() {
        let (directory, excerpt) = selection("private\nold\ncode\ntail");
        for answer in [
            "```\nx",
            "```\nx\n```\ntext",
            "```\nx\n```\n```\ny\n```",
            "```\nold\ncode\n```",
        ] {
            assert!(excerpt.clone().review(answer).is_err());
        }
        let review = excerpt.review(ANSWER).unwrap();
        let path = directory.path().join("sample.rs");
        assert_eq!(review.output, "private\n  new\n\tline\ntail");
        fs::write(&path, "changed\nold\ncode\ntail").unwrap();
        assert_eq!(review.excerpt.write(&review.output).unwrap_err(), STALE);
        assert!(fs::read_to_string(&path).unwrap().starts_with("changed"));
    }
    fn wait(review: &mut Review, undo: &mut Option<Box<Undo>>) {
        for _ in 0..200 {
            if review.poll(undo) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("Review did not finish")
    }

    #[test]
    fn undo_checks_the_saved_file_and_requires_a_new_confirmation() {
        for answer in [ANSWER, "```\n```"] {
            let before = "private\r\nold\r\ncode";
            let (directory, excerpt) = selection(before);
            let path = directory.path().join("sample.rs");
            let mut change = excerpt.review(answer).unwrap();
            let mut undo = None;
            change.action(3);
            change.action(6);
            wait(&mut change, &mut undo);
            let mut reverse = undo.as_ref().unwrap().review();
            wait(&mut reverse, &mut undo);
            assert!(reverse.instructions().contains("Undo edit"));
            reverse.action(6);
            assert_ne!(fs::read_to_string(&path).unwrap(), before);
            reverse.action(3);
            reverse.action(6);
            wait(&mut reverse, &mut undo);
            assert_eq!(fs::read_to_string(path).unwrap(), before);
            assert!(undo.is_none());
        }
    }

    #[test]
    fn undo_does_not_overwrite_an_intervening_edit() {
        let (directory, excerpt) = selection("private\nold\ncode");
        let path = directory.path().join("sample.rs");
        let mut change = excerpt.review(ANSWER).unwrap();
        let mut undo = None;
        change.action(3);
        change.action(6);
        wait(&mut change, &mut undo);
        let mut reverse = undo.as_ref().unwrap().review();
        wait(&mut reverse, &mut undo);
        fs::write(&path, "outside").unwrap();
        reverse.action(3);
        reverse.action(6);
        wait(&mut reverse, &mut undo);
        assert_eq!(reverse.result, Some(STALE));
        assert_eq!(fs::read_to_string(path).unwrap(), "outside");
    }

    #[test]
    fn replaced_and_linked_files_cannot_be_overwritten() {
        let (directory, excerpt) = selection("private\nold\ncode");
        let path = directory.path().join("sample.rs");
        fs::hard_link(&path, directory.path().join("alias.rs")).unwrap();
        assert_eq!(excerpt.current(), Err(STALE));
        fs::remove_file(&path).unwrap();
        fs::write(&path, &excerpt.original.text).unwrap();
        assert_eq!(excerpt.current(), Err(STALE));
    }
}
