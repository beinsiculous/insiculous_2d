//! Editor status bar displayed at the bottom of the window.
//!
//! Shows contextual status messages (left), runtime stats (center), and version info
//! (right). Ordinary messages auto-clear; errors persist. A linked error's click opens its
//! file, and the Copy button reports the full shown text to the host.

use glam::Vec2;
use ui::{Rect, UIContext};

use crate::external_tools::{Location, OpenRequest};
use crate::theme::EditorTheme;

/// Height of the status bar in pixels.
pub const STATUS_BAR_HEIGHT: f32 = 22.0;

/// Duration in seconds before a status message auto-clears.
const MESSAGE_TIMEOUT: f32 = 3.0;

/// Runtime statistics for the status bar center section.
#[derive(Debug, Clone, Default)]
pub struct StatusBarStats {
    /// Number of entities in the world.
    pub entity_count: usize,
    /// Smoothed frames-per-second.
    pub fps: f32,
}

/// An action a click on the status bar asks the host to take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatusBarAction {
    /// Open the file a linked error names.
    Open(OpenRequest),
    /// Copy the full shown text, including an error's prefix.
    Copy(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum CopyFeedback {
    Copied,
    Failed(String),
}

/// The shown status and the revision that produced it, for a host's accessibility mirror.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct StatusText {
    /// Which message revision this is; it advances even when the text repeats.
    pub revision: u64,
    /// The full shown text, empty while the bar says Ready.
    pub text: String,
    /// Whether the message is a persistent error.
    pub error: bool,
}

/// The current status and every error awaiting a host's next accessibility poll.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StatusMirror {
    /// The status currently shown on the bar, for the Copy control.
    pub current: StatusText,
    /// Every error awaiting the next host poll, in emission order.
    pub pending_errors: Vec<StatusText>,
}

/// The editor status bar widget.
#[derive(Debug, Clone)]
pub struct StatusBar {
    /// Current status message (left section).
    message: Option<String>,
    /// Time remaining before the message auto-clears (seconds).
    message_timer: f32,
    /// Whether the current message should persist (errors).
    message_persistent: bool,
    /// What a click on the shown error opens; any other message drops it, so a click on
    /// "Saved" never opens a stale script.
    link: Option<OpenRequest>,
    /// Whether this host offers a clipboard; a web page exposes its own DOM Copy button.
    copy_available: bool,
    /// Clipboard feedback on the button, leaving the message and its link untouched.
    copy_feedback: Option<CopyFeedback>,
    /// Incremented whenever the shown message changes, including a repeat of the same text.
    revision: u64,
    /// Errors not yet handed to the host, including several raised in one frame.
    pending_errors: Vec<StatusText>,
    /// All status messages and errors awaiting the frame's UI accessibility feed.
    pending_accessibility: Vec<StatusText>,
    /// Version string (right section).
    version: String,
    /// Runtime stats updated each frame.
    stats: StatusBarStats,
}

impl Default for StatusBar {
    fn default() -> Self {
        Self::new()
    }
}

impl StatusBar {
    /// Create a new status bar.
    pub fn new() -> Self {
        Self {
            message: None,
            message_timer: 0.0,
            message_persistent: false,
            link: None,
            copy_available: true,
            copy_feedback: None,
            revision: 0,
            pending_errors: Vec::new(),
            pending_accessibility: Vec::new(),
            version: String::from("v0.1.0"),
            stats: StatusBarStats::default(),
        }
    }

    /// Show a temporary status message (auto-clears after 3 seconds).
    pub fn show_message(&mut self, message: impl Into<String>) {
        self.message = Some(message.into());
        self.message_timer = MESSAGE_TIMEOUT;
        self.message_persistent = false;
        self.link = None;
        self.copy_feedback = None;
        self.revision = self.revision.wrapping_add(1);
        self.pending_accessibility.push(self.snapshot());
    }

    /// Show a persistent status message (stays until explicitly cleared or replaced by a
    /// user's action), drawn with an "Error: " prefix and logged at `error`, so the terminal
    /// or the browser's console carries it too.
    pub fn show_error(&mut self, message: impl Into<String>) {
        self.show_linked_error(message, None);
    }

