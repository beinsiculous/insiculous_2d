//! AccessKit handlers may be invoked off the game thread. Only the game mutates the draft.
use super::{Command, MenuSelection, View};
use accesskit::{
    Action, ActionData, ActionHandler, ActionRequest, ActivationHandler, DeactivationHandler,
    Invalid, Live, Node, NodeId, Role, Toggled, Tree, TreeId, TreeUpdate,
};
use accesskit_winit::Adapter;
use std::sync::{mpsc, Arc, Mutex};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::{
    event::{ElementState, Ime, WindowEvent},
    event_loop::ActiveEventLoop,
    window::Window,
};

const ROOT: NodeId = NodeId(0);
const NOTICE: NodeId = NodeId(1);
const FIRST_CONTROL: u64 = 2;

#[derive(Clone, Default, PartialEq, Eq)]
struct EditorTreeView {
    control: Option<ui::FocusedControl>,
    status_text: String,
    status_is_error: bool,
    status_revision: u64,
}

#[derive(Default)]
struct TreeState {
    view: View,
    editor: EditorTreeView,
    retired: u64,
}

impl View {
    fn control_count(&self) -> usize {
        self.labels.len().max(usize::from(self.name.is_some()))
    }
}

impl TreeState {
    fn first_control(&self) -> u64 {
        FIRST_CONTROL + self.retired
    }

    fn replace(&mut self, next: View) {
        // AT-SPI clients mark removed nodes defunct. Reusing their identifiers
        // can silence the whole next screen, even when the tree looks correct.
        if self.view.heading != next.heading
            || self.view.control_count() != next.control_count()
            || self.view.name.is_some() != next.name.is_some()
        {
            self.retired += self.view.control_count() as u64;
        }
        if self.editor.control.is_some() {
            self.retired += 1;
            self.editor = EditorTreeView::default();
        }
        self.view = next;
    }

    fn replace_editor(&mut self, next: EditorTreeView) {
        if self.view.control_count() > 0 {
            self.retired += self.view.control_count() as u64;
        }
        self.view = View::default();
        let same_control = match (&self.editor.control, &next.control) {
            (Some(previous), Some(current)) => {
                previous.panel == current.panel
                    && previous.name == current.name
                    && previous.role == current.role
            }
            (None, None) => true,
            _ => false,
        };
        if !same_control && self.editor.control.is_some() {
            self.retired += 1;
        }
        self.editor = next;
    }

    fn command(&self, request: ActionRequest) -> Option<Command> {
        if request.target_tree != TreeId::ROOT {
            return None;
        }
        let row = request.target_node.0.checked_sub(self.first_control())?;
        if row >= self.view.control_count() as u64 {
            return None;
        }
        let index = row as usize;
        let editing = index == 0 && self.view.name.is_some();
        match (request.action, request.data) {
            (Action::Focus, _) => Some(Command::Focus(index)),
            (Action::Click, _) if !editing => Some(Command::Press(index)),
            (Action::SetValue, Some(ActionData::Value(value))) if editing => {
                Some(Command::Replace(value.into()))
            }
            _ => None,
        }
    }
}

#[derive(Default)]
struct Snapshot(Arc<Mutex<TreeState>>);

impl ActivationHandler for Snapshot {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        self.0
            .lock()
            .ok()
            .map(|state| build_tree(&state.view, &state.editor, state.first_control()))
    }
}

struct Actions(mpsc::Sender<ActionRequest>);
impl ActionHandler for Actions {
    fn do_action(&mut self, request: ActionRequest) {
        let _ = self.0.send(request);
    }
}
struct Deactivate;
impl DeactivationHandler for Deactivate {
    fn deactivate_accessibility(&mut self) {}
}

fn accesskit_role(role: ui::AccessibleRole) -> Role {
    match role {
        ui::AccessibleRole::Button => Role::Button,
        ui::AccessibleRole::Textbox => Role::TextInput,
        ui::AccessibleRole::Spinbutton => Role::SpinButton,
        ui::AccessibleRole::Checkbox => Role::CheckBox,
        ui::AccessibleRole::Tab => Role::Tab,
        ui::AccessibleRole::TreeItem => Role::TreeItem,
        ui::AccessibleRole::MenuItem => Role::MenuItem,
        ui::AccessibleRole::Region => Role::Region,
    }
}

