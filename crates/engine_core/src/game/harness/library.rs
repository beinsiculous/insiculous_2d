//! Mirrored in the engine and MIDI Evil. Search and snapshot controls never edit a draft.
use super::{
    bridge::Chat,
    snapshot::{self, Action, Outcome, Scope},
};
use std::sync::mpsc::Receiver;

pub(super) enum Library {
    Changes(Box<super::changes::Changes>),
    Manifest(String),
    Project(Box<super::explorer::Explorer>),
    Tests(super::test_runner::Tests),
    Review(Box<super::proposal::Workflow>),
    Source(super::source::Viewer),
    Find(String),
    History {
        scope: Scope,
        confirm: Option<Action>,
        notice: &'static str,
        worker: Option<Receiver<Outcome>>,
    },
}

impl Library {
    pub fn snapshots(scope: Scope) -> Self {
        Self::History {
            scope,
            confirm: None,
            notice: "",
            worker: None,
        }
    }

    pub fn instructions(&self) -> String {
        match self {
            Self::Changes(changes) => changes.display.clone(),
            Self::Manifest(text) => text.clone(),
            Self::Project(browser) => browser.header(),
            Self::Tests(tests) => tests.instructions(),
            Self::Review(review) => review.instructions(),
            Self::Source(viewer) => format!("{}\n\n{}", viewer.title(), viewer.body()),
            Self::Find(query) => format!("Find in questions and answers\n{query}"),
            Self::History {
                scope,
                confirm,
                notice,
                worker,
            } => {
                let project = scope.project.as_ref().map_or_else(
                    || "Shared unsaved songs".to_owned(),
                    |path| {
                        let label = path.display().to_string().replace(['\r', '\n'], " ");
                        let count = label.chars().count();
                        if count > 96 {
                            format!(
                                "{}…{}",
                                label.chars().take(32).collect::<String>(),
                                label.chars().skip(count - 60).collect::<String>()
                            )
                        } else {
                            label
                        }
                    },
                );
                let prompt = if worker.is_some() {
                    "Working…"
                } else {
                    match confirm {
                        Some(Action::Save) => "Save here and replace any previous snapshot?",
                        Some(Action::Restore) => {
                            "Restore into chat? Your next send includes these turns."
                        }
                        Some(Action::Delete) => "Delete this saved snapshot?",
                        None => notice,
                    }
                };
                format!(
                    "Local snapshot  /  {project}\n\nManual save only. Up to four completed exchanges in plaintext. Replies may quote attachments. Reset leaves saved text on disk.\n\n{prompt}"
                )
            }
        }
    }

    pub fn controls(&self) -> &'static [&'static str] {
        match self {
            Self::Changes(changes) => changes.controls(),
            Self::Manifest(_) => &["F1 Next preview", "F2 Remove shown"],
            Self::Project(_) => &[],
            Self::Tests(tests) if tests.confirming() || tests.operation.choosing => {
                tests.controls()
            }
            Self::Tests(tests) if tests.busy() => &["F1 Cancel operation"],
            Self::Tests(tests)
                if tests
                    .result
                    .as_ref()
                    .is_some_and(|result| result.available()) =>
            {
                &["F4 next location   Enter open   Esc back"]
            }
            Self::Tests(_) => &["Esc back"],
            Self::Review(review) => review.controls(),
            Self::Find(_) | Self::Source(_) => &[],
            Self::History {
                worker: Some(_), ..
            } => &[],
            Self::History {
                confirm: Some(_), ..
            } => &["F6 Confirm"],
            _ => &["F1 Save", "F2 Restore", "F3 Delete"],
        }
    }

    pub fn confirming(&self) -> bool {
        if let Self::Changes(changes) = self {
            return !changes.busy();
        }
        if let Self::Project(browser) = self {
            return browser.confirming();
        }
        if let Self::Tests(tests) = self {
            return tests.confirming();
        }
        if let Self::Review(review) = self {
            return !review.controls().is_empty();
        }
        matches!(
            self,
            Self::History {
                confirm: Some(_),
                worker: None,
                ..
            }
        )
    }

    pub fn busy(&self) -> bool {
        if let Self::Changes(changes) = self {
            return changes.busy();
        }
        if let Self::Project(browser) = self {
            return browser.busy();
        }
        if let Self::Tests(tests) = self {
            return tests.busy();
        }
        if let Self::Review(review) = self {
            return review.busy();
        }
        if let Self::Source(viewer) = self {
            return viewer.busy();
        }
        matches!(
            self,
            Self::History {
                worker: Some(_),
                ..
            }
        )
    }
}

