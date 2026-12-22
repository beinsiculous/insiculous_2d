//! Shared read-only viewer for the engine and MIDI Evil. Only an explicit open reads a file.
use super::checked_file;
use super::{
    bridge::Chat,
    library::Library,
    markdown::{Reference, references},
};
use std::{
    io::Read,
    path::{Component, Path, PathBuf},
    sync::mpsc::{self, Receiver, TryRecvError},
};

const LIMIT: u64 = 512 * 1024;
const UNAVAILABLE: &str = "Cannot open this project file.";
const UNSUPPORTED: &str = "Preview needs UTF-8 text up to 512 KiB.";
const PAGE: usize = 32;

fn load(project: &Path, target: &Reference) -> Result<Vec<String>, &'static str> {
    let root = project.canonicalize().map_err(|_| UNAVAILABLE)?;
    let mut path = root.clone();
    for part in Path::new(&target.path).components() {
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
    let mut text = String::new();
    file.take(LIMIT + 1)
        .read_to_string(&mut text)
        .map_err(|_| UNSUPPORTED)?;
    if text.len() as u64 > LIMIT || text.contains('\0') {
        return Err(UNSUPPORTED);
    }
    let lines: Vec<_> = text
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
    if target.line > lines.len().max(1) {
        return Err("Requested line is outside this file.");
    }
    Ok(lines)
}

type Preview = Result<Vec<String>, &'static str>;

pub(super) struct Viewer {
    root: Option<PathBuf>,
    targets: Vec<Reference>,
    selected: usize,
    first: usize,
    worker: Option<Receiver<Preview>>,
    preview: Option<Preview>,
    return_scroll: usize,
}

impl Chat {
    pub fn close_source(&mut self) -> usize {
        let Some(Library::Source(viewer)) = &self.library else {
            return 0;
        };
        let scroll = viewer.return_scroll;
        self.library = None;
        scroll
    }

    pub fn sources(
        &mut self,
        root: Option<PathBuf>,
        clicked: Option<&Reference>,
        return_scroll: usize,
    ) {
        if self.pending
            || self.attachment.is_some()
            || self.library.is_some()
            || self.code.is_some()
        {
            return;
        }
        let mut targets = Vec::new();
        for index in (0..self.questions.len()).rev() {
            if self.reading.is_some_and(|current| current != index) {
                continue;
            }
            if let Some(answer) = self.answer(index) {
                for reference in references(answer) {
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
        let mut viewer = Viewer {
            root,
            targets,
            selected: selected.unwrap_or(0),
            first: 0,
            worker: None,
            preview: None,
            return_scroll,
        };
        if clicked.is_some() {
            viewer.open();
        }
        self.library = Some(Library::Source(viewer));
    }
}

impl Viewer {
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
            self.selected = index;
            self.preview = None;
            return true;
        }
        false
    }

    pub fn page(&mut self, down: bool) -> bool {
        let before = self.first;
        if let Some(Ok(lines)) = &self.preview {
            if down {
                if self.first + PAGE < lines.len() {
                    self.first += PAGE
                }
            } else {
                self.first = self.first.saturating_sub(PAGE)
            }
        }
        before != self.first
    }

    pub fn open(&mut self) -> bool {
        if self.busy() {
            return false;
        }
        let Some(target) = self.targets.get(self.selected).cloned() else {
            return false;
        };
        let Some(root) = self.root.clone() else {
            self.preview = Some(Err(UNAVAILABLE));
            return true;
        };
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
        let Some(target) = self.targets.get(self.selected) else {
            return "Try a reply containing src/main.rs:12.".into();
        };
        if self.busy() {
            return "Opening…".into();
        }
        match &self.preview {
            None => "Enter to open a local, read-only preview.".into(),
            Some(Err(error)) => error.to_string(),
            Some(Ok(lines)) if lines.is_empty() => "Empty file.".into(),
            Some(Ok(lines)) => {
                let mut output = format!(
                    "Lines {}–{} of {}\n",
                    self.first + 1,
                    (self.first + PAGE).min(lines.len()),
                    lines.len()
                );
                for (index, line) in lines.iter().enumerate().skip(self.first).take(PAGE) {
                    let marker = if index + 1 == target.line { ">" } else { " " };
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
        assert_eq!(load(root, &target).unwrap(), ["hello", "\tworld"]);
        fs::write(&path, "").unwrap();
        assert!(load(root, &target).is_err());
        target.line = 1;
        assert!(load(root, &target).unwrap().is_empty());
        target.line = 2;
        fs::write(&path, "one").unwrap();
        assert!(load(root, &target).is_err());
        fs::write(&path, "one\ntwo\0").unwrap();
        assert!(load(root, &target).is_err());
        fs::write(&path, vec![b'x'; LIMIT as usize + 1]).unwrap();
        assert_eq!(load(root, &target), Err(UNSUPPORTED));
        fs::write(&path, "one\ntwo").unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&path, root.join("link.rs")).unwrap();
            target.path = "link.rs".into();
            assert_eq!(load(root, &target), Err(UNAVAILABLE));
        }
        target.path = "../sample.rs".into();
        assert_eq!(load(root, &target), Err(UNAVAILABLE));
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
        viewer.preview = Some(Ok(vec!["example".into(); 80]));
        assert!(viewer.body().contains(">  41  example"));
        assert!(!viewer.select(-1));
        assert!(viewer.page(true));
        assert!(!viewer.page(true));
        assert!(viewer.body().contains("70–80"));
        viewer.select(1);
        assert!(!viewer.body().contains("example"));
        assert!(viewer.title().contains("b.rs:1"));
        assert_eq!(chat.draft, "keep");
        assert_eq!(chat.history(), history);
    }
}