fn build_editor_tree(editor: &EditorTreeView, first_control: u64) -> TreeUpdate {
    let mut root = Node::new(Role::Window);
    root.set_label("Insiculous Editor");
    let mut update = TreeUpdate {
        nodes: Vec::new(),
        tree: Some(Tree::new(ROOT)),
        tree_id: TreeId::ROOT,
        focus: ROOT,
    };
    if let Some(control) = &editor.control {
        let id = NodeId(first_control);
        let mut node = Node::new(accesskit_role(control.role));
        let label = if !control.panel.is_empty() && !control.name.is_empty() {
            format!("{}: {}", control.panel, control.name)
        } else if !control.name.is_empty() {
            control.name.clone()
        } else {
            control.panel.clone()
        };
        node.set_label(label);
        if let Some(value) = &control.value {
            node.set_value(value.as_str());
            if control.role == ui::AccessibleRole::Spinbutton {
                if let Ok(numeric) = value.trim().parse::<f64>() {
                    if numeric.is_finite() {
                        node.set_numeric_value(numeric);
                    }
                }
            }
        }
        if let Some(checked) = control.checked { node.set_toggled(if checked { Toggled::True } else { Toggled::False }); }
        if let Some(expanded) = control.expanded { node.set_expanded(expanded); }
        if let Some(selected) = control.selected { node.set_selected(selected); }
        if control.disabled { node.set_disabled(); }
        if control.invalid { node.set_invalid(Invalid::True); }
        if let Some(state) = &control.state { node.set_description(state.as_str()); }
        node.add_action(Action::Focus);
        root.push_child(id);
        update.nodes.push((id, node));
        update.focus = id;
    }
    let mut notice = Node::new(Role::Label);
    notice.set_live(if editor.status_is_error { Live::Assertive } else { Live::Polite });
    notice.set_value(editor.status_text.as_str());
    root.push_child(NOTICE);
    update.nodes.push((NOTICE, notice));
    update.nodes.push((ROOT, root));
    update
}

fn build_tree(view: &View, editor: &EditorTreeView, first_control: u64) -> TreeUpdate {
    if view.control_count() > 0 || !view.message.is_empty() || !view.heading.is_empty() {
        return tree(view, first_control);
    }
    if editor.control.is_some() || !editor.status_text.is_empty() {
        return build_editor_tree(editor, first_control);
    }
    tree(view, first_control)
}

fn tree(view: &View, first_control: u64) -> TreeUpdate {
    let mut root = Node::new(Role::Window);
    root.set_label(view.heading.as_str());
    let mut update = TreeUpdate {
        nodes: Vec::new(),
        tree: Some(Tree::new(ROOT)),
        tree_id: TreeId::ROOT,
        focus: ROOT,
    };
    if let Some(name) = &view.name {
        let id = NodeId(first_control);
        let mut input = Node::new(Role::TextInput);
        input.set_label(view.heading.as_str());
        input.set_value(name.as_str());
        input.add_action(Action::SetValue);
        input.add_action(Action::Focus);
        if view.focus == 0 {
            update.focus = id;
        }
        update.nodes.push((id, input));
        root.push_child(id);
    }
    for (index, label) in view.labels.iter().enumerate() {
        if index == 0 && view.name.is_some() {
            continue;
        }
        let id = NodeId(first_control + index as u64);
        let mut button = Node::new(Role::Button);
        button.set_label(label.as_str());
        if let Some(Some(is_on)) = view.pressed.get(index) {
            button.set_toggled(if *is_on { Toggled::True } else { Toggled::False });
        }
        button.add_action(Action::Focus);
        button.add_action(Action::Click);
        root.push_child(id);
        update.nodes.push((id, button));
        if index == view.focus {
            update.focus = id;
        }
    }
    // Keep the live region mounted across dialog closes and gameplay.
    let mut notice = Node::new(Role::Label);
    notice.set_live(Live::Polite);
    notice.set_value(view.message.as_str());
    root.push_child(NOTICE);
    update.nodes.push((NOTICE, notice));
    update.nodes.push((ROOT, root));
    update
}

#[derive(Default)]
pub(crate) struct Access {
    adapter: Option<Adapter>,
    actions: Option<mpsc::Receiver<ActionRequest>>,
    snapshot: Snapshot,
    selection: MenuSelection,
    name_active: bool,
    text: String,
    shortcut: bool,
    paste: Option<mpsc::Receiver<String>>,
}

