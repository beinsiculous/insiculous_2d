//! Adding a binding from the Bindings sidebar section: action field, part and
//! instrument pickers, keyboard activation, undoable `SongEdit::SetBinding`
//! commit, and status-bar refusal on empty or duplicate action names.

use input::prelude::KeyCode;
use music_midi::{Binding, Instrument, InstrumentSource, Part, PartMode, Quantize, TrackSelector};
use ui::{Rect, UIContext};

use super::sidebar::{render_sidebar, SidebarContext};
use super::state::{ConductorFocus, ConductorState, ControlRequest, SidebarSection};
use super::test_support::melody;
use super::ConductorAction;
use crate::song::{Gesture, SongDocument, SongEdit};
use crate::test_support::{frame, type_key};
use crate::theme::EditorTheme;

const SIDEBAR: Rect = Rect { x: 0.0, y: 0.0, width: 300.0, height: 2000.0 };
const TABS: Rect = Rect { x: 0.0, y: 2000.0, width: 300.0, height: 24.0 };

fn context(song: &SongDocument) -> SidebarContext<'_> {
    SidebarContext {
        song: Some(song),
        read_only: false,
        enter_pressed: false,
        default_path: "music/untitled.mid",
        song_path: None,
        preview_audible: false,
        sound_font_present: true,
    }
}

fn song_with_parts_and_instruments() -> SongDocument {
    let mut song = melody();
    for edit in [
        SongEdit::AddPart {
            part: Part {
                name: "lead".to_string(),
                track: TrackSelector::Index(1),
                mode: PartMode::Loop,
                quantize: Quantize::Off,
            },
        },
        SongEdit::AddPart {
            part: Part {
                name: "bass".to_string(),
                track: TrackSelector::Index(1),
                mode: PartMode::Sequence,
                quantize: Quantize::Beat,
            },
        },
        SongEdit::AddInstrument {
            instrument: Instrument {
                name: "organ".to_string(),
                source: InstrumentSource::SoundFont {
                    path: "soundfonts/cast.sf2".to_string(),
                    bank: 0,
                    preset: 19,
                },
                provenance: None,
            },
        },
        SongEdit::AddInstrument {
            instrument: Instrument {
                name: "horn".to_string(),
                source: InstrumentSource::SoundFont {
                    path: "soundfonts/cast.sf2".to_string(),
                    bank: 0,
                    preset: 56,
                },
                provenance: None,
            },
        },
        SongEdit::SetBinding {
            binding: Binding {
                action: "jump".to_string(),
                part: "lead".to_string(),
                instrument: "organ".to_string(),
            },
        },
    ] {
        song.apply(edit, Gesture::Discrete).expect("fixture builds");
    }
    song
}

#[test]
fn add_binding_controls_commit_a_new_binding_by_keyboard_and_refuse_duplicates() {
    let mut song = song_with_parts_and_instruments();
    let theme = EditorTheme::default();
    let mut state = ConductorState::default();
    state.focus = ConductorFocus::Sidebar;
    state.sidebar_section = SidebarSection::Bindings;
    let mut ui = UIContext::new();
    let mut input = input::InputHandler::new();
    let draw = |ui: &mut UIContext, state: &mut ConductorState, song: &SongDocument| {
        render_sidebar(ui, &theme, state, SIDEBAR, Some(TABS), &context(song))
    };

    // Controls in Bindings with one existing binding:
    // 0: Trigger jump, 1: Remove jump, 2: Action field, 3: Part picker, 4: Instrument picker, 5: Add binding.
    frame(&mut ui, &input, |ui| draw(ui, &mut state, &song));
    assert_eq!(state.sidebar_control_count, 6);

    // Cycle Part to "bass" and Instrument to "horn" via keyboard activation.
    state.sidebar_control = 3;
    state.request = Some(ControlRequest::ActivateSidebar);
    frame(&mut ui, &input, |ui| draw(ui, &mut state, &song));
    state.sidebar_control = 4;
    state.request = Some(ControlRequest::ActivateSidebar);
    frame(&mut ui, &input, |ui| draw(ui, &mut state, &song));
    assert_eq!((state.binding_draft.part, state.binding_draft.instrument), (1, 1));

    // Type "dash" into the Action field and commit.
    state.sidebar_control = 2;
    state.request = Some(ControlRequest::ActivateSidebar);
    frame(&mut ui, &input, |ui| draw(ui, &mut state, &song));
    for key in [KeyCode::KeyD, KeyCode::KeyA, KeyCode::KeyS, KeyCode::KeyH, KeyCode::Enter] {
        type_key(&mut ui, &mut input, key, |ui| draw(ui, &mut state, &song));
    }
    assert_eq!(state.binding_draft.action, "dash");

    // Activate "Add binding" and verify the committed edit applies and undoes cleanly.
    state.sidebar_control = 5;
    state.request = Some(ControlRequest::ActivateSidebar);
    let added = frame(&mut ui, &input, |ui| draw(ui, &mut state, &song));
    assert_eq!(
        added,
        vec![ConductorAction::Edit(SongEdit::SetBinding {
            binding: Binding {
                action: "dash".to_string(),
                part: "bass".to_string(),
                instrument: "horn".to_string(),
            },
        })]
    );
    let ConductorAction::Edit(edit) = added[0].clone() else {
        panic!("expected SongEdit::SetBinding");
    };
    song.apply(edit, Gesture::Discrete).expect("new binding applies");
    assert_eq!(song.file().bindings.len(), 2);
    assert!(song.undo().is_some(), "added binding is undoable");
    assert_eq!(song.file().bindings.len(), 1);
    assert!(song.redo().is_some(), "added binding redoes");
    assert_eq!(song.file().bindings.len(), 2);

    // Empty action is refused on the status bar.
    state.sidebar_control = 7;
    state.request = Some(ControlRequest::ActivateSidebar);
    let empty_refused = frame(&mut ui, &input, |ui| draw(ui, &mut state, &song));
    assert!(
        matches!(empty_refused.as_slice(), [ConductorAction::Refused(message)] if message.contains("empty")),
        "empty action must be refused: {empty_refused:?}"
    );

    // Attempting to add a duplicate action ("jump") is refused on the status bar.
    state.binding_draft.action = "jump".to_string();
    state.sidebar_control = 7;
    state.request = Some(ControlRequest::ActivateSidebar);
    let refused = frame(&mut ui, &input, |ui| draw(ui, &mut state, &song));
    assert!(
        matches!(refused.as_slice(), [ConductorAction::Refused(message)] if message.contains("Duplicate")),
        "duplicate action must be refused on the status bar: {refused:?}"
    );
}
