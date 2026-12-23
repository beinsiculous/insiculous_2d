//! Mirrored in both native chats. Results live only in their owning chat.
use super::{
    bridge::{Chat, Selection},
    diagnostics::Diagnostics,
    library::Library,
    test_runner::Tests,
};
use std::path::{Path, PathBuf};

#[derive(PartialEq, Clone)]
pub(super) struct Roots {
    pub project: PathBuf,
    pub workspace: PathBuf,
    requested: PathBuf,
    project_identity: (u64, u64),
    workspace_identity: (u64, u64),
}

// A directory can be renamed and replaced while the approval prompt is visible.
#[cfg(unix)]
pub(super) fn directory_identity(path: &Path) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let metadata = path.symlink_metadata().ok()?;
    metadata.is_dir().then(|| (metadata.dev(), metadata.ino()))
}

#[cfg(windows)]
pub(super) fn directory_identity(path: &Path) -> Option<(u64, u64)> {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x02000000;
    let file = std::fs::File::options()
        .read(true)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)
        .ok()?;
    let (volume, index, _, _) = super::checked_file::identity(&file)?;
    Some((volume, index))
}

#[cfg(not(any(unix, windows)))]
pub(super) fn directory_identity(_: &Path) -> Option<(u64, u64)> {
    None
}

impl Roots {
    pub fn resolve(requested: PathBuf) -> Option<Self> {
        let project = requested.canonicalize().ok()?;
        let workspace = super::test_runner::directory(&project)?;
        Some(Self {
            project_identity: directory_identity(&project)?,
            workspace_identity: directory_identity(&workspace)?,
            project,
            workspace,
            requested,
        })
    }

    pub fn current(&self) -> bool {
        Self::resolve(self.requested.clone()).as_ref() == Some(self)
    }
}

pub(super) struct Retained {
    roots: Roots,
    output: Diagnostics,
    interrupted: bool,
}

impl Chat {
    pub fn preview_tests(&mut self, other: &mut Chat, project: Option<PathBuf>) {
        let mut tests = Tests::preview(project);
        self.discard_mismatched(other, tests.roots.as_deref());
        if let Some(saved) = &self.retained {
            tests.summary = Some(saved.output.summary(saved.interrupted));
        }
        if self.attachment.is_some() {
            if self.retained.is_none() {
                self.error = Some("No previous results. Remove attachments before running tests.");
                return;
            }
            tests.preview_action(3, &mut self.retained);
        }
        self.library = Some(Library::Tests(tests));
    }

    fn discard_mismatched(&mut self, other: &mut Chat, roots: Option<&Roots>) {
        for chat in [self, other] {
            if chat
                .retained
                .as_ref()
                .is_some_and(|saved| Some(&saved.roots) != roots)
            {
                chat.retained = None;
            }
        }
    }

    /// Check at transitions, never on repaint. A changed root requires fresh approval.
    pub fn validate_tests(&mut self, other: &mut Chat) -> bool {
        let Some(Library::Tests(tests)) = &self.library else {
            return true;
        };
        if tests.roots.is_none() || tests.current() {
            return true;
        }
        self.discard_mismatched(other, None);
        self.library = None;
        self.error = Some("Project changed. Reopen tests.");
        false
    }

    pub fn can_clear_staged(&self) -> bool {
        self.retained.is_some()
            && !self.pending
            && self
                .items()
                .any(|item| matches!(item.selection, Some(Selection::Diagnostics)))
    }

    pub fn clear_staged_results(&mut self) {
        if self.can_clear_staged() {
            self.retained = None;
        }
    }
}

impl Tests {
    pub fn save_completion(&self, saved: &mut Option<Box<Retained>>) {
        let (Some(output), Some(roots)) = (&self.result, &self.roots) else {
            return;
        };
        if output.completed() && self.current() {
            *saved = Some(Box::new(Retained {
                roots: (**roots).clone(),
                output: output.clone(),
                interrupted: false,
            }));
        }
    }

