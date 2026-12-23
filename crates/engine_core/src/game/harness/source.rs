//! Shared local viewer for the engine and MIDI Evil. Only an explicit open reads a file.
use super::{bridge::Chat, library::Library, markdown::Reference};
use super::{checked_file, proposal::Excerpt};
use std::sync::Arc;
use std::{
    io::Read,
    path::{Component, Path, PathBuf},
    sync::mpsc::{self, Receiver, TryRecvError},
};

pub(super) const LIMIT: u64 = 512 * 1024;
const UNAVAILABLE: &str = "Cannot open this project file.";
const UNSUPPORTED: &str = "Preview needs UTF-8 text up to 512 KiB.";
const PAGE: usize = 32;

#[derive(Debug)]
pub(super) struct Original {
    pub path: PathBuf,
    pub text: String,
    pub metadata: std::fs::Metadata,
    pub(super) root_identity: Option<(u64, u64)>,
    pub identity: Option<(u64, u64, i64, i64)>,
    pub lines: Vec<String>,
}

pub(super) fn load(project: &Path, target: &Reference) -> Preview {
    preview(read_text(project, &target.path, None)?, target.line)
}

pub(super) fn read_text(
    project: &Path,
    relative: &str,
    device: Option<u64>,
) -> Result<Original, &'static str> {
    let root = project.canonicalize().map_err(|_| UNAVAILABLE)?;
    if device.is_some() && root != project {
        return Err(UNAVAILABLE);
    }
    let root_identity = super::retained::directory_identity(&root);
    let mut path = root.clone();
    for part in Path::new(relative).components() {
        let Component::Normal(name) = part else {
            return Err(UNAVAILABLE);
        };
        path.push(name);
        let metadata = path.symlink_metadata().map_err(|_| UNAVAILABLE)?;
        if metadata.is_symlink() {
            return Err(UNAVAILABLE);
        }
    }
    if !path.is_file()
        || !path
            .canonicalize()
            .map_err(|_| UNAVAILABLE)?
            .starts_with(&root)
    {
        return Err(UNAVAILABLE);
    }
    let file = checked_file::open(&path).ok_or(UNAVAILABLE)?;
    let metadata = file.metadata().map_err(|_| UNAVAILABLE)?;
    if !metadata.is_file() || metadata.len() > LIMIT {
        return Err(UNSUPPORTED);
    }
    let identity = checked_file::identity(&file);
    if device.is_some_and(|expected| identity.map(|identity| identity.0) != Some(expected)) {
        return Err(UNAVAILABLE);
    }
    let mut text = String::new();
    file.take(LIMIT + 1)
        .read_to_string(&mut text)
        .map_err(|_| UNSUPPORTED)?;
    if text.len() as u64 > LIMIT || text.contains('\0') {
        return Err(UNSUPPORTED);
    }
    Ok(Original {
        root_identity,
        path,
        text,
        metadata,
        identity,
        lines: Vec::new(),
    })
}

pub(super) fn preview(mut original: Original, line_number: usize) -> Preview {
    let lines: Vec<_> = original
        .text
        .lines()
        .map(|line| {
            let mut characters = line.chars();
            let mut shown: String = characters.by_ref().take(512).collect();
            if characters.next().is_some() {
                shown.push('…')
            }
            shown
        })
        .collect();
    if line_number > lines.len().max(1) {
        return Err("Requested line is outside this file.");
    }
    original.lines = lines;
    Ok(Arc::new(original))
}

type Preview = Result<Arc<Original>, &'static str>;

pub(super) struct Viewer {
    root: Option<PathBuf>,
    targets: Vec<Reference>,
    selected: usize,
    first: usize,
    anchor: usize,
    cursor: usize,
    pub notice: Option<&'static str>,
    worker: Option<Receiver<Preview>>,
    preview: Option<Preview>,
    return_scroll: usize,
    pub tests: Option<Box<super::test_runner::Tests>>,
    pub changes: Option<Box<super::changes::Changes>>,
    pub explorer: Option<Box<super::explorer::Explorer>>,
}

impl Chat {
    pub fn has_selection(&self) -> bool {
        self.attachment
            .as_ref()
            .is_some_and(|attachment| attachment.selection.is_some())
    }
    pub fn excerpt(&self) -> Option<&Excerpt> {
        match self.attachment.as_ref()?.selection.as_ref()? {
            super::bridge::Selection::Source(source) => Some(source),
            super::bridge::Selection::Diagnostics(_) => None,
        }
    }
    pub fn stage_source(&mut self, propose: bool) -> bool {
        let Some(Library::Source(viewer)) = &mut self.library else {
            return false;
        };
        let Some((original, target)) = viewer.opened() else {
            return false;
        };
        let current_root = original
            .path
            .ancestors()
            .nth(std::path::Path::new(&target.path).components().count())
            .and_then(super::retained::directory_identity);
        if current_root.is_none() || current_root != original.root_identity {
            viewer.notice = Some("Source root changed. Reopen the file.");
            return false;
        }
        if original.lines.is_empty() {
            return false;
        }
        let result = Excerpt::stage(
            original.clone(),
            target.clone(),
            viewer.anchor.min(viewer.cursor)..=viewer.anchor.max(viewer.cursor),
            propose,
        );
        match result.and_then(|item| self.add_item(item)) {
            Ok(()) => {
                self.library = None;
                self.select_reply(None);
                self.error = None;

                true
            }
            Err(error) => {
                if let Some(Library::Source(viewer)) = &mut self.library {
                    viewer.notice = Some(error);
                }
                false
            }
        }
    }
    pub fn close_source(&mut self) -> usize {
        let Some(Library::Source(viewer)) = &mut self.library else {
            return 0;
        };
        let scroll = viewer.return_scroll;
        self.library = viewer
            .tests
            .take()
            .map(|tests| Library::Tests(*tests))
            .or_else(|| viewer.changes.take().map(Library::Changes))
            .or_else(|| viewer.explorer.take().map(Library::Project));
        scroll
    }

