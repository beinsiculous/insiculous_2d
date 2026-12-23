//! Mirrored in MIDI Evil and the engine. Keep local output separate from staged text.
use super::{
    bridge::{Attachment, Selection},
    markdown::{self, Reference},
};
use std::fmt::Write;
use std::path::Path;

pub(super) struct Output {
    pub text: String,
    /// Byte offset of the row to reveal after a navigation action.
    pub focus: usize,
}

#[derive(Clone, Copy, PartialEq)]
enum Outcome {
    Passed,
    Failed,
    Unverified,
    Incomplete,
}

#[derive(Clone)]
pub(super) struct Diagnostics {
    outcome: Outcome,
    pub identity: std::sync::Arc<()>,
    pub previous: bool,
    pub operation: String,
    status: String,
    lines: std::sync::Arc<[String]>,
    cursor: usize,
    anchor: usize,
    notice: Option<&'static str>,
}

impl Diagnostics {
    pub fn new(output: String) -> Self {
        let mut lines = output.lines();
        // Only the launcher writes the first line. Cargo output starts on line two.
        let status = lines.next().unwrap_or_default();
        let header = status.strip_suffix(" · partial output").unwrap_or(status);
        let outcome = if header == "Passed" {
            Outcome::Passed
        } else if header == "No matching test verified" {
            Outcome::Unverified
        } else if header
            .strip_prefix("Failed (exit ")
            .and_then(|code| code.strip_suffix(')'))
            .and_then(|code| code.parse::<u32>().ok())
            .is_some_and(|code| code != 0)
        {
            Outcome::Failed
        } else {
            Outcome::Incomplete
        };
        Self {
            previous: false,
            operation: "Workspace tests".into(),
            outcome,
            identity: std::sync::Arc::new(()),
            status: status.into(),
            lines: lines.map(str::to_owned).collect(),
            cursor: 0,
            anchor: 0,
            notice: None,
        }
    }

    pub fn completed(&self) -> bool {
        self.outcome != Outcome::Incomplete
    }

    pub fn summary(&self, interrupted: bool) -> String {
        let notice = if interrupted {
            "Latest attempt incomplete. "
        } else {
            ""
        };
        format!(
            "{notice}Previous {} · {}\nF3 Reopen    F4 Clear    Local to this chat",
            self.operation, self.status
        )
    }

    pub fn reopen(&self) -> Self {
        let mut copy = self.clone();
        copy.previous = true;
        copy.notice = None;
        copy
    }

    pub fn available(&self) -> bool {
        !self.lines.is_empty()
    }

    pub fn step(&mut self, down: bool, extend: bool) {
        self.cursor = self
            .cursor
            .saturating_add_signed(if down { 1 } else { -1 })
            .min(self.lines.len().saturating_sub(1));
        if !extend {
            self.anchor = self.cursor;
        }
        self.notice = None;
    }

    pub fn next_location(&mut self) {
        let count = self.lines.len();
        for offset in 1..=count {
            let index = (self.cursor + offset) % count;
            if location(&self.lines[index]).is_some()
                || format_location(&self.lines[index]).is_some()
            {
                self.cursor = index;
                self.anchor = index;
                self.notice = None;
                return;
            }
        }
        self.notice = Some("No relative compiler locations found.");
    }

    pub fn target(&mut self, workspace: &Path, project: &Path) -> Option<Reference> {
        self.notice = Some("Select a compiler location with F4.");
        let line = self.lines.get(self.cursor)?;
        if let Some((absolute, number)) = format_location(line) {
            self.notice = Some("Formatting location outside the source project.");
            let root = super::test_runner::launcher_path(project.to_owned());
            let absolute = super::test_runner::launcher_path(absolute.to_owned());
            let relative = absolute.strip_prefix(&root).ok()?.to_str()?;
            #[cfg(windows)]
            let normalized = relative.replace('\\', "/");
            #[cfg(windows)]
            let relative = normalized.as_str();
            if !super::project_files::eligible(relative) {
                return None;
            }
            let target = markdown::project_reference(relative, number)?;
            self.notice = None;
            return Some(target);
        }
        let mut target = location(line)?;
        // Cargo can run one directory above the viewer. Never widen edit access.
        self.notice = Some("Location outside the source project.");
        let path = workspace.join(&target.path);
        let relative = path.strip_prefix(project).ok()?;
        if relative.as_os_str().is_empty() {
            self.notice = Some("Location names the project directory.");
            return None;
        }
        target.path = relative.to_str()?.to_owned();
        self.notice = None;
        Some(target)
    }