    pub fn remember_selection(&self, saved: &mut Option<Box<Retained>>) {
        let (Some(output), Some(saved)) = (&self.result, saved) else {
            return;
        };
        if output.completed() && self.roots.as_deref() == Some(&saved.roots) {
            saved.output = output.clone();
        }
    }

    pub fn preview_action(&mut self, number: usize, saved: &mut Option<Box<Retained>>) {
        if let (true, Some(previous)) = (self.confirming(), saved.as_mut()) {
            match number {
                3 if self.current() && self.roots.as_deref() == Some(&previous.roots) => {
                    self.result = Some(previous.output.reopen());
                    return;
                }
                4 => {
                    *saved = None;
                    self.summary = Some("Previous results cleared.".into());
                    return;
                }
                // Dropping the receiver on close also cancels an attempt.
                6 => previous.interrupted = true,
                _ => {}
            }
        }
        self.action(number);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("Cargo.toml"), "[workspace]").unwrap();
        root
    }

    fn finish(chat: &mut Chat, root: &std::path::Path, message: &str) {
        let mut tests = Tests::preview(Some(root.into()));
        tests.result = Some(Diagnostics::new(message.into()));
        tests.save_completion(&mut chat.retained);
        chat.library = Some(Library::Tests(tests));
    }

    #[test]
    fn only_completed_exits_replace_the_previous_output() {
        let root = workspace();
        let mut chat = Chat::default();
        finish(&mut chat, root.path(), "Passed · partial output\nkept");
        for attempt in [
            "Cancelled",
            "Timed out\nPassed",
            "Failed (exit -9)\ninterrupted",
            "Tests blocked. Open the Cargo workspace root and try again.",
            "Could not verify the Cargo workspace. No tests started.",
            "Could not run tests. Check Cargo and Python on PATH.",
            "",
        ] {
            finish(&mut chat, root.path(), attempt);
            let retained = chat.retained.as_ref().unwrap();
            assert!(retained
                .output
                .output()
                .text
                .contains("Passed · partial output"));
        }
        finish(&mut chat, root.path(), "Failed (exit 101)\nfailure");
        chat.preview_tests(&mut Chat::default(), Some(root.path().into()));
        chat.library_action(3);
        chat.library_action(6);
        let view = chat.library.as_ref().unwrap();
        assert!(!view.busy() && !view.confirming());
        assert!(view.instructions().contains("may be stale"));
        assert!(view.instructions().contains("failure"));
        assert!(!view.instructions().contains("kept"));
    }

    #[test]
    fn reopen_preserves_reverse_selection_and_clear_keeps_the_staged_bytes() {
        let root = workspace();
        let mut chat = Chat::default();
        let mut other = Chat::default();
        finish(
            &mut chat,
            root.path(),
            "Failed (exit 1)\nprivate\nπ\n --> a.rs:1:2",
        );
        chat.library_action(4);
        let Some(Library::Tests(tests)) = &mut chat.library else {
            panic!()
        };
        tests.result.as_mut().unwrap().step(false, true);
        tests.remember_selection(&mut chat.retained);
        chat.library_action(2);
        chat.attachment = None;
        chat.preview_tests(&mut other, Some(root.path().into()));
        assert!(chat.attachment.is_none() && chat.history().is_empty());
        chat.library_action(3);
        assert!(chat.attachment.is_none());
        chat.draft = "explain".into();
        chat.library_action(2);
        chat.clear_staged_results();
        assert!(chat.retained.is_none() && !chat.pending);
        assert_eq!(chat.draft, "explain");
        assert_eq!(chat.attachment.unwrap().summary, "π\n --> a.rs:1:2");
    }

    #[test]
    fn reset_and_preview_clear_affect_only_the_owning_chat() {
        let root = workspace();
        let mut chat = Chat::default();
        let mut other = Chat::default();
        finish(&mut chat, root.path(), "Passed\nfirst");
        finish(&mut other, root.path(), "Passed\nsecond");
        chat.preview_tests(&mut other, Some(root.path().into()));
        chat.library_action(4);
        chat.library_action(3);
        assert!(chat.retained.is_none());
        assert!(chat.library.unwrap().instructions().contains("cleared"));
        assert!(other
            .retained
            .as_ref()
            .unwrap()
            .output
            .output()
            .text
            .contains("second"));
        other.send(true);
        assert!(other.retained.is_none());
    }

    #[test]
    fn changing_only_the_manifest_root_invalidates_both_assistants() {
        let root = workspace();
        let child = root.path().join("examples");
        std::fs::create_dir(&child).unwrap();
        let mut chat = Chat::default();
        let mut other = Chat::default();
        finish(&mut chat, &child, "Passed\nfirst");
        finish(&mut other, &child, "Passed\nsecond");
        chat.preview_tests(&mut other, Some(child.clone()));
        let manifest = child.join("Cargo.toml");
        std::fs::write(&manifest, "[workspace]").unwrap();
        assert!(!chat.validate_tests(&mut other));
        assert!(chat.library.is_none() && chat.retained.is_none() && other.retained.is_none());
        std::fs::remove_file(manifest).unwrap();
        chat.preview_tests(&mut other, Some(child.clone()));
        chat.library_action(3);
        assert!(chat.library.as_ref().unwrap().confirming());
        finish(&mut other, &child, "Passed\nsecond");
        chat.preview_tests(&mut other, None);
        assert!(other.retained.is_none());
    }

    #[test]
    fn a_large_result_never_enters_approval_or_conversation_history() {
        let root = workspace();
        let mut chat = Chat::default();
        let mut other = Chat::default();
        let output = format!(
            "Failed (exit 101) · partial output\n{}",
            "private\n".repeat(2048)
        );
        finish(&mut chat, root.path(), &output);
        chat.record("question".into(), "answer");
        assert!(!format!("{:?}", chat.history()).contains("private"));
        chat.preview_tests(&mut other, Some(root.path().into()));
        let preview = chat.library.as_ref().unwrap();
        assert!(preview.confirming());
        assert!(preview.instructions().contains("partial output"));
        assert!(!preview.instructions().contains("private"));
        chat.library_action(3);
        assert!(chat
            .library
            .as_ref()
            .unwrap()
            .instructions()
            .contains("private"));
        assert!(chat.attachment.is_none());
    }

    #[test]
    fn replacing_the_directory_at_the_same_path_invalidates_approval() {
        let parent = tempfile::tempdir().unwrap();
        let root = parent.path().join("project");
        let create = || {
            std::fs::create_dir(&root).unwrap();
            std::fs::write(root.join("Cargo.toml"), "[workspace]").unwrap();
        };
        create();
        let mut chat = Chat::default();
        let mut other = Chat::default();
        finish(&mut chat, &root, "Passed\nfirst");
        chat.preview_tests(&mut other, Some(root.clone()));
        std::fs::rename(&root, parent.path().join("original")).unwrap();
        create();
        assert!(!chat.validate_tests(&mut other));
        assert!(chat.library.is_none() && chat.retained.is_none());
    }

    #[cfg(unix)]
    #[test]
    fn a_repointed_alias_invalidates_even_when_the_previous_target_exists() {
        let first = workspace();
        let second = workspace();
        let alias = first.path().join("active");
        std::os::unix::fs::symlink(first.path(), &alias).unwrap();
        let tests = Tests::preview(Some(alias.clone()));
        assert!(tests.current());
        std::fs::remove_file(&alias).unwrap();
        std::os::unix::fs::symlink(second.path(), &alias).unwrap();
        assert!(!tests.current());
    }

    #[cfg(unix)]
    #[test]
    fn control_characters_never_reach_the_approval_prompt() {
        let root = workspace();
        let project = root.path().join("line\nbreak");
        std::fs::create_dir(&project).unwrap();
        let tests = Tests::preview(Some(project));
        assert!(!tests.confirming());
        assert!(!tests.instructions().contains("break"));
    }
}
