use input::{GameAction, InputSettings, PlayerId, PlayerSource, SwappedIn};
use winit::keyboard::KeyCode;

use super::{load_or_create, recover_and_save_input, save};

const MARK: SwappedIn = SwappedIn {
    action: GameAction::MoveLeft,
    source: PlayerSource::Keyboard(KeyCode::Space),
    lost: PlayerSource::Keyboard(KeyCode::ArrowLeft),
    from: (PlayerId::P1, GameAction::Action1),
};

fn scratch(name: &str) -> std::path::PathBuf {
    let directory = std::env::temp_dir().join(format!("insiculous_swap_mark_{name}_{}", std::process::id()));
    std::fs::remove_dir_all(&directory).ok();
    std::fs::create_dir_all(&directory).expect("create temp dir");
    directory
}

/// Player one's fire on player two's Left, which leaves Space with player two.
fn swapped() -> InputSettings {
    let mut settings = InputSettings::default_two_player();
    settings
        .rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::Keyboard(KeyCode::ArrowLeft))
        .expect("the swap is taken");
    settings
}

fn marks(settings: &InputSettings) -> &[SwappedIn] {
    settings.player(PlayerId::P2).expect("player two").swapped_in()
}

#[test]
fn a_swapped_in_key_is_still_known_as_one_after_a_restart() {
    let directory = scratch("restart");
    let path = directory.join("input.json");
    save(&path, &InputSettings::default_two_player()).expect("save");
    assert!(!std::fs::read_to_string(&path).expect("read").contains("swapped_in"), "nothing to say, nothing written");

    save(&path, &swapped()).expect("save");
    let mut reloaded = load_or_create(&path);
    assert_eq!(marks(&reloaded), [MARK]);
    assert!(!reloaded.take_dirty());
    std::fs::remove_dir_all(directory).ok();
}

#[test]
fn a_hand_edited_file_whose_mark_names_no_binding_loads_without_it() {
    let directory = scratch("edited");
    let path = directory.join("input.json");
    save(&path, &swapped()).expect("save");
    let text = std::fs::read_to_string(&path).expect("read");
    let (bindings, saved_marks) = text.rsplit_once("\"swapped_in\"").expect("the mark is saved");
    std::fs::write(&path, format!("{}\"swapped_in\"{saved_marks}", bindings.replace("\"Space\"", "\"KeyL\""))).expect("edit");
    assert!(marks(&load_or_create(&path)).is_empty());
    std::fs::remove_dir_all(directory).ok();
}

#[test]
fn a_mark_that_cannot_be_read_costs_no_bindings() {
    let directory = scratch("typo");
    let path = directory.join("input.json");
    save(&path, &swapped()).expect("save");
    let text = std::fs::read_to_string(&path).expect("read");
    let (bindings, saved_marks) = text.rsplit_once("\"swapped_in\"").expect("the mark is saved");
    std::fs::write(&path, format!("{bindings}\"swapped_in\"{}", saved_marks.replace("MoveLeft", "MoveLft"))).expect("edit");
    let loaded = load_or_create(&path);
    assert!(marks(&loaded).is_empty());
    let fire = loaded.player(PlayerId::P1).expect("player one").bindings(GameAction::Action1);
    assert!(fire.contains(&PlayerSource::Keyboard(KeyCode::ArrowLeft)), "the rebind is kept");
    std::fs::remove_dir_all(directory).ok();
}

#[test]
fn a_swap_made_while_the_file_was_unreadable_is_marked_once_recovered() {
    let directory = scratch("recovered");
    let path = directory.join("input.json");
    let baseline = InputSettings::default_two_player();
    save(&path, &baseline).expect("save");
    recover_and_save_input(&path, None, &swapped(), &baseline, true, false, None).expect("recover");
    assert_eq!(marks(&load_or_create(&path)), [MARK]);
    std::fs::remove_dir_all(directory).ok();
}

#[test]
fn choosing_a_swapped_in_key_while_the_file_was_unreadable_is_kept_once_recovered() {
    let directory = scratch("chosen");
    let path = directory.join("input.json");
    save(&path, &swapped()).expect("save");
    let baseline = load_or_create(&path);
    let mut local = baseline.clone();
    local.player_mut(PlayerId::P2).expect("player two").bind(MARK.action, MARK.source);
    let (recovered, _) =
        recover_and_save_input(&path, None, &local, &baseline, true, false, None).expect("recover");
    assert!(marks(&recovered).is_empty());
    assert!(marks(&load_or_create(&path)).is_empty());
    std::fs::remove_dir_all(directory).ok();
}