    fn range(&self) -> (usize, usize) {
        (self.anchor.min(self.cursor), self.anchor.max(self.cursor))
    }

    pub fn attachment(&mut self) -> Option<Attachment> {
        let (first, last) = self.range();
        let summary = self.lines.get(first..=last)?.join("\n");
        if summary.trim().is_empty() || summary.len() > 4096 {
            self.notice = Some("Select nonblank output up to 4096 bytes.");
            return None;
        }
        Some(Attachment {
            selection: Some(Selection::Diagnostics(self.identity.clone())),
            summary,
            png_hex: None,
        })
    }

    pub fn output(&self) -> Output {
        let mut focus = 0;
        let title = if self.previous {
            format!("Previous {} · may be stale", self.operation)
        } else {
            self.operation.clone()
        };
        let mut text = format!("{title} · {}", self.status);
        if self.available() {
            let (first, last) = self.range();
            let _ = write!(
                text,
                "\nSelected {}–{} of {}   /   line {}\n{}",
                first + 1,
                last + 1,
                self.lines.len(),
                self.cursor + 1,
                self.notice
                    .unwrap_or("Up/Down move   Shift extends   F2 attach")
            );
            for (index, line) in self.lines.iter().enumerate() {
                let marker = if index == self.cursor {
                    if self.notice.is_none() {
                        focus = text.len() + 1;
                    }
                    ">"
                } else if (first..=last).contains(&index) {
                    "+"
                } else {
                    " "
                };
                let _ = write!(text, "\n{marker} {}  {line}", index + 1);
            }
        }
        Output { text, focus }
    }
}

fn format_location(line: &str) -> Option<(&Path, usize)> {
    let (path, line) = line
        .strip_prefix("Diff in ")?
        .strip_suffix(':')?
        .rsplit_once(':')?;
    let path = Path::new(path);
    let number = line.parse().ok()?;
    (path.is_absolute() && number > 0 && path.extension()?.to_str()? == "rs")
        .then_some((path, number))
}

fn location(line: &str) -> Option<Reference> {
    let line = line.trim();
    let token = line
        .strip_prefix("--> ")
        .or_else(|| line.strip_prefix("::: "))
        .or_else(|| line.split_once(" panicked at ").map(|(_, suffix)| suffix))?;
    let (location, column) = token.strip_suffix(':').unwrap_or(token).rsplit_once(':')?;
    if column.parse::<usize>().ok()? == 0 {
        return None;
    }
    let (path, number) = location.rsplit_once(':')?;
    // A backslash is a literal filename character on Unix. Never redirect it to a subdirectory.
    #[cfg(windows)]
    let normalized = path.replace('\\', "/");
    #[cfg(windows)]
    let path = normalized.as_str();
    markdown::project_reference(
        path.strip_prefix("./").unwrap_or(path),
        number.parse().ok()?,
    )
}

#[cfg(test)]
mod tests {
    use super::super::{bridge::Chat, library::Library, test_runner::Tests};
    use super::*;

