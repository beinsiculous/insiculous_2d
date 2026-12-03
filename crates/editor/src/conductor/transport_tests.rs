//! The transport: Play and Stop act on the preview only while the editor holds the music,
//! and draw disabled while a play session does.

use ui::{DrawCommand, Rect, UIContext};

use super::layout::compute;
use super::state::{ConductorState, ControlRequest};
use super::test_support::melody;
use super::transport::{render_transport, status_text};
use super::ConductorAction;
use crate::test_support::{click_through, frame};
use crate::theme::EditorTheme;

const TRANSPORT: Rect = Rect { x: 0.0, y: 0.0, width: 900.0, height: 28.0 };

#[test]
fn play_asks_for_the_preview_while_editing_and_nothing_during_a_play_session() {
    let song = melody();
    let theme = EditorTheme::default();
    for (read_only, expected) in [(false, vec![ConductorAction::PreviewPlayStop]), (true, Vec::new())] {
        let mut state = ConductorState::default();
        let mut ui = UIContext::new();
        let mut input = input::InputHandler::new();
        frame(&mut ui, &input, |ui| render_transport(ui, &theme, &mut state, TRANSPORT, &song, read_only));
        let play = ui
            .draw_list()
            .commands()
            .iter()
            .find_map(|command| match command {
                DrawCommand::TextPlaceholder { text, position, .. } if text == "Play" => Some(*position),
                _ => None,
            })
            .expect("the Play button");
        let (pressed, released) = click_through(&mut ui, &mut input, play, |ui| {
            render_transport(ui, &theme, &mut state, TRANSPORT, &song, read_only)
        });
        let actions: Vec<ConductorAction> = pressed.into_iter().chain(released).collect();
        assert_eq!(actions, expected, "read-only: {read_only}");
    }
}

#[test]
fn compact_transport_shows_the_full_playhead_readout_and_answers_each_keyboard_control() {
    let song = melody();
    let theme = EditorTheme::default();
    let mut ui = UIContext::new();
    ui.set_theme(theme.ui_theme());
    let font = ui.load_font(crate::fonts::EDITOR_FONT_REGULAR).expect("editor font loads");
    ui.set_default_font(font);
    let input = input::InputHandler::new();
    let controls = [
        (false, ConductorAction::SetActiveTrack(1)),
        (false, ConductorAction::PreviewPlayStop),
        (true, ConductorAction::PreviewPlayStop),
    ];

    for width in [480.0, 719.0] {
        let bounds = compute(Rect::new(0.0, 0.0, width, 300.0)).transport;
        for (control, (playing, expected)) in controls.iter().enumerate() {
            let mut state = ConductorState::default();
            state.active_track = Some(1);
            state.transport_control = control;
            state.preview_playing = *playing;
            state.playhead_tick = playing.then_some(960);
            state.request = Some(ControlRequest::ActivateTransport);
            let actions = frame(&mut ui, &input, |ui| render_transport(ui, &theme, &mut state, bounds, &song, false));
            assert_eq!(actions.as_slice(), std::slice::from_ref(expected), "width {width}, control {control}");

            let readout = status_text(&song, &state);
            let text = ui.draw_list().commands().iter().find_map(|command| match command {
                DrawCommand::Text { data, .. } if data.text == readout => Some(data),
                _ => None,
            }).expect("the full playhead readout");
            assert!(text.position.x + text.width <= bounds.right(), "{readout} runs past {width}");
            assert!(text.glyphs.iter().all(|glyph| {
                let top = text.position.y + glyph.y;
                top >= bounds.y && top + glyph.height as f32 <= bounds.bottom()
            }), "{readout} runs past the transport");
        }
    }
}