    /// [`Self::show_error`], with the request a click on the message files while it shows.
    pub fn show_linked_error(&mut self, message: impl Into<String>, link: Option<OpenRequest>) {
        let message = message.into();
        log::error!("{message}");
        self.message = Some(message);
        self.message_timer = 0.0;
        self.message_persistent = true;
        self.link = link;
        self.copy_feedback = None;
        self.revision = self.revision.wrapping_add(1);
        let snapshot = self.snapshot();
        self.pending_errors.push(snapshot.clone());
        self.pending_accessibility.push(snapshot);
    }

    /// Acknowledge a copy without replacing the message or its link.
    pub fn show_copy_success(&mut self) {
        self.copy_feedback = Some(CopyFeedback::Copied);
    }

    /// Report a refused copy on the button, so a retry still copies the original message.
    pub fn show_copy_failure(&mut self, error: impl Into<String>) {
        let error = error.into();
        log::error!("Copy failed: {error}");
        self.copy_feedback = Some(CopyFeedback::Failed(error));
    }

    /// A message the editor shows by itself rather than for a user's action: it never
    /// displaces an error, which the user has not yet read.
    pub fn show_notice(&mut self, message: impl Into<String>) {
        if self.is_showing_error() {
            log::info!("{}", message.into());
            return;
        }
        self.show_message(message);
    }

    /// The text the bar draws: the message, an error's with its "Error: " prefix; `None`
    /// while it says nothing.
    pub fn shown_text(&self) -> Option<String> {
        let message = self.message.as_deref()?;
        Some(if self.message_persistent {
            format!("Error: {message}")
        } else {
            message.to_string()
        })
    }

    /// The text, severity and revision a host announces. Repeated identical messages carry
    /// different revisions so a screen reader can announce each refusal.
    pub fn snapshot(&self) -> StatusText {
        StatusText {
            revision: self.revision,
            text: self.shown_text().unwrap_or_default(),
            error: self.is_showing_error(),
        }
    }

    /// Drain errors waiting for a host's accessibility mirror, in emission order. Replacing
    /// or clearing the bar does not discard an error the host has not received.
    pub fn take_pending_errors(&mut self) -> Vec<StatusText> { std::mem::take(&mut self.pending_errors) }

    /// Drain all status messages and errors awaiting the UI accessibility feed without
    /// starving `take_pending_errors` for the web Copy/error mirror.
    pub fn take_accessibility_events(&mut self) -> Vec<StatusText> { std::mem::take(&mut self.pending_accessibility) }

    /// Clear the current status message.
    pub fn clear_message(&mut self) {
        self.message = None;
        self.message_timer = 0.0;
        self.message_persistent = false;
        self.link = None;
        self.copy_feedback = None;
        self.revision = self.revision.wrapping_add(1);
        self.pending_accessibility.push(self.snapshot());
    }

    /// What a click on the shown message opens, if it names a file.
    pub fn link(&self) -> Option<&OpenRequest> {
        self.link.as_ref()
    }

    /// Show the canvas Copy button only when this host owns a clipboard.
    pub fn set_copy_available(&mut self, available: bool) {
        self.copy_available = available;
    }

    /// The message's tooltip: the whole text when it was `ellipsized`, then, for a linked
    /// error, what a click opens, naming the file and the line.
    fn message_tooltip(&self, ellipsized: bool) -> Option<String> {
        let whole = self.shown_text()?;
        let hint = self.link.as_ref().map(|link| format!("Click to open {}", describe_request(link)));
        match (ellipsized, hint) {
            (true, Some(hint)) => Some(format!("{whole} — {hint}")),
            (true, None) => Some(whole),
            (false, hint) => hint,
        }
    }

    /// Get the current message, if any.
    pub fn message(&self) -> Option<&str> {
        self.message.as_deref()
    }

    /// Whether the bar is showing an error, which stays until cleared. A
    /// hover hint must not write over it: `show_message` would clear the
    /// persistence along with the text.
    pub fn is_showing_error(&self) -> bool {
        self.message_persistent && self.message.is_some()
    }

