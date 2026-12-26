use super::*;
use ui::{AccessibleRole, FocusedControl, StatusAnnouncement};

fn current_tree(access: &Access) -> TreeUpdate {
    let state = access.snapshot.0.lock().expect("snapshot lock");
    build_tree(&state.view, &state.editor, state.first_control())
}

#[test]
fn structured_spinbutton_publishes_role_numeric_value_invalid_and_focus() {
    let mut access = Access::default();
    let control = FocusedControl::new("Inspector", "Transform · Position X", AccessibleRole::Spinbutton)
        .with_value("12.5")
        .with_invalid(true)
        .with_state("editing");

    access.sync_frame("", Some(&control), &[]);
    let update = current_tree(&access);

    assert_ne!(update.focus, ROOT);
    let (_, node) = update
        .nodes
        .iter()
        .find(|(id, _)| *id == update.focus)
        .expect("focused control node present");
    assert_eq!(node.role(), Role::SpinButton);
    assert_eq!(node.label(), Some("Inspector: Transform · Position X"));
    assert_eq!(node.value(), Some("12.5"));
    assert_eq!(node.numeric_value(), Some(12.5));
    assert_eq!(node.invalid(), Some(Invalid::True));
    assert_eq!(node.description(), Some("editing"));
}

#[test]
fn simultaneous_focus_change_and_error_status_deliver_both_without_loss() {
    let mut access = Access::default();
    let control = FocusedControl::new("Conductor", "Author", AccessibleRole::Textbox)
        .with_value("")
        .with_state("Song · editing");
    let errors = [
        StatusAnnouncement {
            revision: 1,
            text: "Error: Missing author".to_string(),
            is_error: true,
        },
        StatusAnnouncement {
            revision: 2,
            text: "Error: Missing license".to_string(),
            is_error: true,
        },
    ];

    access.sync_frame("", Some(&control), &errors);
    let update = current_tree(&access);

    let (_, focused) = update
        .nodes
        .iter()
        .find(|(id, _)| *id == update.focus)
        .expect("focused node");
    assert_eq!(focused.role(), Role::TextInput);
    assert_eq!(focused.label(), Some("Conductor: Author"));

    let (_, notice) = update
        .nodes
        .iter()
        .find(|(id, _)| *id == NOTICE)
        .expect("notice node");
    assert_eq!(notice.live(), Some(Live::Assertive));
    assert_eq!(notice.value(), Some("Error: Missing author\nError: Missing license"));
}

#[test]
fn changing_editor_control_retires_previous_node_id_and_menu_preempts_editor() {
    let mut access = Access::default();
    let play = FocusedControl::new("Conductor", "Play", AccessibleRole::Button);
    let stop = FocusedControl::new("Conductor", "Stop", AccessibleRole::Button);

    access.sync_frame("", Some(&play), &[]);
    let first_focus = current_tree(&access).focus;

    access.sync_frame("", Some(&stop), &[]);
    let second_focus = current_tree(&access).focus;
    assert_ne!(first_focus, second_focus, "changing control identity retires its NodeId");

    // An in-game menu preempts the editor control cleanly.
    access.sync_frame("PAUSED. Resume", Some(&stop), &[]);
    let menu_tree = current_tree(&access);
    assert_eq!(menu_tree.focus, ROOT);
    let (_, notice) = menu_tree
        .nodes
        .iter()
        .find(|(id, _)| *id == NOTICE)
        .expect("notice node");
    assert_eq!(notice.value(), Some("PAUSED. Resume"));

    // Returning through a blank frame clears the stale menu message and restores editor focus.
    access.sync_frame("", None, &[]);
    let blank_tree = current_tree(&access);
    assert_eq!(blank_tree.focus, ROOT);
    let (_, blank_notice) = blank_tree
        .nodes
        .iter()
        .find(|(id, _)| *id == NOTICE)
        .expect("notice node");
    assert_eq!(blank_notice.value(), Some(""));

    let field = FocusedControl::new("Inspector", "Transform · Position X", AccessibleRole::Spinbutton)
        .with_value("42.0");
    access.sync_frame("", Some(&field), &[]);
    let restored = current_tree(&access);
    let (_, node) = restored
        .nodes
        .iter()
        .find(|(id, _)| *id == restored.focus)
        .expect("restored editor node");
    assert_eq!(node.role(), Role::SpinButton);
    assert_eq!(node.label(), Some("Inspector: Transform · Position X"));
}