impl Chat {
    pub fn review_undo(&mut self) {
        if !self.undo.is_empty() {
            self.library = Some(Library::Review(Box::new(super::proposal::Workflow::undo(
                &self.undo, 0,
            ))));
        } else {
            self.error = Some("No source edit to undo in this chat.");
        }
    }
    pub fn saving_source(&self) -> bool {
        if let Some(Library::Changes(changes)) = &self.library {
            return changes.writing();
        }
        matches!(&self.library,Some(Library::Review(review)) if review.saving())
    }
    pub fn matches(&self) -> Vec<(usize, String)> {
        let Some(Library::Find(query)) = &self.library else {
            return vec![];
        };
        let query = query.to_lowercase();
        self.questions
            .iter()
            .enumerate()
            .rev()
            .filter_map(|(index, question)| {
                let answer = self.answer(index)?;
                for (role, text) in [("You", question.as_str()), ("Assistant", answer)] {
                    let lower = text.to_lowercase();
                    if let Some(offset) = lower.find(&query) {
                        // Case conversion can expand one character into several.
                        let mut remaining = offset;
                        let start = text
                            .chars()
                            .take_while(|letter| {
                                let bytes = letter.to_lowercase().map(char::len_utf8).sum();
                                if let Some(rest) = remaining.checked_sub(bytes) {
                                    remaining = rest;
                                    true
                                } else {
                                    false
                                }
                            })
                            .count()
                            .saturating_sub(24);
                        let excerpt: String = text
                            .chars()
                            .skip(start)
                            .take(96)
                            .map(|character| {
                                if character.is_control() {
                                    ' '
                                } else {
                                    character
                                }
                            })
                            .collect();
                        return Some((index, format!("Reply {} · {role}\n{excerpt}", index + 1)));
                    }
                }
                None
            })
            .collect()
    }

    pub fn open_diagnostic(&mut self) {
        let Some(Library::Tests(tests)) = &mut self.library else {
            return;
        };
        let Some((root, target)) = tests.target() else {
            return;
        };
        let Some(Library::Tests(tests)) = self.library.take() else {
            return;
        };
        self.show_targets(Some(root), vec![target], Some(0), 0, Some(Box::new(tests)));
    }

    pub fn library_action(&mut self, number: usize) {
        if matches!(self.library, Some(Library::Manifest(_))) {
            match number {
                1 => self.next_item(),
                2 => self.remove_item(),
                _ => return,
            }
            self.library = None;
            return;
        }
        if let Some(Library::Tests(tests)) = &mut self.library {
            if let Some(result) = &mut tests.result {
                if number == 4 {
                    result.next_location();
                    tests.remember_selection(
                        tests.saved_slot(&mut self.retained, &mut self.verification),
                    );
                } else if number == 2 {
                    let Some(attachment) = result.attachment() else {
                        return;
                    };
                    if let Err(error) = self.add_item(attachment) {
                        self.error = Some(error);
                    }
                    self.library = None;
                }
                return;
            }
            if self.attachment.is_none() {
                let slot = tests.saved_slot(&mut self.retained, &mut self.verification);
                tests.preview_action(number, slot);
            }
            return;
        }
        if let Some(Library::Review(review)) = &mut self.library {
            if number == 1 {
                if let Some((items, request)) = review.revision() {
                    let mut staged = Chat::default();
                    staged.project = self.project.clone();
                    staged.claude = self.claude;
                    for item in items {
                        if let Err(error) = staged.add_item(item) {
                            self.error = Some(error);
                            return;
                        }
                    }
                    self.clear_items();
                    self.attachment = staged.attachment;
                    self.context = staged.context;
                    self.library = None;
                    self.draft = request;
                    self.error = Some("Revise the question, then review again.");
                }
            } else {
                review.action(number, &self.undo);
            }
            return;
        }
        if matches!(self.library, Some(Library::Find(_))) {
            if let Some((index, _)) = self.matches().get(number.saturating_sub(1)) {
                self.select_reply(Some(*index));
                self.library = None;
            }
            return;
        }
        let history = self.history();
        let Some(Library::History {
            scope,
            confirm,
            notice,
            worker: slot,
        }) = &mut self.library
        else {
            return;
        };
        if slot.is_some() {
            return;
        }
        if confirm.is_none() {
            *confirm = match number {
                1 if history.is_empty() => {
                    *notice = "No completed exchanges to save.";
                    None
                }
                1 => Some(Action::Save),
                2 if !self.transcript.is_empty() => {
                    *notice = "Restore needs an empty chat. Reset clears the draft too.";
                    None
                }
                2 => Some(Action::Restore),
                3 => Some(Action::Delete),
                _ => None,
            };
        } else if number == 6 {
            let Some(action) = *confirm else { return };
            let Some(permit) = snapshot::Permit::acquire() else {
                *notice = "Snapshot busy. Try again.";
                *confirm = None;
                return;
            };
            let scope = scope.clone();
            let claude = self.claude;
            let (sender, receiver) = std::sync::mpsc::channel();
            if std::thread::Builder::new()
                .spawn(move || {
                    let result = snapshot::run(scope, claude, action, history);
                    drop(permit);
                    let _ = sender.send(result);
                })
                .is_ok()
            {
                *slot = Some(receiver);
            } else {
                *notice = "Could not start snapshot worker.";
                *confirm = None;
            }
        }
    }

