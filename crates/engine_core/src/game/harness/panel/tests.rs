use super::*;

#[test]
fn history_hints_show_only_available_moves_and_warn_before_returning_to_blank() {
    assert_eq!(
        question_hint(1, 1),
        "Question 1 of 1   Down blank / Enter send"
    );
    assert_eq!(
        question_hint(1, 4),
        "Question 4 of 4   Up older / Down blank / Enter send"
    );
    assert_eq!(
        question_hint(2, 4),
        "Question 3 of 4   Up older / Down newer / Enter send"
    );
    assert_eq!(
        question_hint(4, 4),
        "Question 1 of 4   Down newer / Enter send"
    );
}

#[test]
fn incremental_rows_match_full_wrapping_across_unicode_tabs_and_newlines() {
    let ui = UIContext::new();
    let mut layout = Layout {
        width: 72.0,
        ..Default::default()
    };
    let mut partial = String::new();
    for chunk in [
        "one",
        " two",
        "\n",
        "\n",
        "♬",
        "\tlonger line",
        " here",
        "\nend",
    ] {
        partial.push_str(chunk);
        layout.append_reply(&ui, &partial);
        assert_eq!(
            layout.lines,
            wrap(
                &ui,
                &format!("Assistant (in progress)\n{}", partial.replace('\t', "    ")),
                layout.width
            )
        );
        assert_eq!(layout.append_reply(&ui, &partial), 0);
    }
}

#[test]
fn code_styling_is_limited_to_completed_answer_blocks() {
    let ui = UIContext::new();
    let mut layout = Layout {
        width: 350.0,
        ..Default::default()
    };
    let mut chat = super::super::Chat::default();
    chat.questions.push_back("```".into());
    chat.transcript
        .push_back("You\n```\n\nAssistant\ntext\n```rust\n\tcode\n```\nafter".into());
    layout.build(&ui, &chat);
    assert_eq!(layout.lines[1], "```");
    assert_eq!(layout.lines[6], "    code");
    assert_eq!(layout.code_lines, [5, 6].into_iter().collect());
    assert_eq!(layout.lines[7], "after");
}

#[test]
fn locating_a_wrapped_diagnostic_preserves_earlier_rows_for_page_up() {
    use super::super::diagnostics::Diagnostics;
    let ui = UIContext::new();
    let mut layout = Layout {
        width: 112.0,
        ..Default::default()
    };
    let mut result = Diagnostics::new(format!(
        "Failed\n{}\nerror\n --> src/my file.rs:12:4\nmore",
        "earlier π\n".repeat(40)
    ));
    result.next_location();
    let scroll = layout.diagnostic_scroll(&ui, result.output(), 10);
    assert!(scroll > 10);
    assert!(layout.lines[scroll + 5].starts_with("> "));
    assert!(layout.lines[..scroll].concat().contains("1  earlier π"));
}

#[test]
fn an_open_chat_leaves_the_games_bottom_strip_uncovered_at_every_scale() {
    for scale in [1.0, 1.5] {
        let mut ui = UIContext::new();
        ui.set_pixels_per_point(scale);
        ui.begin_frame(&input::InputHandler::new(), Vec2::new(1280.0, 800.0));
        let mut panel = Harness { open: true, ..Default::default() };
        panel.composer.bottom_inset = 22.0 * scale;
        panel.draw(&mut ui);
        ui.end_frame();
        let clip = ui.draw_list().commands().iter().find_map(|command| match command {
            ui::DrawCommand::PushClipRect { bounds } => Some(*bounds),
            _ => None,
        });
        let bottom = clip.expect("the chat draws in its own clip").bottom();
        assert!((bottom - (800.0 - 22.0 * scale)).abs() < 0.01, "at {scale} the chat ends at {bottom}");
    }
}
