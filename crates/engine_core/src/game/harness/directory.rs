//! A static directory of local views. Never dispatch an approval or a send from here.
use super::{bridge::Chat, library::Library, snapshot::Scope};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Tool {
    Project,
    Files,
    Context,
    Verification,
    Git,
    Undo,
    Find,
    History,
    Sessions,
    State,
    Window,
    Scene,
}

use Tool::*;
const TOOLS: [Tool; 12] = [
    Project,
    Files,
    Context,
    Verification,
    Git,
    Undo,
    Find,
    History,
    Sessions,
    State,
    Window,
    Scene,
];
pub(super) struct Directory {
    pub index: usize,
    pub entries: &'static [Tool],
    pub root: Option<PathBuf>,
    claude: bool,
}
impl Directory {
    pub fn new(chat: &Chat, root: Option<PathBuf>, engine: bool) -> Self {
        Self {
            index: 0,
            entries: &TOOLS[..if engine { 12 } else { 10 }],
            root,
            claude: chat.claude,
        }
    }
    pub fn current(&self, chat: &Chat, root: &Option<PathBuf>) -> bool {
        self.root == *root && self.claude == chat.claude && !chat.pending && chat.library.is_none()
    }
    pub fn selected(&self) -> Tool {
        self.entries[self.index]
    }
    pub fn step(&mut self, delta: isize) {
        self.index = self
            .index
            .saturating_add_signed(delta)
            .min(self.entries.len() - 1);
    }
    pub fn rows(&self, count: usize) -> std::ops::Range<usize> {
        let count = count.min(self.entries.len());
        let start = self
            .index
            .saturating_sub(count / 2)
            .min(self.entries.len() - count);
        start..start + count
    }
    pub fn heading(&self, chat: &Chat) -> String {
        let access = if chat.claude {
            "text only"
        } else {
            "project read access"
        };
        format!(
            "{}  /  {access}  /  {} attached",
            chat.assistant(),
            chat.items().count()
        )
    }
    pub fn source(&self) -> String {
        self.root
            .as_deref()
            .map(super::continuity::visible_path)
            .unwrap_or_else(|| "unavailable".into())
    }
}
impl Tool {
    pub fn label(self, engine: bool) -> String {
        let (label, key) = match self {
            Project => ("Search project", "P"),
            Files => ("Reply sources", "L"),
            Context => ("Review attachments", "I"),
            Verification => ("Build, check and test", "T"),
            Git => ("Git changes", "G"),
            Undo => ("Review source undo", "U"),
            Find => ("Search chat", "F"),
            History => ("Local checkpoints", "J"),
            Sessions => return "Sessions and handoff    F5".into(),
            State => {
                return if engine {
                    "Preview state    F7"
                } else {
                    "Preview song    F10"
                }
                .into();
            }
            Window => return "Preview window    F10".into(),
            Scene => return "Scene tools    F4".into(),
        };
        let modifier = if cfg!(target_os = "macos") {
            "Cmd"
        } else {
            "Ctrl"
        };
        format!("{label}    {modifier}+{key}")
    }
    pub fn blocked(self, chat: &Chat) -> Option<&'static str> {
        if chat.pending || chat.library.is_some() {
            return Some("Finish the current task first.");
        }
        if chat.attachment.is_some()
            && matches!(self, Git | Undo | Find | History | Sessions | Scene)
        {
            return Some("Remove attachments first.");
        }
        match self {
            Undo if chat.undo.is_empty() => Some("No source write to undo in this chat."),
            Files if chat.transcript.is_empty() => Some("No replies yet. Use Search project."),
            Files if chat.code.is_some() => Some("Close the code block first."),
            State | Window if chat.has_state() => Some("Remove the existing app preview first."),
            Window if chat.claude => Some("Claude receives text only."),
            State | Window | Verification if chat.editing() => {
                Some("Finish the current edit first.")
            }
            _ => None,
        }
    }
    pub fn help(self) -> &'static str {
        match self {
            Project => "Find names or text. F2 attaches selected lines. F3 requests an edit.",
            Files => "Read source mentioned in replies. Only selected excerpts can be attached.",
            Context => "Inspect the next turn. Review each item before sending.",
            Verification => "Choose a Cargo operation or reopen results. F6 confirms a run.",
            Git => "Review status, diffs and local commits. No push.",
            Undo => "Preview a source restore. Draft and application undo are separate.",
            Find => "Find a question or answer in this chat.",
            History => "Save or restore text locally. Replies may quote private data.",
            Sessions => "Switch privately or preview one exchange for the other assistant.",
            State => "Freeze a local summary for review. Nothing sent.",
            Window => "Preview all visible app content. Check for private text.",
            Scene => "Separate adapter session. Inspect proposals before approving.",
        }
    }
    pub fn open_library(
        self,
        chat: &mut Chat,
        other: &mut Chat,
        root: Option<PathBuf>,
        scope: Scope,
        draft_bytes: usize,
        scroll: usize,
    ) {
        if let Some(reason) = self.blocked(chat) {
            chat.error = Some(reason);
            return;
        }
        chat.error = None;
        if self != Files {
            chat.select_reply(None);
        }
        match self {
            Project => chat.browse_project(root),
            Files => chat.sources(root, None, scroll),
            Context => chat.manifest(draft_bytes),
            Verification => chat.preview_tests(other, root),
            Git => chat.changes(root),
            Undo => chat.review_undo(),
            Find => chat.library = Some(Library::Find(String::new())),
            History => chat.library = Some(Library::snapshots(scope)),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn choices_are_static_bounded_and_bound_to_the_owner() {
        let mut chat = Chat::default();
        let root = Some(PathBuf::from("fixture"));
        let mut menu = Directory::new(&chat, root.clone(), false);
        assert!(menu.current(&chat, &root));
        assert!(!menu.current(&chat, &None));
        assert!(menu.rows(0).is_empty());
        for _ in 0..20 {
            assert!(menu.rows(3).contains(&menu.index));
            menu.step(1);
        }
        assert_eq!(menu.selected(), State);
        assert!(!menu.entries.contains(&Window) && !menu.entries.contains(&Scene));
        let engine = Directory::new(&chat, root.clone(), true);
        assert!(engine.entries.ends_with(&[Window, Scene]));
        menu.step(isize::MIN);
        assert_eq!(menu.selected(), Project);
        chat.claude = true;
        assert!(!menu.current(&chat, &root));
        assert!(Window.blocked(&chat).is_some());
        assert!(Undo.blocked(&chat).is_some());
        assert!(chat.library.is_none() && !chat.pending);
    }
}