impl Access {
    pub(crate) fn attach(&mut self, event_loop: &ActiveEventLoop, window: &Window) {
        let (send, receive) = mpsc::channel();
        self.actions = Some(receive);
        self.adapter = Some(Adapter::with_direct_handlers(
            event_loop,
            window,
            Snapshot(self.snapshot.0.clone()),
            Actions(send),
            Deactivate,
        ));
        window.set_visible(true);
    }
    pub(crate) fn event(&mut self, window: &Window, event: &WindowEvent) {
        if let Some(adapter) = &mut self.adapter {
            adapter.process_event(window, event);
        }
        if let WindowEvent::ModifiersChanged(modifiers) = event {
            self.shortcut = modifiers.state().control_key() || modifiers.state().super_key();
        }
        if !self.name_active {
            return;
        }
        match event {
            WindowEvent::Ime(Ime::Commit(text)) => self.text.push_str(text),
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                if self.shortcut {
                    #[cfg(not(any(target_os = "android", target_os = "ios")))]
                    if event.physical_key == PhysicalKey::Code(KeyCode::KeyV) && !event.repeat {
                        self.request_paste();
                    }
                } else if let Some(text) = &event.text {
                    if !text.chars().any(char::is_control) {
                        self.text.push_str(text);
                    }
                }
            }
            WindowEvent::Focused(false) => self.clear_input(),
            _ => {}
        }
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    fn request_paste(&mut self) {
        if self.paste.is_some() {
            return;
        }
        let (send, receive) = mpsc::channel();
        // A stalled clipboard owner must never block the event loop.
        if std::thread::Builder::new()
            .spawn(move || {
                if let Ok(text) =
                    arboard::Clipboard::new().and_then(|mut clipboard| clipboard.get_text())
                {
                    let _ = send.send(text);
                }
            })
            .is_ok()
        {
            self.paste = Some(receive);
        }
    }
    pub(crate) fn finish_frame(&mut self, window: Option<&Window>) {
        if let Some(window) = window {
            let editing = self
                .snapshot
                .0
                .lock()
                .is_ok_and(|state| state.view.name.is_some());
            if editing != self.name_active {
                // Android opens its soft keyboard over the picker without
                // resizing this NativeActivity. Hardware key text still works.
                if !cfg!(target_os = "android") {
                    window.set_ime_allowed(editing);
                }
                self.name_active = editing;
            }
        }
        self.text.clear();
    }
    pub(in crate::players_menu) fn present(&mut self, view: View) {
        self.selection.open();
        self.publish(view);
    }
    /// Synchronize one frame's accessibility state: an active Players dialog or
    /// in-game menu preempts editor chrome; otherwise publish the structured
    /// focused editor control and status live region together.
    pub(crate) fn sync_frame(
        &mut self,
        menu_label: &str,
        control: Option<&ui::FocusedControl>,
        status: &[ui::StatusAnnouncement],
    ) {
        if !menu_label.is_empty() || self.selection.holds_surface() {
            self.announce_menu(menu_label);
            return;
        }
        let next = {
            let Ok(mut state) = self.snapshot.0.lock() else {
                return;
            };
            let mut editor = state.editor.clone();
            editor.control = control.cloned();
            if !status.is_empty() {
                editor.status_text = status
                    .iter()
                    .map(|item| item.text.as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                editor.status_is_error = status.iter().any(|item| item.is_error);
                editor.status_revision = status.last().map_or(editor.status_revision, |item| item.revision);
            }
            if state.editor == editor && state.view == View::default() {
                return;
            }
            state.replace_editor(editor.clone());
            (state.view.clone(), editor, state.first_control())
        };
        if let Some(adapter) = &mut self.adapter {
            adapter.update_if_active(|| build_tree(&next.0, &next.1, next.2));
        }
    }

    /// The dialog supplies its own tree, including while a write is pending.
    pub(crate) fn announce_menu(&mut self, label: &str) {
        if let Some(choice) = self.selection.choice(label) {
            let view = View {
                message: choice.into(),
                ..View::default()
            };
            self.publish(view);
        }
    }
    fn publish(&mut self, view: View) {
        let first_control = {
            let Ok(mut state) = self.snapshot.0.lock() else {
                return;
            };
            if state.view == view && state.editor == EditorTreeView::default() {
                return;
            }
            state.replace(view.clone());
            state.first_control()
        };
        if let Some(adapter) = &mut self.adapter {
            adapter.update_if_active(|| tree(&view, first_control));
        }
    }
    pub(in crate::players_menu) fn command(&self) -> Option<Command> {
        let state = self.snapshot.0.lock().ok()?;
        self.actions
            .as_ref()?
            .try_iter()
            .find_map(|request| state.command(request))
    }
    pub(in crate::players_menu) fn clear_input(&mut self) {
        while self.command().is_some() {}
        self.paste = None;
        self.text.clear();
    }
    pub(in crate::players_menu) fn take_text(&mut self) -> String {
        if let Some(receive) = self.paste.take() {
            match receive.try_recv() {
                Ok(text) => self.text.push_str(&text),
                Err(mpsc::TryRecvError::Empty) => self.paste = Some(receive),
                Err(mpsc::TryRecvError::Disconnected) => {}
            }
        }
        std::mem::take(&mut self.text)
    }
    pub(in crate::players_menu) fn close(&mut self) {
        // End-of-frame publication replaces the whole dialog once. Publishing
        // a blank tree here makes Orca coalesce away the returning choice.
        self.selection.close();
        self.clear_input();
    }
    pub(in crate::players_menu) fn reduced_motion(&self) -> bool {
        false
    }
}

#[cfg(test)]
#[path = "editor_tests.rs"]
mod editor_tests;

#[cfg(any(test, feature = "test-support"))]
#[path = "requests.rs"]
mod requests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recreated_controls_reject_queued_actions_and_the_live_region_survives() {
        let mut state = TreeState::default();
        let choose = View {
            labels: vec!["Seat P1".into(), "Look".into()],
            ..View::default()
        };
        let click = |target_node| ActionRequest {
            action: Action::Click,
            target_tree: TreeId::ROOT,
            target_node,
            data: None,
        };
        state.replace(choose.clone());
        let first = tree(&state.view, state.first_control()).focus;
        assert!(matches!(
            state.command(click(first)),
            Some(Command::Press(0))
        ));
        state.replace(View {
            focus: 1,
            ..choose.clone()
        });
        assert_eq!(state.first_control(), first.0);
        state.replace(View::default());
        let idle = tree(&state.view, state.first_control());
        assert!(idle.nodes.iter().any(|(id, _)| *id == NOTICE));
        state.replace(choose);
        let fresh = tree(&state.view, state.first_control()).focus;
        assert_ne!(first, fresh);
        assert!(state.command(click(first)).is_none());
        assert!(matches!(
            state.command(click(fresh)),
            Some(Command::Press(0))
        ));
        state.replace(View {
            name: Some("Jam".into()),
            labels: vec!["Name".into(), "Add".into()],
            ..View::default()
        });
        let input = tree(&state.view, state.first_control()).focus;
        assert_ne!(input, fresh);
        assert!(state.command(click(input)).is_none());
        let replace = ActionRequest {
            action: Action::SetValue,
            data: Some(ActionData::Value("Rye".into())),
            ..click(input)
        };
        assert!(matches!(state.command(replace), Some(Command::Replace(name)) if name == "Rye"));
    }