    /// Update runtime stats.
    pub fn update_stats(&mut self, entity_count: usize, fps: f32) {
        self.stats.entity_count = entity_count;
        self.stats.fps = fps;
    }

    /// Tick the message timer. Call once per frame with delta time.
    pub fn update(&mut self, delta_time: f32) {
        if !self.message_persistent && self.message.is_some() {
            self.message_timer -= delta_time;
            if self.message_timer <= 0.0 {
                self.message = None;
                self.message_timer = 0.0;
                self.revision = self.revision.wrapping_add(1);
            }
        }
    }

    /// Render the status bar at the bottom of the given `window_size`. Returns the open or
    /// copy request a click filed this frame. Every click goes through the ui's interaction,
    /// so a dialog's scrim or an open menu blocks it.
    pub fn render(
        &self,
        ui: &mut UIContext,
        window_size: Vec2,
        theme: &EditorTheme,
    ) -> Option<StatusBarAction> {
        let bar = Rect::new(0.0, window_size.y - STATUS_BAR_HEIGHT, window_size.x, STATUS_BAR_HEIGHT);

        // Background
        ui.rect(bar, theme.status_bar_bg);

        // Top separator so the bar reads as chrome
        ui.line(
            Vec2::new(bar.x, bar.y),
            Vec2::new(bar.x + bar.width, bar.y),
            theme.border_subtle,
            1.0,
        );

        let padding = crate::layout::PADDING;
        let font_size = theme.fonts.small;
        let measure = |text: &str| ui.measure_text_styled(text, font_size).x;

        let shown_message = self.shown_text();
        let status_text = shown_message.as_deref().unwrap_or("Ready");
        let status_color = if self.message_persistent {
            theme.status_error
        } else {
            theme.text_secondary
        };
        let stats_text = format!(
            "Objects: {} | FPS: {:.0}",
            self.stats.entity_count,
            self.stats.fps,
        );
        let version_left = bar.right() - padding - measure(&self.version);
        let copy_label = match &self.copy_feedback {
            Some(CopyFeedback::Copied) => "Copied",
            Some(CopyFeedback::Failed(_)) => "Copy failed",
            None => "Copy",
        };
        let copy_bounds = self.message.as_ref().filter(|_| self.copy_available).map(|_| {
            let width = measure(copy_label) + 2.0 * padding;
            Rect::new(version_left - padding - width, bar.y + 2.0, width, bar.height - 4.0)
        });
        let message_right = copy_bounds.as_ref().map_or(version_left, |bounds| bounds.x) - padding;
        let stats_width = measure(&stats_text);
        let stats_bounds = Rect::new(message_right - padding - stats_width, bar.y, stats_width, bar.height);
        // An error cut short loses the words that say what to do, so the stats step aside
        // while a long one shows, and only a message longer than its room is shortened.
        let stats_fit = bar.x + 2.0 * padding + measure(status_text) <= stats_bounds.x;
        let message_right = if stats_fit { stats_bounds.x } else { message_right };
        let message_room = (message_right - bar.x - 2.0 * padding).max(0.0);
        let shown = crate::row_layout::ellipsize(status_text, message_room, measure);
        let shown_width = measure(&shown);
        let message_bounds = Rect::new(bar.x, bar.y, message_room + padding, bar.height);
        ui.label_in_bounds_styled(&shown, message_bounds, ui::TextAlign::Left, status_color, font_size, padding);
        // The text's own rect, not the message's room, which runs under the stats: the
        // tooltip says what a click does, so it must not show where a click does nothing.
        let text_bounds = Rect::new(bar.x, bar.y, shown_width + 2.0 * padding, bar.height);
        let clicked = self.link.as_ref().and_then(|link| {
            let result = ui.interact(ui::WidgetId::hashed("status_bar_link"), text_bounds, true);
            if matches!(result.state, ui::WidgetState::Hovered | ui::WidgetState::Active) {
                ui.request_cursor(ui::CursorIcon::Pointer);
            }
            result.clicked.then(|| link.clone())
        });
        let copy_clicked = copy_bounds.is_some_and(|bounds| ui.button("status_bar_copy", copy_label, bounds));
        if let (Some(bounds), Some(CopyFeedback::Failed(reason))) = (copy_bounds, &self.copy_feedback) {
            ui.tooltip(bounds, &format!("Copy failed: {reason} — activate to retry"));
        }
        if let Some(tooltip) = self.message_tooltip(shown != status_text) {
            ui.tooltip(text_bounds, &tooltip);
        }
        if stats_fit {
            ui.label_in_bounds_styled(&stats_text, stats_bounds, ui::TextAlign::Left, theme.text_secondary, font_size, 0.0);
        }
        ui.label_in_bounds_styled(&self.version, bar, ui::TextAlign::Right, theme.text_muted, font_size, padding);

        if copy_clicked {
            shown_message.map(StatusBarAction::Copy)
        } else {
            clicked.map(StatusBarAction::Open)
        }
    }
}

