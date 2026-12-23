//! Bind each replacement before grouping. A confirmation writes exactly one file.
use super::{
    replacements::{self, Change},
    Attachment, Review, Undo, FAILED, PAGE,
};

#[derive(Default)]
pub(in super::super) struct Workflow {
    pub return_source: Option<Box<super::super::source::Viewer>>,
    request: String,
    items: Vec<Attachment>,
    changes: Vec<Change>,
    selecting: usize,
    page: usize,
    file: Option<Review>,

    saved: Vec<String>,
    undo_index: Option<usize>,
    undo_count: usize,
    notice: Option<&'static str>,
    written: bool,
}

impl Workflow {
    pub fn single(mut review: Review, items: Vec<Attachment>, request: String) -> Self {
        review.verify();
        Self {
            file: Some(review),
            items,
            request,
            ..Self::default()
        }
    }

    pub fn propose(
        items: Vec<Attachment>,
        reply: &str,
        request: String,
    ) -> Result<Self, &'static str> {
        let mut targets = items
            .iter()
            .map(|item| item.target().cloned().ok_or(super::INVALID))
            .collect::<Result<Vec<_>, _>>()?;
        if targets.len() == 1 {
            return Ok(Self::single(
                targets.remove(0).review(reply)?,
                items,
                request,
            ));
        }
        Ok(Self {
            items,
            request,
            changes: replacements::parse(targets, reply)?,
            ..Self::default()
        })
    }
    pub fn undo(entries: &[Undo], index: usize) -> Self {
        Self {
            file: Some(entries[index].review()),
            undo_index: Some(index),
            undo_count: entries.len(),
            ..Self::default()
        }
    }
    pub fn busy(&self) -> bool {
        self.file.as_ref().is_some_and(Review::busy)
    }
    pub fn saving(&self) -> bool {
        self.file.as_ref().is_some_and(Review::saving)
    }
    pub fn controls(&self) -> &'static [&'static str] {
        if self.busy() {
            return &[];
        }
        if let Some(file) = &self.file {
            if self.undo_index.is_some() {
                if self.written {
                    return &[];
                }
                if self.undo_count == 1 {
                    return if file.result.is_some() && file.result != Some(FAILED) {
                        &[]
                    } else if file.confirming_write() {
                        &["F6 Restore", "F4 Back"]
                    } else if file.page == 0 {
                        &["F3 Next"]
                    } else {
                        &["F3 Next", "F4 Back"]
                    };
                }
                if file.result.is_some() && file.result != Some(FAILED) {
                    return &["F2 Next file"];
                }
                return if file.page == 0 {
                    &["F3 Next", "F2 Next file"]
                } else if file.confirming_write() {
                    &["F6 Restore", "F4 Back", "F2 Next file"]
                } else {
                    &["F3 Next", "F4 Back", "F2 Next file"]
                };
            }
            if self.items.is_empty() && self.changes.is_empty() {
                return if self.written || file.result.is_some() && file.result != Some(FAILED) {
                    &[]
                } else if file.confirming_write() {
                    &["F6 Apply file", "F4 Back"]
                } else if file.page == 0 {
                    &["F3 Next"]
                } else {
                    &["F3 Next", "F4 Back"]
                };
            }
            if self.written {
                return if self.changes.iter().any(|change| change.included) {
                    &["F3 Next file", "F1 Revise remaining"]
                } else if !self.items.is_empty() {
                    &["F1 Revise remaining"]
                } else {
                    &[]
                };
            }
            if file.result.is_some() && file.result != Some(FAILED) {
                return &["F1 Revise", "F2 Skip file"];
            }
            if file.confirming_write() {
                return &["F6 Apply file", "F4 Back", "F1 Revise", "F2 Skip file"];
            }
            if file.page == 0 && self.changes.is_empty() {
                return &["F3 Next", "F1 Revise", "F2 Skip file"];
            }
            return &["F3 Next", "F4 Back", "F1 Revise", "F2 Skip file"];
        }
        if let Some(change) = self.changes.get(self.selecting) {
            let back = self.page > 0 || self.selecting > 0;
            if change.unchanged() {
                if back {
                    return &["F3 Continue", "F4 Back", "F1 Revise"];
                }
                return &["F3 Continue", "F1 Revise"];
            }
            if (self.page + 1) * PAGE < change.rows().len() {
                if !back {
                    return &["F3 Next", "F1 Revise"];
                }
                return &["F3 Next", "F4 Back", "F1 Revise"];
            }
            if !back {
                return &["F2 Include", "F3 Omit", "F1 Revise"];
            }
            return &["F2 Include", "F3 Omit", "F4 Back", "F1 Revise"];
        }
        if self.items.is_empty() {
            &[]
        } else if self.changes.is_empty() {
            &["F1 Revise"]
        } else {
            &["F1 Revise", "F4 Reselect"]
        }
    }
    pub fn instructions(&self) -> String {
        let mut text = if let Some(file) = &self.file {
            let mut instructions = file.instructions();
            if self.items.is_empty()
                && self.changes.is_empty()
                && self.undo_index.is_none()
                && !self.written
            {
                instructions.push_str("\nEsc returns to source without saving.");
            }
            instructions
        } else if let Some(change) = self.changes.get(self.selecting) {
            let rows = change.rows();
            let start = self.page * PAGE;
            let detail = if change.unchanged() {
                "Unchanged. No write.".to_owned()
            } else {
                rows[start..rows.len().min(start + PAGE)].join("\n")
            };
            format!(
                "Edit {} of {}   Page {}/{}   - old  + new\n{}\n{detail}",
                self.selecting + 1,
                self.changes.len(),
                self.page + 1,
                if change.unchanged() {
                    1
                } else {
                    rows.len().div_ceil(PAGE)
                },
                change.target.location()
            )
        } else {
            self.notice.unwrap_or("No more files selected.").to_owned()
        };
        if let Some(index) = self.undo_index.filter(|_| !self.written) {
            text.push_str(&format!(
                "\nUndo entry {} of {}",
                index + 1,
                self.undo_count
            ));
        } else if !self.saved.is_empty() {
            text.push_str(&format!("\nSaved · {}", self.saved.join(", ")));
        }
        if !self.items.is_empty() {
            text.push_str("\nEsc discards unsaved proposals. History keeps replies.");
        }
        text
    }
    fn next_file(&mut self) {
        self.file = None;
        self.written = false;
        let Some(first) = self.changes.iter().find(|change| change.included) else {
            return;
        };
        let selected: Vec<_> = self
            .changes
            .iter()
            .filter(|other| {
                other.included && other.target.original.path == first.target.original.path
            })
            .collect();
        let count = selected.len();
        let composed = match replacements::compose(selected) {
            Ok(file) => file,
            Err(error) => {
                self.notice = Some(error);
                return;
            }
        };

        let mut file = Review::new(
            first.target.clone(),
            composed.output,
            composed.forward,
            Some(composed.reverse),
        );
        file.count = count;
        file.verify();
        self.file = Some(file);
    }
    pub fn revision(&self) -> Option<(Vec<Attachment>, String)> {
        (!self.busy() && self.controls().iter().any(|label| label.starts_with("F1 ")))
            .then(|| (self.items.clone(), self.request.clone()))
    }
    pub fn action(&mut self, number: usize, undo: &[Undo]) {
        if !self
            .controls()
            .iter()
            .any(|label| label.starts_with(&format!("F{number} ")))
        {
            return;
        }
        if let Some(file) = &mut self.file {
            if number == 2 {
                if let Some(index) = self.undo_index {
                    *self = Self::undo(undo, (index + 1) % undo.len());
                } else {
                    for change in &mut self.changes {
                        if change.target.original.path == file.excerpt.original.path {
                            change.included = false;
                        }
                    }
                    self.next_file();
                }
            } else if self.written {
                self.next_file();
            } else if number == 4 {
                if file.page == 0 && !self.changes.is_empty() {
                    self.file = None;
                    self.selecting = self.changes.len() - 1;
                    self.page = 0;
                } else {
                    file.result = None;
                    file.page = file.page.saturating_sub(1);
                }
            } else {
                file.action(number);
            }
            return;
        }
        if number == 4 {
            if self.page > 0 {
                self.page -= 1;
            } else {
                self.selecting = self.selecting.saturating_sub(1);
            }
            return;
        }
        let Some(change) = self.changes.get_mut(self.selecting) else {
            return;
        };
        if !change.unchanged() && (self.page + 1) * PAGE < change.rows().len() {
            self.page += 1;
            return;
        }
        change.included = number == 2;
        self.page = 0;
        self.selecting += 1;
        if self.selecting == self.changes.len() {
            self.next_file();
        }
    }
    pub fn poll(&mut self, undo: &mut Vec<Undo>) -> bool {
        let Some(file) = &mut self.file else {
            return false;
        };
        let mut entry = None;
        if !file.poll(&mut entry) {
            return false;
        }
        if !file.saved {
            return true;
        }
        self.return_source = None;
        self.written = true;
        let path = &file.excerpt.original.path;
        undo.retain(|old| old.excerpt.original.path != *path);
        if let Some(entry) = entry {
            undo.insert(0, *entry);
            undo.truncate(4);
        }
        if self.undo_index.is_none() {
            self.saved.push(file.excerpt.target.path.clone());
            self.items.retain(|item| {
                item.target()
                    .is_some_and(|target| target.original.path != *path)
            });
            self.changes
                .retain(|change| change.target.original.path != *path);
            self.selecting = self.changes.len();
        }
        true
    }
}
