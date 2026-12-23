//! Shared, local file browser. Only the explicit listing approval can start Git.
use super::{
    bridge::Chat,
    library::Library,
    markdown::Reference,
    project_files::{self, Budget, Matches, Project},
    source::Original,
};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
};

const PAGE: usize = 6;
const QUERY_BYTES: usize = 256;
const ROOT_CHARS: usize = 100;
const BUSY: &str = "Another file operation is stopping. Refresh to try again.";

enum Completed {
    Inspected(Project),
    Listed(project_files::Listing),
    Found(Matches),
    Opened(Reference, Arc<Original>),
}

type Outcome = Result<Completed, &'static str>;

struct Worker {
    cancel: Arc<AtomicBool>,
    receiver: Receiver<Outcome>,
    listing_git: bool,
    thread: std::thread::Thread,
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.thread.unpark();
        if self.listing_git {
            // A desktop shutdown can end the worker before it reaps Git.
            // Bound the grace period even if a filesystem call is stuck.
            let _ = self
                .receiver
                .recv_timeout(std::time::Duration::from_millis(80));
        }
    }
}

pub(super) struct Explorer {
    pub id: usize,
    requested: PathBuf,
    project: Option<Project>,
    approval_page: usize,
    paths: Option<Arc<[String]>>,
    direct: bool,
    filtered: Vec<usize>,
    omitted: usize,
    path_query: String,
    content_query: String,
    pub content: bool,
    matches: Option<Matches>,
    pub selected: usize,
    worker: Option<Worker>,
    notice: Option<&'static str>,
}

impl Chat {
    pub fn browse_project(&mut self, requested: Option<PathBuf>) {
        if self.pending || self.library.is_some() {
            return;
        }
        let Some(requested) = requested else {
            self.error = Some("No source project.");
            return;
        };
        static NEXT_ID: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let mut explorer = Explorer {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            requested,
            project: None,
            approval_page: 0,
            paths: None,
            direct: false,
            filtered: Vec::new(),
            omitted: 0,
            path_query: String::new(),
            content_query: String::new(),
            content: false,
            matches: None,
            selected: 0,
            worker: None,
            notice: None,
        };
        explorer.refresh();
        self.select_reply(None);
        self.library = Some(Library::Project(Box::new(explorer)));
    }

    pub fn poll_project(&mut self) -> bool {
        let Some(Library::Project(browser)) = &mut self.library else {
            return false;
        };
        let Some(worker) = &browser.worker else {
            return false;
        };
        let outcome = match worker.receiver.try_recv() {
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => Err("File worker stopped. Refresh to retry."),
            Ok(_) if worker.cancel.load(Ordering::Relaxed) => Err("Cancelled."),
            Ok(result) => result,
        };
        browser.worker = None;
        match outcome {
            Err(error) => {
                if browser.matches.take().is_some() {
                    browser.selected = 0;
                }
                browser.notice = Some(error);
            }
            Ok(Completed::Inspected(project)) => browser.project = Some(project),
            Ok(Completed::Listed(listing)) => {
                browser.omitted = listing.omitted;
                browser.paths = Some(listing.paths);
                browser.filter();
            }
            Ok(Completed::Found(results)) => browser.matches = Some(results),
            Ok(Completed::Opened(target, original)) => {
                let Some(Library::Project(explorer)) = self.library.take() else {
                    return false;
                };
                self.library = Some(Library::Source(super::source::Viewer::from_project(
                    explorer, target, original,
                )));
            }
        }
        true
    }
}

impl Explorer {
    fn start(&mut self, task: impl FnOnce(&Budget) -> Outcome + Send + 'static) {
        if self.busy() {
            return;
        }
        let budget = Budget::new();
        let cancel = budget.cancel.clone();
        let (sender, receiver) = mpsc::channel();
        self.notice = None;
        if let Ok(handle) = std::thread::Builder::new()
            .name("project-files".into())
            .spawn(move || {
                static ACTIVE: std::sync::Mutex<()> = std::sync::Mutex::new(());
                let permit = match ACTIVE.try_lock() {
                    Ok(permit) => permit,
                    // The lock guards no persistent data, only a concurrency slot.
                    Err(std::sync::TryLockError::Poisoned(error)) => error.into_inner(),
                    Err(std::sync::TryLockError::WouldBlock) => {
                        let _ = sender.send(Err(BUSY));
                        return;
                    }
                };
                let outcome = budget
                    .check()
                    .and_then(|()| task(&budget))
                    .and_then(|value| budget.check().map(|()| value));
                drop(permit);
                let _ = sender.send(outcome);
            })
        {
            let listing_git =
                self.confirming() && self.project.as_ref().is_some_and(|project| project.git);
            self.worker = Some(Worker {
                cancel,
                receiver,
                listing_git,
                thread: handle.thread().clone(),
            });
        } else {
            self.notice = Some("Could not start file worker.");
        }
    }

