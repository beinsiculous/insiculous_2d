//! One frozen item per kind. The active preview stays in Chat::attachment.
use super::{
    bridge::{Attachment, Chat, Selection},
    library::Library,
    retained::directory_identity,
};
use std::path::{Path, PathBuf};

#[derive(Clone, PartialEq)]
pub(super) struct Origin {
    root: PathBuf,
    directory: (u64, u64),
    claude: bool,
}

impl Origin {
    pub fn current(&self) -> bool {
        directory_identity(&self.root) == Some(self.directory)
    }
}

#[derive(Default)]
pub(super) struct Context {
    pub others: Vec<Attachment>,
    pub origin: Option<Origin>,
    reviewed: u8,
    layout: Option<[u32; 3]>,
    through: f32,
    complete: bool,
    pub revision: u64,
}

impl Context {
    pub fn invalidate(&mut self) {
        self.reviewed = 0;
        self.reset_position();
    }
    fn reset_position(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.through = 0.;
        self.complete = false;
    }
    pub fn resize(&mut self, width: f32, height: f32, scale: f32) {
        let layout = [width.to_bits(), height.to_bits(), scale.to_bits()];
        if self.layout != Some(layout) {
            self.layout = Some(layout);
            self.invalidate();
        }
    }
    pub fn complete(&self) -> bool {
        self.complete
    }
    // A jump to the last page cannot stand in for inspecting intermediate text.
    pub fn show_range(&mut self, start: f32, end: f32, total: f32) {
        if start <= self.through + 0.5 && end > start {
            self.through = self.through.max(end);
            self.complete = self.through + 0.5 >= total;
        }
    }
}

impl Attachment {
    pub fn preview_text(&self) -> std::borrow::Cow<'_, str> {
        if !self.summary.chars().any(hidden) {
            return (&self.summary).into();
        }
        let mut shown = String::from("Invisible characters escaped (original sent)\n");
        for letter in self.summary.chars() {
            if hidden(letter) {
                shown.extend(letter.escape_unicode());
            } else if letter == '\\' {
                shown.push_str("\\\\");
            } else {
                shown.push(letter);
            }
        }
        shown.into()
    }
    fn kind(&self) -> u8 {
        match &self.selection {
            Some(Selection::Source(target)) if target.propose => 8 << target.slot,
            Some(Selection::Source(_)) => 1,
            Some(Selection::Diagnostics(_)) => 2,
            None => 4,
        }
    }
    pub fn label(&self) -> &'static str {
        match &self.selection {
            Some(Selection::Source(source)) if source.propose => "Edit",
            Some(Selection::Source(_)) => "Source",
            Some(Selection::Diagnostics(_)) => "Diagnostics",
            None if self.png_hex.is_some() => "Window",
            None => "State",
        }
    }
    pub fn size(&self) -> String {
        let limit = if self.selection.is_some() { 4096 } else { 1024 };
        let mut size = format!("{}/{} B", self.summary.len(), limit);
        if let Some(image) = &self.png_hex {
            size.push_str(&format!(" + PNG {}/4194304 B", image.len() / 2));
        }
        size
    }
    pub fn target(&self) -> Option<&super::proposal::Excerpt> {
        match &self.selection {
            Some(Selection::Source(target)) if target.propose => Some(target),
            _ => None,
        }
    }
    fn editing(&self) -> bool {
        matches!(&self.selection,Some(Selection::Source(source)) if source.propose)
    }
}

pub(super) fn hidden(character: char) -> bool {
    (character.is_control() && !matches!(character, '\n' | '\t'))
        || matches!(character,'\u{ad}'|'\u{61c}'|'\u{200b}'..='\u{200f}'|'\u{2028}'..='\u{202e}'|'\u{2060}'..='\u{206f}'|'\u{feff}')
}

impl Chat {
    pub fn origin(&self) -> Option<Origin> {
        let root = self
            .project
            .as_deref()
            .unwrap_or(Path::new("."))
            .canonicalize()
            .ok()?;
        Some(Origin {
            directory: directory_identity(&root)?,
            root,
            claude: self.claude,
        })
    }

