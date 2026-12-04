//! Draw the Compact tabs and a long SoundFont name with the editor's font.

use glam::Vec2;
use ui::{DrawCommand, Rect, UIContext, UiLayer};

use super::sidebar::{render_sidebar, SidebarContext};
use super::state::{ConductorState, SidebarSection};
use super::test_support::melody;
use crate::song::{Gesture, SongEdit};
use crate::test_support::{frame, move_mouse};
use crate::theme::EditorTheme;

#[test]
fn compact_tab_and_sound_font_labels_stay_inside_their_buttons() {
    let theme = EditorTheme::default();
    let mut ui = UIContext::new();
    ui.set_theme(theme.ui_theme());
    let font = ui.load_font(crate::fonts::EDITOR_FONT_REGULAR).expect("editor font loads");
    ui.set_default_font(font);
    let mut song = melody();
    let bank = format!("soundfonts/{}studio.sf2", "concert-".repeat(14));
    song.apply(SongEdit::SetSoundFont { path: bank.clone() }, Gesture::Discrete)
        .expect("sets a long SoundFont path");
    let full_label = format!("SoundFont: {bank}");
    let sidebar = SidebarContext {
        song: Some(&song),
        read_only: false,
        enter_pressed: false,
        default_path: "music/untitled.mid",
        song_path: None,
        preview_audible: false,
        sound_font_present: true,
    };
    let mut input = input::InputHandler::new();

    for width in [480.0, 719.0] {
        let layout = super::layout::compute(Rect::new(0.0, 0.0, width, 390.0));
        let tabs = layout.section_tabs.expect("Compact has tabs");
        let mut state = ConductorState::default();
        for selected in [SidebarSection::Instruments, SidebarSection::Song] {
            state.sidebar_section = selected;
            frame(&mut ui, &input, |ui| {
                render_sidebar(ui, &theme, &mut state, layout.sidebar, Some(tabs), &sidebar)
            });

            let mut button = Rect::default();
            let mut tab_labels = 0;
            let mut sound_font_button = None;
            for command in ui.draw_list().commands() {
                match command {
                    DrawCommand::RectBorder { bounds, color, .. } if *color == ui.theme().button.border => {
                        button = *bounds;
                    }
                    DrawCommand::Text { data, .. } if data.position.y <= tabs.bottom() || data.text.starts_with("SoundFont:") => {
                        if data.position.y <= tabs.bottom() {
                            let tab_width = tabs.width / SidebarSection::ALL.len() as f32;
                            assert_eq!(button.x, tabs.x + tab_width * tab_labels as f32);
                            assert_eq!(button.width, tab_width);
                            tab_labels += 1;
                        } else {
                            assert_ne!(data.text, full_label);
                            assert!(data.text.ends_with('…'), "the shortened label has an ellipsis");
                            assert!(sound_font_button.replace(button).is_none());
                        }
                        assert!(!data.glyphs.is_empty());
                        for glyph in &data.glyphs {
                            let left = data.position.x + glyph.x;
                            let top = data.position.y + glyph.y;
                            assert!(left >= button.x && left + glyph.width as f32 <= button.right(), "{:?} extends past {button:?} at {width}", data.text);
                            assert!(top >= button.y && top + glyph.height as f32 <= button.bottom(), "{:?} extends past {button:?} at {width}", data.text);
                        }
                    }
                    _ => {}
                }
            }
            assert_eq!(tab_labels, SidebarSection::ALL.len());
            assert_eq!(sound_font_button.is_some(), selected == SidebarSection::Song);
            if let Some(button) = sound_font_button {
                move_mouse(&mut input, Vec2::new(button.x + 8.0, button.y + 8.0));
                for _ in 0..4 {
                    ui.begin_frame_dt(&input, Vec2::new(width, 390.0), 0.25);
                    render_sidebar(&mut ui, &theme, &mut state, layout.sidebar, Some(tabs), &sidebar);
                    ui.end_frame();
                }
                let tooltip_band = UiLayer::Tooltip.depth_base()..UiLayer::DragGhost.depth_base();
                let mut previous_baseline = 0.0;
                let tooltip: String = ui.draw_list().commands().iter()
                    .filter(|command| tooltip_band.contains(&command.depth()))
                    .filter_map(|command| match command {
                        DrawCommand::Text { data, .. } => {
                            assert!(data.position.x + data.width <= width);
                            assert!(data.position.y > previous_baseline);
                            previous_baseline = data.position.y;
                            for glyph in &data.glyphs {
                                let top = data.position.y + glyph.y;
                                assert!(top >= 0.0 && top + glyph.height as f32 <= 390.0);
                            }
                            Some(data.text.as_str())
                        }
                        _ => None,
                    })
                    .collect();
                let tooltip_without_spaces = tooltip.replace(' ', "");
                assert!(tooltip_without_spaces.starts_with(&full_label.replace(' ', "")), "{tooltip}");
                assert!(tooltip_without_spaces.contains("clickforthenextone"));
            }
        }
    }
}
