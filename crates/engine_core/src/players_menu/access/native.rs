//! AccessKit handlers may be invoked off the game thread. Only the game mutates the draft.
use super::{Command, View};
use accesskit::{
    Action, ActionData, ActionHandler, ActionRequest, ActivationHandler, DeactivationHandler, Live,
    Node, NodeId, Role, Tree, TreeId, TreeUpdate,
};
use accesskit_winit::Adapter;
use std::sync::{mpsc, Arc, Mutex};
use winit::{
    event::{ElementState, Ime, WindowEvent},
    event_loop::ActiveEventLoop,
    keyboard::{KeyCode, PhysicalKey},
    window::Window,
};

const ROOT: NodeId = NodeId(0);
const NOTICE: NodeId = NodeId(1);
const NAME: NodeId = NodeId(2);
const FIRST_ROW: u64 = 3;

#[derive(Default)]
struct Snapshot(Arc<Mutex<View>>);

impl ActivationHandler for Snapshot {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        self.0.lock().ok().map(|view| tree(&view))
    }
}
struct Actions(mpsc::Sender<Command>);
impl ActionHandler for Actions {
    fn do_action(&mut self, request: ActionRequest) {
        let command = match (request.target_node, request.action, request.data) {
            (NAME, Action::Focus, _) => Command::Focus(0),
            (NAME, Action::SetValue, Some(ActionData::Value(value))) => {
                Command::Replace(value.into())
            }
            (NodeId(index), Action::Focus, _) if index >= FIRST_ROW => {
                Command::Focus((index - FIRST_ROW) as usize)
            }
            (NodeId(index), Action::Click, _) if index >= FIRST_ROW => {
                Command::Press((index - FIRST_ROW) as usize)
            }
            _ => return,
        };
        let _ = self.0.send(command);
    }
}
struct Deactivate;
impl DeactivationHandler for Deactivate {
    fn deactivate_accessibility(&mut self) {}
}

fn tree(view: &View) -> TreeUpdate {
    let mut root = Node::new(Role::Window);
    root.set_label(view.heading.as_str());
    let mut update = TreeUpdate {
        nodes: Vec::new(),
        tree: Some(Tree::new(ROOT)),
        tree_id: TreeId::ROOT,
        focus: ROOT,
    };
    if let Some(name) = &view.name {
        let mut input = Node::new(Role::TextInput);
        input.set_label(view.heading.as_str());
        input.set_value(name.as_str());
        input.add_action(Action::SetValue);
        input.add_action(Action::Focus);
        if view.focus == 0 {
            update.focus = NAME;
        }
        update.nodes.push((NAME, input));
        root.push_child(NAME);
    }
    for (index, label) in view.labels.iter().enumerate() {
        if index == 0 && view.name.is_some() {
            continue;
        }
        let id = NodeId(FIRST_ROW + index as u64);
        let mut button = Node::new(Role::Button);
        button.set_label(label.as_str());
        button.add_action(Action::Focus);
        button.add_action(Action::Click);
        root.push_child(id);
        update.nodes.push((id, button));
        if index == view.focus {
            update.focus = id;
        }
    }
    if !view.message.is_empty() {
        let mut notice = Node::new(Role::Label);
        notice.set_live(Live::Polite);
        notice.set_value(view.message.as_str());
        root.push_child(NOTICE);
        update.nodes.push((NOTICE, notice));
    }
    update.nodes.push((ROOT, root));
    update
}

#[derive(Default)]
pub(crate) struct Access {
    adapter: Option<Adapter>,
    actions: Option<mpsc::Receiver<Command>>,
    snapshot: Snapshot,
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
            let editing = self.snapshot.0.lock().is_ok_and(|view| view.name.is_some());
            if editing != self.name_active {
                window.set_ime_allowed(editing);
                self.name_active = editing;
            }
        }
        self.text.clear();
    }
    pub(in crate::players_menu) fn present(&mut self, view: View) {
        if let Ok(mut previous) = self.snapshot.0.lock() {
            if *previous == view {
                return;
            }
            *previous = view.clone();
        }
        if let Some(adapter) = &mut self.adapter {
            adapter.update_if_active(|| tree(&view));
        }
    }
    pub(in crate::players_menu) fn command(&self) -> Option<Command> {
        self.actions.as_ref()?.try_recv().ok()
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
        self.present(View::default());
        self.clear_input();
    }
    pub(in crate::players_menu) fn reduced_motion(&self) -> bool {
        false
    }
}
