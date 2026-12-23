//! Whole-file Git review. Ownership follows the exact index generation in one chat.
use super::{
    bridge::Chat,
    library::Library,
    markdown::Reference,
    project_files::eligible,
    repository::{Scope, Worker},
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::PathBuf, sync::mpsc::TryRecvError};

#[derive(Default)]
pub(super) struct Selection {
    snapshot: Value,
    owned: BTreeMap<String, (Value, Vec<String>)>,
    pub subject: String,
}
#[derive(PartialEq, Clone, Copy)]
enum View {
    Start,
    List,
    Patch,
    Stage,
    Unstage,
    Release,
    Subject,
    Commit,
    Done,
}

pub(super) struct Changes {
    scope: Scope,
    view: View,
    worker: Option<Worker>,
    entries: Vec<(String, String)>,
    omitted: usize,
    index: usize,
    page: usize,
    pages: Vec<(usize, String)>,
    state: Value,
    notice: String,
    pub display: String,
}
impl Chat {
    pub fn changes(&mut self, path: Option<PathBuf>) {
        if self.pending || self.attachment.is_some() || self.library.is_some() {
            return;
        }
        let Some(scope) = Scope::inspect(path) else {
            self.error = Some("Open a regular local Git worktree.");
            return;
        };
        self.select_reply(None);
        let mut changes = Changes {
            display: String::new(),
            scope,
            view: View::Start,
            worker: None,
            entries: Vec::new(),
            omitted: 0,
            index: 0,
            page: 0,
            pages: Vec::new(),
            state: Value::Null,
            notice: String::new(),
        };
        changes.display = changes.text(&self.git_selection);
        self.library = Some(Library::Changes(Box::new(changes)));
    }
    pub fn change_action(&mut self, key: usize) {
        let Some(Library::Changes(changes)) = &mut self.library else {
            return;
        };
        if key == 10 && changes.view == View::Patch && !changes.busy() {
            let line = changes.pages[changes.page].0.max(1);
            let reference = Reference {
                path: changes.path().to_owned(),
                line,
            };
            let source = changes.scope.source();
            let prior = self.library.take();
            self.show_targets(Some(source), vec![reference], Some(0), 0, None);
            if let (Some(Library::Changes(prior)), Some(Library::Source(viewer))) =
                (prior, &mut self.library)
            {
                viewer.changes = Some(prior);
            }
        } else if changes.action(key, &mut self.git_selection) {
            self.library = None;
        } else {
            changes.display = changes.text(&self.git_selection);
        }
    }
}
impl Changes {
    pub fn busy(&self) -> bool {
        self.worker.is_some()
    }
    pub fn writing(&self) -> bool {
        self.busy() && matches!(self.view, View::Stage | View::Unstage | View::Commit)
    }
    pub fn typing(&self) -> bool {
        self.view == View::Subject && !self.busy()
    }
    fn last(&self) -> bool {
        self.page + 1 >= self.pages.len()
    }
    fn path(&self) -> &str {
        self.entries
            .get(self.index)
            .map_or("", |entry| entry.1.as_str())
    }
    pub fn controls(&self) -> &'static [&'static str] {
        if self.busy() {
            return &[];
        }
        match self.view {
            View::Start => &["F6 Inspect"],
            View::List => &[
                "Up/Down files",
                "Enter diff",
                "F5 Refresh",
                "F2 Commit",
                "F4 Release all",
            ],
            View::Release => &["F6 Release all", "F1 Cancel"],
            View::Patch if !self.last() => &["F3 Next", "F4 Back", "Enter source", "F1 Files"],
            View::Patch => &[
                "F2 Stage",
                "F3 Unstage",
                "F4 Back",
                "Enter source",
                "F1 Files",
            ],
            View::Stage => &["F6 Stage", "F1 Cancel"],
            View::Unstage => &["F6 Unstage", "F1 Cancel"],
            View::Subject => &["Enter review", "F1 Cancel"],
            View::Commit if !self.last() => &["F3 Next", "F4 Back", "F1 Cancel"],
            View::Commit => &["F6 Commit", "F4 Back", "F1 Cancel"],
            View::Done => &["F5 Refresh"],
        }
    }
    pub fn text(&self, selection: &Selection) -> String {
        let header = self.scope.header();
        if self.busy() {
            return if self.writing() {
                "Updating local repository. Wait for the result.".into()
            } else {
                "Reading local Git state…".into()
            };
        }
        let branch = selection.snapshot["branch"]
            .as_str()
            .unwrap_or("")
            .trim_start_matches("refs/heads/")
            .escape_default()
            .to_string();
        let branch = if branch.is_empty() {
            "detached".to_owned()
        } else {
            branch
        };
        let short = selection.snapshot["head"]
            .as_str()
            .unwrap_or("")
            .chars()
            .take(10)
            .collect::<String>();
        let short = if short.is_empty() {
            "unborn".to_owned()
        } else {
            short
        };
        let files = selection.owned.len();
        let count = if files == 1 {
            "1 file".to_owned()
        } else {
            format!("{files} files")
        };
        let path = self.path();
        let body = match self.view {
            View::Start => format!(
                "{header}\n\nInspect branch, status and selected diffs?\nLocal Git only. Trust this repository and its configuration. Outside source scope stays untouched. No data sent to assistants."
            ),
            View::List => {
                let mut text = format!(
                    "{header}\nBranch {branch}  {short} · {files} staged by F8\nSource index / worktree · {} changes · {} hidden",
                    self.entries.len(),
                    self.omitted
                );
                for (index, (status, path)) in self
                    .entries
                    .iter()
                    .enumerate()
                    .skip(self.index.saturating_sub(2))
                    .take(5)
                {
                    let marker = if index == self.index { ">" } else { " " };
                    let owned = if selection.owned.contains_key(path) {
                        " [F8]"
                    } else {
                        ""
                    };
                    text.push_str(&format!(
                        "\n{marker} {status}  {}{owned}",
                        path.escape_default()
                    ));
                }
                text
            }
            View::Patch | View::Commit => {
                let title = if self.view == View::Patch {
                    path.escape_default().to_string()
                } else {
                    format!(
                        "Local commit · {count} · {branch} {short}\n{}",
                        selection.subject.escape_default()
                    )
                };
                format!(
                    "{title}\nPage {} of {} · escaped text\n{}",
                    self.page + 1,
                    self.pages.len(),
                    self.pages[self.page].1
                )
            }
            View::Stage | View::Unstage => {
                let operation = if self.view == View::Stage {
                    "Stage entire reviewed file"
                } else {
                    "Unstage reviewed F8 file"
                };
                format!(
                    "{operation}?\n{header}\n{branch} {short}\n{}\nChanges the index only.",
                    path.escape_default()
                )
            }
            View::Release => format!(
                "Forget all {count} selected by F8?\n{header}\n{branch} {short}\nFiles and Git staging stay intact. F8 cannot unstage them afterward."
            ),
            View::Subject => format!(
                "Commit {count} staged by this F8 chat.\nOther staged changes stay out.\n{header}\n{branch} {short}\nEnter a single-line subject (1–120 bytes)."
            ),
            View::Done => String::new(),
        };
        format!("{body}\n{}", self.notice)
    }
    fn launch(&mut self, request: Value) {
        self.notice.clear();
        match self.scope.run(request) {
            Ok(worker) => self.worker = Some(worker),
            Err(error) => self.notice = error,
        }
    }
    fn action(&mut self, key: usize, selection: &mut Selection) -> bool {
        if self.busy() {
            return key == 0 && !self.writing();
        }
        if key == 0 {
            return true;
        }
        self.notice.clear();
        let path = self.path().to_owned();
        let snapshot = &selection.snapshot;
        match (self.view, key) {
            (View::Start, 6) | (View::Done | View::List, 5) => {
                self.view = View::Start;
                self.launch(json!({"operation":"status"}));
            }
            (View::List, 4) if !selection.owned.is_empty() => self.view = View::Release,
            (View::List, 4) => self.notice = "No F8 selection.".into(),
            (View::Release, 6) => {
                selection.owned.clear();
                self.view = View::List;
                self.notice = "Released selection. Index unchanged.".into();
            }
            (View::List, 8) => self.index = self.index.saturating_sub(1),
            (View::List, 9) => {
                self.index = (self.index + 1).min(self.entries.len().saturating_sub(1))
            }
            (View::List, 10) if !path.is_empty() => {
                self.launch(json!({"operation":"inspect","path":path,"snapshot":snapshot}))
            }
            (View::List, 2) if !selection.owned.is_empty() => self.view = View::Subject,
            (View::List, 2) => self.notice = "Review and stage a file in F8 first.".into(),
            (View::Patch | View::Commit, 3) if !self.last() => self.page += 1,
            (View::Patch | View::Commit, 4) => self.page = self.page.saturating_sub(1),
            (View::Patch, 2) if self.last() => {
                if self.state["original"] != self.state["staged"] || selection.owned.len() >= 8 {
                    self.notice = "Already staged or eight files selected.".into();
                } else {
                    self.view = View::Stage;
                }
            }
            (View::Patch, 3) if self.last() => {
                if selection.owned.get(&path).is_some_and(|(state, _)| {
                    ["original", "staged", "mode"]
                        .iter()
                        .all(|key| state[*key] == self.state[*key])
                }) {
                    self.view = View::Unstage;
                } else {
                    self.notice = "Only unchanged F8 staging can be undone.".into();
                }
            }
            (View::Stage | View::Unstage, 6) => {
                let operation = if self.view == View::Stage {
                    "stage"
                } else {
                    "unstage"
                };
                self.launch(json!({"operation":operation,"path":path,"snapshot":snapshot,"state":self.state,"owned":selection.owned.get(&path).map(|item|&item.0)}));
            }
            (View::Subject, 10) => {
                if selection.subject.is_empty()
                    || selection.subject.trim() != selection.subject
                    || selection.subject.len() > 120
                    || selection.subject.chars().any(|letter| {
                        !(letter.is_alphanumeric() || letter.is_ascii_graphic() || letter == ' ')
                    })
                {
                    self.notice =
                        "Use letters, digits, ASCII punctuation and internal spaces.".into();
                } else {
                    let selected = selection
                        .owned
                        .iter()
                        .map(|(path, (state, _))| (path, state))
                        .collect::<BTreeMap<_, _>>();
                    self.launch(
                        json!({"operation":"validate","selected":selected,"snapshot":snapshot}),
                    );
                }
            }
            (View::Commit, 6) if self.last() => {
                let selected = selection
                    .owned
                    .iter()
                    .map(|(path, (state, _))| (path, state))
                    .collect::<BTreeMap<_, _>>();
                self.launch(json!({"operation":"commit","selected":selected,"subject":selection.subject,"snapshot":snapshot}));
            }
            (View::Commit, 1) => self.view = View::Subject,
            (View::Release | View::Patch | View::Subject | View::Stage | View::Unstage, 1) => {
                self.view = View::List
            }
            _ => {}
        }
        false
    }
    pub fn poll(&mut self, selection: &mut Selection) -> bool {
        let Some(worker) = &self.worker else {
            return false;
        };
        let result = match worker.result.try_recv() {
            Ok(reply) => reply,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => {
                Err("Worker stopped. Inspect again before retrying.".into())
            }
        };
        self.worker = None;
        if let Err(error) = result.and_then(|reply| self.accept(selection, reply)) {
            self.notice = error;
            if matches!(self.view, View::Subject | View::List) {
                self.view = View::List;
            } else {
                self.view = View::Done;
            }
        }
        self.display = self.text(selection);
        true
    }
    fn accept(&mut self, selection: &mut Selection, reply: Value) -> Result<(), String> {
        let invalid = "Incomplete Git response. Inspect again.";
        let snapshot = &reply["snapshot"];
        match self.view {
            View::Start => {
                if !snapshot.is_object() {
                    return Err(invalid.into());
                }
                if *snapshot != selection.snapshot {
                    if !selection.owned.is_empty() {
                        self.notice="Index or repository changed. Earlier staging remains in Git and is no longer managed here.".into();
                    }
                    if selection.snapshot["roots"] != snapshot["roots"] {
                        selection.subject.clear();
                    }
                    selection.snapshot = snapshot.clone();
                    selection.owned.clear();
                }
                self.entries.clear();
                self.omitted = reply["omitted"].as_u64().ok_or(invalid)? as usize;
                for entry in reply["entries"].as_array().ok_or(invalid)? {
                    let path = entry[1].as_str().ok_or(invalid)?;
                    if eligible(path) {
                        self.entries.push((
                            entry[0].as_str().ok_or(invalid)?.to_owned(),
                            path.to_owned(),
                        ));
                    } else {
                        self.omitted += 1;
                    }
                }
                self.view = View::List;
                self.index = 0;
            }
            View::List => {
                self.pages.clear();
                self.state = reply["state"].clone();
                let rows = reply["rows"].as_array().ok_or(invalid)?;
                let mut lines = Vec::new();
                let mut location = 1;
                for row in rows {
                    let number = row[0].as_u64().ok_or(invalid)? as usize;
                    if number > 0 {
                        location = number;
                    }
                    let text = row[1].as_str().ok_or(invalid)?;
                    if !text.is_ascii() {
                        return Err(invalid.into());
                    }
                    for chunk in text.as_bytes().chunks(40) {
                        lines.push((location, String::from_utf8_lossy(chunk).into_owned()));
                    }
                }
                for chunk in lines.chunks(6) {
                    self.pages.push((
                        chunk[0].0,
                        chunk
                            .iter()
                            .map(|(_, text)| text.as_str())
                            .collect::<Vec<_>>()
                            .join("\n"),
                    ));
                }
                if self.pages.is_empty() {
                    return Err(invalid.into());
                }
                self.page = 0;
                self.view = View::Patch;
            }
            View::Stage | View::Unstage => {
                if !snapshot.is_object() || !reply["state"].is_object() {
                    return Err(invalid.into());
                }
                selection.snapshot = snapshot.clone();
                let path = self.path().to_owned();
                self.notice = if self.view == View::Stage {
                    selection.owned.insert(
                        path.clone(),
                        (
                            reply["state"].clone(),
                            self.pages
                                .iter()
                                .enumerate()
                                .map(|(index, (_, text))| {
                                    if index == 0 {
                                        text.replacen("Unstaged", "Selected for commit", 1)
                                    } else {
                                        text.clone()
                                    }
                                })
                                .collect(),
                        ),
                    );
                    format!(
                        "Staged {}. Refresh to review or commit.",
                        path.escape_default()
                    )
                } else {
                    selection.owned.remove(&path);
                    format!("Unstaged {}. File unchanged.", path.escape_default())
                };
                self.view = View::Done;
            }
            View::Subject => {
                if snapshot != &selection.snapshot || selection.owned.is_empty() {
                    return Err(invalid.into());
                }
                self.pages.clear();
                for (path, (_, pages)) in &selection.owned {
                    for page in pages {
                        self.pages
                            .push((0, format!("{}\n{page}", path.escape_default())));
                    }
                }
                self.pages.push((
                    0,
                    format!(
                        "{}\nCommit only these reviewed files locally?\nNo remote operation.",
                        self.scope.header()
                    ),
                ));
                self.view = View::Commit;
                self.page = 0;
            }
            View::Commit => {
                let oid = reply["commit"].as_str().ok_or(invalid)?;
                self.notice = format!("Committed locally\n{oid}\nNo push.");
                *selection = Selection::default();
                self.view = View::Done;
            }
            _ => return Err(invalid.into()),
        }
        Ok(())
    }
}