    pub fn poll_library(&mut self) -> bool {
        if let Some(Library::Changes(changes)) = &mut self.library {
            return changes.poll(&mut self.git_selection);
        }
        if matches!(self.library, Some(Library::Project(_))) {
            return self.poll_project();
        }
        if let Some(Library::Tests(tests)) = &mut self.library {
            let changed = tests.poll();
            if changed {
                tests.save_completion(tests.saved_slot(&mut self.retained, &mut self.verification));
            }
            return changed;
        }
        if let Some(Library::Review(review)) = &mut self.library {
            return review.poll(&mut self.undo);
        }
        if let Some(Library::Source(viewer)) = &mut self.library {
            return viewer.poll();
        }
        let Some(Library::History {
            worker,
            confirm,
            notice,
            ..
        }) = &mut self.library
        else {
            return false;
        };
        let Some(receiver) = worker else { return false };
        use std::sync::mpsc::TryRecvError;
        let result = match receiver.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => Err("Snapshot worker stopped."),
        };
        *worker = None;
        let mut restored = None;
        *notice = match (confirm.take(), result) {
            (_, Err(error)) => error,
            (Some(Action::Save), _) => "Snapshot saved.",
            (Some(Action::Delete), _) => "Snapshot deleted.",
            (Some(Action::Restore), Ok(turns)) if self.transcript.is_empty() => {
                restored = Some(turns);
                "Restored. Next send includes these turns."
            }
            _ => "Restore cancelled.",
        };
        if let Some(turns) = restored {
            for (question, answer) in turns {
                self.record(question, &answer)
            }
            self.error = None;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn excerpt_tracks_original_text_after_expanding_lowercase() {
        let mut chat = Chat::default();
        chat.record("İ".repeat(80) + "needle", "answer");
        chat.library = Some(Library::Find("needle".into()));
        assert!(chat.matches()[0].1.ends_with("needle"));
    }

    #[test]
    fn find_searches_completed_pairs_only_and_opens_the_original_answer() {
        let mut chat = Chat::default();
        chat.record("Éclair".into(), "first");
        chat.record("second".into(), "ÉCLAIR");
        chat.draft = "private".into();
        chat.library = Some(Library::Find("private".into()));
        assert!(chat.matches().is_empty());
        chat.library = Some(Library::Find("éclair".into()));
        assert_eq!(chat.matches().len(), 2);
        chat.library_action(2);
        assert_eq!(chat.reading, Some(0));
        assert_eq!(chat.draft, "private");
        assert!(chat.library.is_none());
    }
    #[test]
    fn restore_preserves_draft_and_cannot_replace_active_turns() {
        let mut chat = Chat::default();
        chat.draft = "private".into();
        let (sender, receiver) = std::sync::mpsc::channel();
        chat.library = Some(Library::History {
            scope: Scope {
                app: "test",
                project: None,
            },
            worker: Some(receiver),
            notice: "",
            confirm: Some(Action::Restore),
        });
        sender.send(Ok(vec![("q".into(), "a".into())])).unwrap();
        assert!(chat.poll_library());
        assert_eq!(chat.draft, "private");
        assert_eq!(
            chat.history(),
            [serde_json::json!({"question":"q","answer":"a"})]
        );
        chat.library_action(2);
        assert!(matches!(
            chat.library,
            Some(Library::History { confirm: None, .. })
        ));
    }
}