    pub fn sources(
        &mut self,
        root: Option<PathBuf>,
        clicked: Option<&Reference>,
        return_scroll: usize,
    ) {
        if self.pending || self.library.is_some() || self.code.is_some() {
            return;
        }
        let mut targets = Vec::new();
        for index in (0..self.questions.len()).rev() {
            if self.reading.is_some_and(|current| current != index) {
                continue;
            }
            if let Some(answer) = self.answer(index) {
                for reference in super::markdown::references(answer) {
                    if !targets.contains(&reference) {
                        targets.push(reference)
                    }
                }
            }
        }
        let selected = clicked.and_then(|target| targets.iter().position(|item| item == target));
        if clicked.is_some() && selected.is_none() {
            return;
        }
        self.show_targets(root, targets, selected, return_scroll, None);
    }

    pub fn show_targets(
        &mut self,
        root: Option<PathBuf>,
        targets: Vec<Reference>,
        selected: Option<usize>,
        return_scroll: usize,
        tests: Option<Box<super::test_runner::Tests>>,
    ) {
        let mut viewer = Viewer {
            changes: None,
            explorer: None,
            tests,
            root,
            targets,
            selected: selected.unwrap_or(0),
            first: 0,
            anchor: 0,
            cursor: 0,
            notice: None,
            worker: None,
            preview: None,
            return_scroll,
        };
        if selected.is_some() {
            viewer.open();
        }
        self.library = Some(Library::Source(viewer));
    }
}

impl Viewer {
    pub fn opened(&self) -> Option<(&Arc<Original>, &Reference)> {
        Some((
            self.preview.as_ref()?.as_ref().ok()?,
            self.targets.get(self.selected)?,
        ))
    }
    pub fn from_project(
        explorer: Box<super::explorer::Explorer>,
        target: Reference,
        original: Arc<Original>,
    ) -> Self {
        let cursor = target.line - 1;
        Self {
            changes: None,
            explorer: Some(explorer),
            root: None,
            targets: vec![target],
            selected: 0,
            first: cursor.saturating_sub(3),
            anchor: cursor,
            cursor,
            notice: None,
            worker: None,
            preview: Some(Ok(original)),
            return_scroll: 0,
            tests: None,
        }
    }

    pub fn select_row(&mut self, offset: usize, extend: bool) {
        let Some(Ok(original)) = &self.preview else {
            return;
        };
        let index = self.first + offset;
        if offset >= PAGE || index >= original.lines.len() {
            return;
        }
        self.cursor = index;
        if !extend {
            self.anchor = index;
        }
        self.notice = None;
    }

    pub fn busy(&self) -> bool {
        self.worker.is_some()
    }
    pub fn select(&mut self, delta: isize) -> bool {
        if self.busy() {
            return false;
        }
        let index = self
            .selected
            .saturating_add_signed(delta)
            .min(self.targets.len().saturating_sub(1));
        if index != self.selected {
            self.notice = None;
            self.selected = index;
            self.preview = None;
            return true;
        }
        false
    }

    pub fn page(&mut self, down: bool) -> bool {
        let before = self.first;
        if let Some(Ok(original)) = &self.preview {
            let lines = &original.lines;
            if down {
                if self.first + PAGE < lines.len() {
                    self.first += PAGE
                }
            } else {
                self.first = self.first.saturating_sub(PAGE)
            }
        }
        if before != self.first {
            self.notice = None;
        }
        before != self.first
    }
    pub fn step(&mut self, down: bool, extend: bool) -> bool {
        let Some(Ok(original)) = &self.preview else {
            return false;
        };
        let before = self.cursor;
        self.cursor = self
            .cursor
            .saturating_add_signed(if down { 1 } else { -1 })
            .min(original.lines.len().saturating_sub(1));
        let changed = before != self.cursor || (!extend && self.anchor != self.cursor);
        if !extend {
            self.anchor = self.cursor;
        }
        if changed {
            self.first = self.cursor.saturating_sub(2);
            self.notice = None;
        }
        changed
    }