/// A request as the tooltip names it: the file, and its line when it has one.
fn describe_request(request: &OpenRequest) -> String {
    match request.location {
        Location::Line { line, .. } => format!("{} at line {line}", request.path.display()),
        _ => request.path.display().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Message lifetime: a plain message clears itself after
    /// `MESSAGE_TIMEOUT`, a newer message restarts the clock, and an error
    /// stays until the host clears it explicitly.
    #[test]
    fn test_message_auto_clears_but_an_error_persists_until_cleared() {
        let mut bar = StatusBar::new();

        bar.show_message("Saved");
        bar.update(MESSAGE_TIMEOUT - 1.0);
        assert_eq!(bar.message(), Some("Saved"), "still inside the timeout");
        bar.update(1.0);
        assert_eq!(bar.message(), None, "cleared once the timeout elapses");

        bar.show_message("First");
        bar.update(MESSAGE_TIMEOUT - 1.0);
        bar.show_message("Second");
        bar.update(MESSAGE_TIMEOUT - 1.0);
        assert_eq!(bar.message(), Some("Second"), "a new message restarts the timer");
        bar.update(1.0);
        assert_eq!(bar.message(), None);

        bar.show_error("Failed to save");
        bar.update(MESSAGE_TIMEOUT * 100.0);
        assert_eq!(bar.message(), Some("Failed to save"), "errors never time out");
        bar.clear_message();
        assert_eq!(bar.message(), None, "an explicit clear removes the error");
        bar.show_message("Next");
        bar.update(MESSAGE_TIMEOUT);
        assert_eq!(bar.message(), None, "clearing an error does not leave persistence sticky");
    }

    /// The texts a frame drew, for the layout tests below.
    fn drawn(ui: &UIContext) -> Vec<String> {
        ui.draw_list()
            .commands()
            .iter()
            .filter_map(|command| match command {
                ui::DrawCommand::TextPlaceholder { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    /// A long message keeps its words: the stats step aside for it rather than draw over
    /// it, and a short one leaves them where they were.
    #[test]
    fn test_a_long_message_moves_the_stats_aside_and_a_short_one_keeps_them() {
        let theme = EditorTheme::default();
        let input = input::InputHandler::new();
        let window = Vec2::new(900.0, 720.0);
        for (message, stats_drawn) in [
            ("Saved", true),
            ("Song save failed: the song has no provenance: a song needs its author and license before it is saved", false),
        ] {
            let mut bar = StatusBar::new();
            bar.show_error(message);
            let mut ui = UIContext::new();
            ui.begin_frame(&input, window);
            bar.render(&mut ui, window, &theme);
            let texts = drawn(&ui);
            ui.end_frame();
            let shown = format!("Error: {message}");
            assert!(texts.contains(&shown), "the whole message is drawn: {texts:?}");
            assert_eq!(texts.iter().any(|text| text.starts_with("Objects:")), stats_drawn, "{message}");
        }
    }

    /// An error is told from a message by more than its colour — the drawn text carries
    /// "Error: " and the amber token — while the stored message keeps the caller's words;
    /// the editor's own notices leave it in place, and a user's next action replaces it.
    #[test]
    fn test_an_error_is_prefixed_amber_and_held_against_notices_but_not_against_a_users_action() {
        let theme = EditorTheme::default();
        let input = input::InputHandler::new();
        let window = Vec2::new(1280.0, 720.0);
        let mut bar = StatusBar::new();
        bar.show_error("Play could not start the song");
        assert_eq!(bar.message(), Some("Play could not start the song"));
        assert_eq!(bar.shown_text().as_deref(), Some("Error: Play could not start the song"));

        let mut ui = UIContext::new();
        ui.begin_frame(&input, window);
        bar.render(&mut ui, window, &theme);
        let amber = ui.draw_list().commands().iter().any(|command| {
            matches!(command, ui::DrawCommand::TextPlaceholder { text, color, .. }
                if text == "Error: Play could not start the song" && *color == theme.status_error)
        });
        ui.end_frame();
        assert!(amber, "the error is drawn prefixed, in the status error colour");

        bar.show_notice("API batch committed by Play");
        assert_eq!(bar.message(), Some("Play could not start the song"), "a notice never displaces an error");
        bar.show_message("Saved");
        assert_eq!(bar.shown_text().as_deref(), Some("Saved"), "a user's action replaces it");
        bar.show_notice("Snapshot warning");
        assert_eq!(bar.message(), Some("Snapshot warning"), "with no error a notice shows like any message");
    }

    fn paddle_at_line_12() -> OpenRequest {
        OpenRequest { path: "scripts/paddle.rhai".into(), location: Location::Line { line: 12, column: None } }
    }

    /// A press then a release on the message, through the ui's interaction; returns what
    /// the release frame's render reported and the pointer it asked for while hovered.
    fn click_message(bar: &StatusBar) -> (Option<OpenRequest>, ui::CursorIcon) {
        let theme = EditorTheme::default();
        let mut input = input::InputHandler::new();
        let mut ui = UIContext::new();
        let on_message = Vec2::new(12.0, crate::test_support::WINDOW.y - STATUS_BAR_HEIGHT / 2.0);
        let window = crate::test_support::WINDOW;
        let (_, action) =
            crate::test_support::click_through(&mut ui, &mut input, on_message, |ui| bar.render(ui, window, &theme));
        let clicked = action.and_then(|action| match action {
            StatusBarAction::Open(request) => Some(request),
            StatusBarAction::Copy(_) => None,
        });
        let cursor = crate::test_support::move_to(&mut ui, &mut input, on_message, |ui| {
            bar.render(ui, window, &theme);
            ui.requested_cursor()
        });
        (clicked, cursor)
    }

    fn click_copy(bar: &StatusBar) -> Option<StatusBarAction> {
        let theme = EditorTheme::default();
        let window = crate::test_support::WINDOW;
        let mut measuring_ui = UIContext::new();
        let input = input::InputHandler::new();
        measuring_ui.begin_frame(&input, window);
        let version_width = measuring_ui.measure_text_styled("v0.1.0", theme.fonts.small).x;
        let copy_width = measuring_ui.measure_text_styled("Copy", theme.fonts.small).x + 2.0 * crate::layout::PADDING;
        measuring_ui.end_frame();
        let on_copy = Vec2::new(
            window.x - 2.0 * crate::layout::PADDING - version_width - copy_width / 2.0,
            window.y - STATUS_BAR_HEIGHT / 2.0,
        );
        let mut input = input::InputHandler::new();
        let mut ui = UIContext::new();
        let (_, action) =
            crate::test_support::click_through(&mut ui, &mut input, on_copy, |ui| bar.render(ui, window, &theme));
        action
    }

    #[test]
    fn the_copy_button_reports_the_full_shown_text() {
        let mut bar = StatusBar::new();
        bar.show_linked_error("scripts/paddle.rhai:12: [Syntax] expected ';'", Some(paddle_at_line_12()));
        assert_eq!(
            click_copy(&bar),
            Some(StatusBarAction::Copy("Error: scripts/paddle.rhai:12: [Syntax] expected ';'".to_string()))
        );
        assert_eq!(click_message(&bar).0, Some(paddle_at_line_12()), "the error's own click still opens its file");

        bar.show_message("Saved");
        assert_eq!(click_copy(&bar), Some(StatusBarAction::Copy("Saved".to_string())));
        bar.clear_message();
        assert_eq!(click_copy(&bar), None, "Ready has no message to copy");
        bar.show_error("Preview failed");
        bar.set_copy_available(false);
        assert_eq!(click_copy(&bar), None, "a host with its own DOM control hides the canvas button");
    }

    #[test]
    fn a_click_on_a_linked_error_reports_its_request_and_on_anything_else_nothing() {
        let mut bar = StatusBar::new();
        bar.show_linked_error("scripts/paddle.rhai:12: [Syntax] expected ';'", Some(paddle_at_line_12()));
        assert_eq!(click_message(&bar), (Some(paddle_at_line_12()), ui::CursorIcon::Pointer));

        bar.show_error("Failed to save");
        assert_eq!(click_message(&bar).0, None, "an unlinked error opens nothing");
        bar.show_message("Saved");
        assert_eq!(click_message(&bar), (None, ui::CursorIcon::Default), "nor does a plain message");
    }

    #[test]
    fn a_message_replacing_a_linked_error_drops_its_link() {
        let mut bar = StatusBar::new();
        bar.show_linked_error("scripts/paddle.rhai:12: [Syntax] expected ';'", Some(paddle_at_line_12()));
        bar.show_notice("API batch committed by Play");
        assert_eq!(bar.link(), Some(&paddle_at_line_12()), "a notice leaves the error and its link");
        bar.show_message("Saved");
        assert_eq!(bar.link(), None, "a click on \"Saved\" never opens a stale script");
        bar.show_linked_error("again", Some(paddle_at_line_12()));
        bar.show_error("Failed to save");
        assert_eq!(bar.link(), None, "an unlinked error drops it too");
    }

    /// Rest the pointer at `point` past the tooltip's delay; the text the tooltip band draws.
    fn tooltip_resting_at(bar: &StatusBar, point: Vec2) -> Vec<String> {
        let theme = EditorTheme::default();
        let window = crate::test_support::WINDOW;
        let mut input = input::InputHandler::new();
        let mut ui = UIContext::new();
        input.mouse_mut().update_position(point.x, point.y);
        for _ in 0..10 {
            ui.begin_frame_dt(&input, window, 0.1);
            bar.render(&mut ui, window, &theme);
            ui.end_frame();
            input.update();
        }
        let band = ui::UiLayer::Tooltip.depth_base()..ui::UiLayer::DragGhost.depth_base();
        ui.draw_list()
            .commands()
            .iter()
            .filter(|command| band.contains(&command.depth()))
            .filter_map(|command| match command {
                ui::DrawCommand::TextPlaceholder { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_click_to_open_tooltip_shows_over_the_message_and_not_over_the_stats_beside_it() {
        let mut bar = StatusBar::new();
        bar.show_linked_error("scripts/paddle.rhai:12: [Syntax] expected ';'", Some(paddle_at_line_12()));
        let y = crate::test_support::WINDOW.y - STATUS_BAR_HEIGHT / 2.0;
        let on_message = tooltip_resting_at(&bar, Vec2::new(12.0, y));
        assert!(on_message.iter().any(|text| text.contains("Click to open scripts/paddle.rhai at line 12")), "{on_message:?}");
        let on_stats = tooltip_resting_at(&bar, Vec2::new(crate::test_support::WINDOW.x / 2.0, y));
        assert!(on_stats.is_empty(), "a click on the stats opens nothing, so no tooltip says it does: {on_stats:?}");
    }

    #[test]
    fn the_tooltip_names_the_file_and_line_after_the_whole_text_when_shortened() {
        let mut bar = StatusBar::new();
        bar.show_linked_error("scripts/paddle.rhai:12: [Syntax] expected ';'", Some(paddle_at_line_12()));
        assert_eq!(bar.message_tooltip(false).as_deref(), Some("Click to open scripts/paddle.rhai at line 12"));
        assert_eq!(
            bar.message_tooltip(true).as_deref(),
            Some("Error: scripts/paddle.rhai:12: [Syntax] expected ';' — Click to open scripts/paddle.rhai at line 12")
        );
        bar.show_error("Failed to save");
        assert_eq!(bar.message_tooltip(false), None, "an unlinked message that fits needs none");
    }
}