    pub fn busy(&self) -> bool {
        self.worker.is_some()
    }
    pub fn confirming(&self) -> bool {
        !self.busy() && self.paths.is_none() && self.project.is_some()
    }
    pub fn needs_search(&self) -> bool {
        self.content && self.matches.is_none()
    }
    pub fn ready(&self) -> bool {
        !self.busy() && self.paths.is_some()
    }

    pub fn cancel(&mut self) {
        if let Some(worker) = &self.worker {
            worker.cancel.store(true, Ordering::Relaxed);
        }
    }

    pub fn refresh(&mut self) {
        if self.busy() {
            return;
        }
        self.direct = false;
        self.paths = None;
        self.project = None;
        self.approval_page = 0;
        self.matches = None;
        self.filtered.clear();
        self.selected = 0;
        self.content = false;
        let requested = self.requested.clone();
        self.start(move |_| Project::inspect(requested).map(Completed::Inspected));
    }

    fn pages(&self) -> usize {
        self.project.as_ref().map_or(1, |project| {
            project
                .root
                .to_string_lossy()
                .chars()
                .count()
                .div_ceil(ROOT_CHARS)
        })
    }

    pub fn approval_label(&self) -> &'static str {
        if self.approval_page + 1 < self.pages() {
            "Next page (F6)"
        } else {
            "List files (F6)"
        }
    }

    pub fn can_type_path(&self) -> bool {
        self.confirming()
            && self.approval_page + 1 == self.pages()
            && self.project.as_ref().is_some_and(|project| !project.git)
    }

    pub fn type_path(&mut self) {
        if self.can_type_path() {
            self.direct = true;
            self.paths = Some(Arc::default());
            self.filter();
        }
    }

    pub fn confirm(&mut self) {
        if !self.confirming() {
            return;
        }
        if self.approval_page + 1 < self.pages() {
            self.approval_page += 1;
            return;
        }
        if let Some(project) = self.project.clone() {
            self.start(move |budget| project_files::list(&project, budget).map(Completed::Listed));
        }
    }

    pub fn controls(&self) -> &'static str {
        if self.busy() {
            "F1 cancel    Esc close"
        } else if self.can_type_path() {
            "F6 list    F3 type path    Esc back"
        } else if self.confirming() {
            self.approval_label()
        } else if self.direct {
            "Enter open    F5 refresh    Esc back"
        } else if !self.ready() {
            "F5 refresh    Esc back"
        } else if self.needs_search() {
            "Enter search    F2 paths    F5 refresh"
        } else {
            "Up/Down select   Enter open   F2 mode   F5 refresh"
        }
    }

    pub fn header(&self) -> String {
        if let Some(worker) = &self.worker {
            return if worker.cancel.load(Ordering::Relaxed) {
                "Cancelling…"
            } else {
                "Reading project…"
            }
            .into();
        }
        let notice = self.notice.unwrap_or_default();
        let Some(project) = &self.project else {
            return notice.into();
        };
        let root = project.root.to_string_lossy();
        if self.confirming() {
            let part: String = root
                .chars()
                .skip(self.approval_page * ROOT_CHARS)
                .take(ROOT_CHARS)
                .collect();
            return format!(
                "Project files   /   Root {}/{}\n{part}\n\n{}\n\nTrusted local projects only. Search stays local.\nExcludes hidden, linked, sensitive and generated paths.\n{notice}",
                self.approval_page + 1,
                self.pages(),
                project.operation()
            );
        }
        if self.direct {
            return format!("Project   /   {root}\nType an exact relative source path.\n{notice}");
        }
        let count = self.count();
        let status = if !notice.is_empty() {
            notice
        } else if let Some(matches) = &self.matches {
            &matches.notice
        } else if self.content {
            "Enter a search query · literal, case sensitive"
        } else {
            "Type to filter paths · F2 searches content"
        };
        format!(
            "Project snapshot   /   {root}\n{status}\n{} of {count} · {} entries excluded at listing",
            if count == 0 { 0 } else { self.selected + 1 },
            self.omitted
        )
    }

    pub fn query(&self) -> &str {
        if self.content {
            &self.content_query
        } else {
            &self.path_query
        }
    }

    pub fn set_query(&mut self, text: String) {
        if !self.ready() {
            return;
        }
        if text.len() > QUERY_BYTES || text.chars().any(char::is_control) {
            self.notice = Some("Use one line up to 256 bytes.");
            return;
        }
        if self.content {
            self.content_query = text;
        } else {
            self.path_query = text;
        }
        self.filter();
    }

    pub fn can_toggle(&self) -> bool {
        self.ready() && !self.direct
    }

    pub fn toggle(&mut self) {
        if self.can_toggle() {
            self.content = !self.content;
            self.filter();
        }
    }

    fn filter(&mut self) {
        self.notice = None;
        self.selected = 0;
        self.matches = None;
        if let (false, Some(paths)) = (self.content, &self.paths) {
            self.filtered = paths
                .iter()
                .enumerate()
                .filter_map(|(index, path)| path.contains(&self.path_query).then_some(index))
                .collect();
            if let Some(position) = self
                .filtered
                .iter()
                .position(|index| paths[*index] == self.path_query)
            {
                self.selected = position;
            }
        }
    }

    fn count(&self) -> usize {
        if self.content {
            self.matches
                .as_ref()
                .map_or(0, |results| results.hits.len())
        } else {
            self.filtered.len()
        }
    }

    pub fn step(&mut self, down: bool, page: bool) {
        if !self.ready() {
            return;
        }
        let amount = if page { PAGE } else { 1 };
        self.selected = if down {
            self.selected
                .saturating_add(amount)
                .min(self.count().saturating_sub(1))
        } else {
            self.selected.saturating_sub(amount)
        };
    }

    fn target(&self, index: usize) -> Option<Reference> {
        if self.content {
            Some(self.matches.as_ref()?.hits.get(index)?.target.clone())
        } else {
            Some(Reference {
                path: self
                    .paths
                    .as_ref()?
                    .get(*self.filtered.get(index)?)?
                    .clone(),
                line: 1,
            })
        }
    }

    pub fn rows(&self) -> Vec<(usize, String)> {
        if !self.ready() {
            return Vec::new();
        }
        let first = self.selected / PAGE * PAGE;
        (first..(first + PAGE).min(self.count()))
            .filter_map(|index| {
                let target = self.target(index)?;
                let label = if self.content {
                    let clipped = if self.matches.as_ref()?.hits.get(index)?.clipped {
                        " (clipped line)"
                    } else {
                        ""
                    };
                    format!("{target}{clipped}")
                } else {
                    target.path
                };
                Some((index, label))
            })
            .collect()
    }

    pub fn prompt(&self, include_query: bool) -> String {
        if !self.ready() {
            return String::new();
        }
        if self.content {
            format!(
                "Path: {}\nText: {}",
                self.path_query,
                if include_query {
                    &self.content_query
                } else {
                    ""
                }
            )
        } else {
            format!(
                "Path: {}",
                if include_query { &self.path_query } else { "" }
            )
        }
    }

    pub fn activate(&mut self) {
        if !self.ready() {
            return;
        }
        let Some(project) = self.project.clone() else {
            return;
        };
        let query = self.content_query.clone();
        if self.content && self.matches.is_none() {
            if query.trim().is_empty() {
                self.notice = Some("Enter a search query.");
                return;
            }
            let Some(paths) = self.paths.clone() else {
                return;
            };
            let filter = self.path_query.clone();
            self.start(move |budget| {
                project_files::search(&project, &paths, &filter, &query, budget)
                    .map(Completed::Found)
            });
        } else if let Some(target) = if self.direct {
            super::markdown::project_reference(&self.path_query, 1)
        } else {
            self.target(self.selected)
        } {
            let hit = self
                .matches
                .as_ref()
                .and_then(|results| results.hits.get(self.selected))
                .cloned();
            self.start(move |_| {
                project_files::open(&project, &target, hit.as_ref(), &query)
                    .map(|original| Completed::Opened(target, original))
            });
        } else {
            self.notice = Some(if self.content {
                "No matching lines. Change the text or path filter."
            } else if self.direct {
                "Use a relative source path such as src/main.rs."
            } else {
                "No matching files in this snapshot. F5 refreshes."
            });
        }
    }
}