    pub fn open(&mut self) -> bool {
        if self.explorer.is_some() || self.busy() {
            return false;
        }
        let Some(target) = self.targets.get(self.selected).cloned() else {
            return false;
        };
        let Some(root) = self.root.clone() else {
            self.preview = Some(Err(UNAVAILABLE));
            return true;
        };
        self.notice = None;
        self.anchor = target.line - 1;
        self.cursor = self.anchor;
        self.first = target.line.saturating_sub(4);
        let (sender, receiver) = mpsc::channel();
        if std::thread::Builder::new()
            .spawn(move || {
                let _ = sender.send(load(&root, &target));
            })
            .is_ok()
        {
            self.preview = None;
            self.worker = Some(receiver);
        } else {
            self.preview = Some(Err(UNAVAILABLE))
        }
        true
    }

    pub fn poll(&mut self) -> bool {
        let Some(receiver) = &self.worker else {
            return false;
        };
        self.preview = Some(match receiver.try_recv() {
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => Err(UNAVAILABLE),
            Ok(result) => result,
        });
        self.worker = None;
        true
    }

    pub fn title(&self) -> String {
        let Some(target) = self.targets.get(self.selected) else {
            return "No source references in this view.".into();
        };
        format!(
            "Source {} of {}  /  {target}",
            self.selected + 1,
            self.targets.len()
        )
    }

    pub fn body(&self) -> String {
        let Some(_) = self.targets.get(self.selected) else {
            return "Try a reply containing src/main.rs:12.".into();
        };
        if self.busy() {
            return "Opening…".into();
        }
        match &self.preview {
            None => "Enter to open a local, read-only preview.".into(),
            Some(Err(error)) => error.to_string(),
            Some(Ok(original)) if original.lines.is_empty() => "Empty file.".into(),
            Some(Ok(original)) => {
                let lines = &original.lines;
                let mut output = format!(
                    "Lines {}–{} of {} / selected {}–{}\n{}\n",
                    self.first + 1,
                    (self.first + PAGE).min(lines.len()),
                    lines.len(),
                    self.anchor.min(self.cursor) + 1,
                    self.anchor.max(self.cursor) + 1,
                    self.notice
                        .unwrap_or("Click or Ctrl+Up/Down · Shift extends")
                );
                for (index, line) in lines.iter().enumerate().skip(self.first).take(PAGE) {
                    let marker = if (self.anchor.min(self.cursor)..=self.anchor.max(self.cursor))
                        .contains(&index)
                    {
                        ">"
                    } else {
                        " "
                    };
                    output.push_str(&format!(
                        "{marker}{:4}  {}\n",
                        index + 1,
                        line.replace('\t', "    ")
                    ));
                }
                output
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn local_previews_refuse_escape_binary_missing_lines_and_oversize() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        let path = root.join("sample.rs");
        let mut target = Reference {
            path: "sample.rs".into(),
            line: 2,
        };
        fs::write(&path, "hello\n\tworld").unwrap();
        assert_eq!(load(root, &target).unwrap().lines, ["hello", "\tworld"]);
        fs::write(&path, "").unwrap();
        assert!(load(root, &target).is_err());
        target.line = 1;
        assert!(load(root, &target).unwrap().lines.is_empty());
        target.line = 2;
        fs::write(&path, "one").unwrap();
        assert!(load(root, &target).is_err());
        fs::write(&path, "one\ntwo\0").unwrap();
        assert!(load(root, &target).is_err());
        fs::write(&path, vec![b'x'; LIMIT as usize + 1]).unwrap();
        assert_eq!(load(root, &target).unwrap_err(), (UNSUPPORTED));
        fs::write(&path, "one\ntwo").unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&path, root.join("link.rs")).unwrap();
            target.path = "link.rs".into();
            assert_eq!(load(root, &target).unwrap_err(), (UNAVAILABLE));
        }
        target.path = "../sample.rs".into();
        assert_eq!(load(root, &target).unwrap_err(), (UNAVAILABLE));
    }

    #[test]
    fn selecting_and_previewing_do_not_touch_prompt_or_history() {
        let mut chat = Chat::default();
        chat.record("question".into(), "a.rs:41 b.rs");
        chat.draft = "keep".into();
        let history = chat.history();
        chat.browse(true);
        chat.sources(None, None, 5);
        let Some(Library::Source(viewer)) = &mut chat.library else {
            panic!()
        };
        assert!(viewer.title().contains("a.rs:41"));
        viewer.first = 37;
        viewer.cursor = 40;
        viewer.anchor = 40;
        let directory = tempfile::tempdir().unwrap();
        fs::write(directory.path().join("a.rs"), "example\n".repeat(80)).unwrap();
        viewer.preview = Some(load(directory.path(), &viewer.targets[0]));
        assert!(viewer.body().contains(">  41  example"));
        assert!(!viewer.select(-1));
        assert!(viewer.page(true));
        assert!(!viewer.page(true));
        assert!(viewer.body().contains("70–80"));
        assert_eq!((viewer.anchor, viewer.cursor), (40, 40));
        viewer.select(1);
        assert!(!viewer.body().contains("example"));
        assert!(viewer.title().contains("b.rs:1"));
        assert_eq!(chat.draft, "keep");
        assert_eq!(chat.history(), history);
    }
}