    pub fn items(&self) -> impl Iterator<Item = &Attachment> {
        self.attachment.iter().chain(self.context.others.iter())
    }
    pub fn request_items(&self) -> Vec<Attachment> {
        let mut items: Vec<_> = self.items().cloned().collect();
        if self.editing() {
            items.sort_by_key(|item| item.target().map(|source| source.slot));
        }
        items
    }
    pub fn combined(&self) -> bool {
        !self.context.others.is_empty()
    }
    pub fn has_state(&self) -> bool {
        self.items().any(|item| item.selection.is_none())
    }
    pub fn editing(&self) -> bool {
        self.attachment.as_ref().is_some_and(Attachment::editing)
    }
    pub fn names(&self) -> String {
        if self.editing() {
            return format!("{} edit targets", self.items().count());
        }
        self.items()
            .map(Attachment::label)
            .collect::<Vec<_>>()
            .join(" + ")
    }
    pub fn approved(&self) -> bool {
        !self.combined()
            || self
                .items()
                .all(|item| self.context.reviewed & item.kind() != 0)
    }
    pub fn active_reviewed(&self) -> bool {
        self.attachment
            .as_ref()
            .is_some_and(|item| self.context.reviewed & item.kind() != 0)
    }
    pub fn add_item(&mut self, mut item: Attachment) -> Result<(), &'static str> {
        if self.pending {
            return Err("Wait for the current reply.");
        }
        if item.selection.is_none()
            && (item.summary.is_empty() || !item.summary.is_ascii() || item.summary.len() > 1024)
        {
            return Err("Application preview must fit 1024 ASCII bytes. Nothing added.");
        }
        if self.attachment.is_some() && self.editing() != item.editing() {
            return Err("Edits require a separate request. Remove other items first.");
        }
        if item.editing() {
            let Some(Selection::Source(target)) = &mut item.selection else {
                unreachable!()
            };
            let mut taken = 0u8;
            for previous in self.items().filter_map(Attachment::target) {
                target.compatible(previous)?;
                taken |= 1 << previous.slot;
            }
            target.slot = (0..4)
                .find(|slot| taken & (1 << slot) == 0)
                .ok_or("At most four edit targets.")?;
        }
        if self.items().any(|old| old.kind() == item.kind()) {
            return Err("Already staged. Remove that item before replacing it.");
        }
        if item
            .summary
            .chars()
            .any(|letter| letter.is_control() && !matches!(letter, '\t' | '\n'))
        {
            return Err("Selection contains invisible controls. Choose different lines.");
        }
        if self.claude && item.png_hex.is_some() {
            return Err("Claude accepts text only.");
        }
        let origin = self.origin().ok_or("Project unavailable. Nothing added.")?;
        if self
            .context
            .origin
            .as_ref()
            .is_some_and(|previous| *previous != origin)
        {
            return Err("Project changed. Remove stale items first.");
        }
        if let Some(previous) = self.attachment.replace(item) {
            self.context.others.push(previous);
        }
        self.context.origin = Some(origin);
        self.context.invalidate();
        self.error = None;
        Ok(())
    }
    pub fn next_item(&mut self) {
        if self.pending || !self.combined() {
            return;
        }
        if let Some(active) = self.attachment.take() {
            self.context.others.push(active);
            self.attachment = Some(self.context.others.remove(0));
            self.context.reset_position();
            self.error = None;
        }
    }
    pub fn review_item(&mut self) {
        if self.pending || !self.combined() {
            return;
        }
        if !self.context.complete {
            self.error = Some("Review every page of this item first.");
            return;
        }
        if let Some(active) = &self.attachment {
            self.context.reviewed |= active.kind();
            self.error = None;
            if !self.approved() {
                self.next_item();
            }
        }
    }
    pub fn remove_item(&mut self) {
        if self.pending {
            return;
        }
        self.attachment = self.context.others.pop();
        self.context.invalidate();
        if self.attachment.is_none() {
            self.context.origin = None;
        }
        self.error = None;
    }
    pub fn clear_items(&mut self) {
        self.attachment = None;
        self.context.others.clear();
        self.context.origin = None;
        self.context.invalidate();
    }
    pub fn validate_send(&self) -> Result<(), &'static str> {
        if self.library.is_some() {
            return Err("Return to chat before sending.");
        }
        if self.attachment.is_none() {
            return Ok(());
        }
        if !self.approved() {
            return Err("Review each attachment with F2 before sending.");
        }
        if !self.context.complete() {
            return Err("Review the full preview before sending.");
        }
        if self.context.origin.is_none() || self.origin() != self.context.origin {
            return Err("Project changed. Nothing sent. Remove stale attachments.");
        }
        Ok(())
    }
    pub fn manifest(&mut self, draft_bytes: usize) {
        if self.pending || self.library.is_some() {
            return;
        }
        let provider = if self.claude {
            "Claude · no tools or project files"
        } else {
            "Codex · read-only project access"
        };
        let mut details = format!(
            "Next request   /   {provider}\nDraft {draft_bytes}/8192 B · History {}/4 exchanges\nReplies can quote earlier attachments.\n\nOne turn only · frozen previews discarded on close\n",
            self.questions.len()
        );
        let active = self.attachment.as_ref().map(Attachment::kind);
        for (index, item) in self.request_items().iter().enumerate() {
            let marker = if Some(item.kind()) == active {
                ">"
            } else {
                " "
            };
            let reviewed = if self.context.reviewed & item.kind() != 0 {
                " · reviewed"
            } else {
                ""
            };
            details.push_str(&format!(
                "{marker} {}. {}  {}{reviewed}\n",
                index + 1,
                item.label(),
                item.size()
            ));
            if item.kind() == 1 || item.editing() {
                details.push_str(item.summary.lines().next().unwrap_or_default());
                details.push('\n');
            }
        }
        if self.attachment.is_none() {
            details.push_str("Nothing attached.\n");
        }
        details.push_str("\nAdd source with Ctrl+P or Ctrl+L.\nCtrl+T reopens results while staging. Otherwise use F3 there.\nF2 in each viewer stages the selected lines.\nFor combined items use F2 in chat to review each.\nF3 stages up to four edit targets separately.");
        if cfg!(target_os = "macos") {
            details = details.replace("Ctrl+", "Cmd+");
        }
        self.library = Some(Library::Manifest(details));
    }
}
