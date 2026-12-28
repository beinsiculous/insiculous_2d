//! Assistive technology's side of the player screens, for tests.
use super::{mpsc, Access, Action, ActionRequest, NodeId, TreeId};

impl Access {
    /// What each control on the screen is called.
    pub(crate) fn control_names(&self) -> Vec<String> {
        self.snapshot.0.lock().map_or_else(|_| vec![], |state| state.view.labels.clone())
    }

    /// Click the control called `name`, as a screen reader would. False when there is none.
    pub(crate) fn click(&mut self, name: &str) -> bool {
        let Ok(state) = self.snapshot.0.lock() else { return false };
        let Some(index) = state.view.labels.iter().position(|label| label == name) else { return false };
        let target_node = NodeId(state.first_control() + index as u64);
        let (send, receive) = mpsc::channel();
        send.send(ActionRequest { action: Action::Click, target_tree: TreeId::ROOT, target_node, data: None }).ok();
        self.actions = Some(receive);
        true
    }
}