    #[test]
    fn format_navigation_stays_inside_the_source_project() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("source");
        let mut result = Diagnostics::new(format!(
            "Failed (exit 1)\nheader\nDiff in {}/src/lib.rs:4:",
            source.display()
        ));
        result.next_location();
        let target = result.target(root.path(), &source).unwrap();
        assert_eq!(target.path, "src/lib.rs");
        assert_eq!(target.line, 4);
        for path in [
            "other.rs",
            "source/../other.rs",
            "source/credentials.rs",
            "source/target/lib.rs",
        ] {
            let mut result = Diagnostics::new(format!(
                "Failed (exit 1)\nDiff in {}/{path}:4:",
                root.path().display()
            ));
            assert!(result.target(root.path(), &source).is_none());
        }
    }

    #[test]
    fn moving_forward_preserves_context_and_marks_the_whole_range() {
        let mut result =
            Diagnostics::new("Failed\nearlier π\nerror\n --> src/my file.rs:2:1\ntail".into());
        result.next_location();
        let output = result.output();
        assert!(output.text.contains("  1  earlier π\n  2  error\n> 3"));
        assert!(output.text[output.focus..].starts_with("> 3"));
        result.step(true, true);
        let output = result.output();
        let marked = "  2  error\n+ 3   --> src/my file.rs:2:1\n> 4  tail";
        assert!(output.text.contains(marked));
        assert_eq!(&output.text[output.focus..], "> 4  tail");
        assert_eq!(
            result.attachment().unwrap().summary,
            " --> src/my file.rs:2:1\ntail"
        );
    }

    #[test]
    fn diagnostic_paths_preserve_spaces_and_respect_native_separators() {
        let reference = location("--> src/my file.rs:12:4").unwrap();
        assert_eq!(reference.path, "src/my file.rs");
        assert_eq!(reference.line, 12);
        assert!(location("--> src/../my file.rs:12:4").is_none());
        let native = location(r"--> src\my file.rs:12:4");
        #[cfg(windows)]
        assert_eq!(native, Some(reference));
        #[cfg(not(windows))]
        assert!(native.is_none());
    }

    #[test]
    fn reverse_selection_stages_only_the_range_and_cannot_propose_an_edit() {
        let mut result = Diagnostics::new("Failed\nsecret\nπ\n\terror\nprivate".into());
        result.step(true, false);
        result.step(true, false);
        result.step(false, true);
        let mut tests = Tests::preview(None);
        tests.result = Some(result);
        let mut chat = Chat::default();
        chat.draft = "keep".into();
        chat.library = Some(Library::Tests(tests));
        chat.library_action(2);
        assert_eq!(chat.draft, "keep");
        assert!(chat.library.is_none() && !chat.pending && chat.excerpt().is_none());
        assert_eq!(chat.attachment.as_ref().unwrap().summary, "π\n\terror");
        chat.hide_attachment();
        assert!(chat.attachment.is_none());
    }

    #[test]
    fn refuse_empty_or_oversized_selections_without_truncation() {
        for output in [
            "Cancelled".into(),
            "Failed\n \n".into(),
            format!("Failed\n{}", "π".repeat(2049)),
        ] {
            assert!(Diagnostics::new(output).attachment().is_none());
        }
        let mut result = Diagnostics::new(format!("Failed\n{}", "π".repeat(2048)));
        assert_eq!(result.attachment().unwrap().summary.len(), 4096);
    }

    #[test]
    fn a_project_directory_with_a_source_extension_is_not_a_file_target() {
        let workspace = Path::new("workspace");
        let project = workspace.join("examples.rs");
        let mut result = Diagnostics::new("Failed\n --> examples.rs:1:1".into());
        assert!(result.target(workspace, &project).is_none());
        let output = result.output();
        assert!(output.text.contains("project directory"));
        assert_eq!(output.focus, 0);
    }

    #[test]
    fn only_project_locations_open_and_escape_restores_the_cursor() {
        for line in [
            "--> ../a.rs:1:2",
            "--> /a.rs:1:2",
            "--> .hidden/a.rs:1:2",
            "--> a.rs:0:1",
            "--> a.rs:2:0",
        ] {
            assert!(location(line).is_none());
        }
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path();
        let project = root.join("examples");
        std::fs::create_dir(&project).unwrap();
        std::fs::write(root.join("Cargo.toml"), "[workspace]").unwrap();
        std::fs::write(project.join("a.rs"), "first\nsecond").unwrap();
        let mut tests = Tests::preview(Some(project));
        tests.result = Some(Diagnostics::new(
            "Failed\nerror\n --> sibling/a.rs:1:2\nthread 'one' panicked at examples/a.rs:2:1:"
                .into(),
        ));
        let mut chat = Chat::default();
        chat.library = Some(Library::Tests(tests));
        chat.library_action(4);
        chat.open_diagnostic();
        let instructions = chat.library.as_ref().unwrap().instructions();
        assert!(instructions.contains("outside"));
        chat.library_action(4);
        let before = chat.library.as_ref().unwrap().instructions();
        chat.open_diagnostic();
        let instructions = chat.library.as_ref().unwrap().instructions();
        assert!(instructions.contains("a.rs:2"));
        chat.close_source();
        assert_eq!(chat.library.as_ref().unwrap().instructions(), before);
        assert!(!chat.pending && chat.attachment.is_none());
    }
}