    #[test]
    fn menu_announcements_yield_to_the_dialog_until_it_closes() {
        let mut access = Access::default();
        let current = |access: &Access| access.snapshot.0.lock().unwrap().view.clone();
        access.announce_menu("PAUSED. Players");
        assert_eq!(current(&access).message, "PAUSED. Players");
        let saving = View {
            heading: "Players".into(),
            message: "Saving".into(),
            ..View::default()
        };
        access.present(saving.clone());
        access.announce_menu("");
        access.announce_menu("PAUSED. Resume");
        assert!(current(&access) == saving);
        access.close();
        access.announce_menu("PAUSED. Players");
        assert_eq!(current(&access).message, "PAUSED. Players");
        access.announce_menu("");
        assert!(current(&access) == View::default());
    }

    #[test]
    fn a_seat_change_retires_same_sized_controls() {
        let mut state = TreeState::default();
        for seat in ["P1 Jam", "P2 Jam", "P1 Jam"] {
            let previous = state.first_control();
            state.replace(View {
                heading: seat.into(),
                labels: vec!["Seat".into(), "Remove".into()],
                ..View::default()
            });
            let click = |base| ActionRequest {
                action: Action::Click,
                target_tree: TreeId::ROOT,
                target_node: NodeId(base + 1),
                data: None,
            };
            if previous != state.first_control() {
                assert!(state.command(click(previous)).is_none());
            }
            assert!(matches!(
                state.command(click(state.first_control())),
                Some(Command::Press(1))
            ));
        }
        assert_eq!(state.first_control(), FIRST_CONTROL + 4);
    }

    #[test]
    fn standalone_name_input_accepts_edits_until_removed() {
        let mut state = TreeState::default();
        state.replace(View {
            name: Some("Jam".into()),
            ..View::default()
        });
        let target_node = tree(&state.view, state.first_control()).focus;
        let edit = || ActionRequest {
            action: Action::SetValue,
            target_tree: TreeId::ROOT,
            target_node,
            data: Some(ActionData::Value("Pear".into())),
        };
        assert!(matches!(state.command(edit()), Some(Command::Replace(name)) if name == "Pear"));
        state.replace(View::default());
        state.replace(View {
            name: Some("Tea".into()),
            ..View::default()
        });
        assert_ne!(state.first_control(), target_node.0);
        assert!(state.command(edit()).is_none());
    }

    #[test]
    fn delayed_menu_redraw_removes_untitled_dialog_controls_immediately() {
        let mut access = Access::default();
        let current = |access: &Access| access.snapshot.0.lock().unwrap().view.clone();
        access.announce_menu("PAUSED. Players");
        access.present(View {
            message: "PAUSED. Players".into(),
            name: Some("Jam".into()),
            ..View::default()
        });
        access.announce_menu("Covered. Settings");
        assert!(current(&access).name.is_some());
        access.close();
        access.announce_menu("");
        assert!(current(&access).name.is_none());
        assert_eq!(current(&access).message, "PAUSED. Players");
        access.announce_menu("");
        assert!(current(&access) == View::default());
    }
}
