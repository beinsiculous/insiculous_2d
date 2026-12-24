//! Labels that show whole or not at all.
//!
//! What covers a label may be drawn after it, as a chat over an editor or a tooltip is, so
//! only the finished frame knows which labels an edge runs through.

use std::ops::Range;

use crate::{Color, Rect, TextAlign, UIContext, UiLayer};

/// A label already in the draw list, to be taken back if something drawn over it cuts it.
#[derive(Debug)]
pub(super) struct WholeLabel {
    layer: UiLayer,
    commands: Range<usize>,
    physical_bounds: Rect,
}

impl UIContext {
    /// [`label_in_bounds_styled`](Self::label_in_bounds_styled), without padding, for a hint
    /// that is better absent than in fragments: it is left out of any frame in which an
    /// opaque panel, menu or tooltip drawn over it covers part of `bounds`.
    pub fn label_whole_or_absent(&mut self, text: &str, bounds: Rect, align: TextAlign, color: Color, font_size: f32) {
        let layer = self.draw_list.current_layer();
        let start = self.draw_list.layer_len(layer);
        self.label_in_bounds_styled(text, bounds, align, color, font_size, 0.0);
        let commands = start..self.draw_list.layer_len(layer);
        self.whole_labels.push(WholeLabel { layer, commands, physical_bounds: self.to_physical(bounds) });
    }

    /// Runs before the layers flush, while each label's indices still hold. Last first, so
    /// that taking one back moves no index still to be used.
    pub(super) fn drop_cut_labels(&mut self) {
        while let Some(label) = self.whole_labels.pop() {
            if self.draw_list.is_cut_from_above(label.layer, label.commands.end, label.physical_bounds) {
                self.draw_list.remove(label.layer, label.commands);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec2;
    use input::InputHandler;

    use super::*;
    use crate::test_support::frame;
    use crate::DrawCommand;

    const BOUNDS: Rect = Rect { x: 100.0, y: 10.0, width: 50.0, height: 20.0 };
    const WINDOW: Rect = Rect { x: 0.0, y: 0.0, width: 400.0, height: 300.0 };
    const CUTTING: Rect = Rect { x: 120.0, y: 0.0, width: 280.0, height: 300.0 };

    fn texts(ui: &UIContext) -> Vec<&str> {
        ui.draw_list().commands().iter().filter_map(|command| match command {
            DrawCommand::Text { data, .. } => Some(data.text.as_str()),
            DrawCommand::TextPlaceholder { text, .. } => Some(text.as_str()),
            _ => None,
        }).collect()
    }

    fn hint(ui: &mut UIContext, text: &str) {
        ui.label_whole_or_absent(text, BOUNDS, TextAlign::Left, Color::WHITE, 12.0);
    }

    type Fill = (Rect, Color);

    const OPAQUE: Color = Color { r: 0.1, g: 0.1, b: 0.1, a: 1.0 };
    const SCRIM: Color = Color { r: 0.0, g: 0.0, b: 0.0, a: 0.45 };

    #[test]
    fn a_label_is_absent_from_the_very_frame_a_panel_drawn_after_it_cuts_it() {
        let cases: [(&str, &[Fill], bool); 8] = [
            ("an edge through the middle", &[(CUTTING, OPAQUE)], false),
            ("an edge above the middle", &[(Rect::new(50.0, 14.0, 200.0, 200.0), OPAQUE)], false),
            ("an edge below the middle", &[(Rect::new(50.0, 0.0, 200.0, 26.0), OPAQUE)], false),
            ("beside it", &[(Rect::new(150.0, 0.0, 250.0, 300.0), OPAQUE)], true),
            ("a scrim over all of it", &[(WINDOW, SCRIM)], true),
            ("a scrim's own edge", &[(CUTTING, SCRIM)], true),
            ("a dialog's panel on its scrim", &[(WINDOW, SCRIM), (CUTTING, OPAQUE)], false),
            ("none", &[], true),
        ];
        for scale in [1.0, 1.5] {
            for (name, fills, shown) in cases {
                let mut ui = UIContext::new();
                ui.set_pixels_per_point(scale);
                for (open, expected) in [(false, true), (true, shown), (false, true)] {
                    frame(&mut ui, &InputHandler::new(), |ui| {
                        ui.label_styled("before", Vec2::splat(200.0), Color::WHITE, 12.0);
                        hint(ui, "hint");
                        ui.label_styled("after", Vec2::splat(250.0), Color::WHITE, 12.0);
                        if open {
                            // One scope claims the window, as a dialog's does whatever it draws.
                            ui.begin_overlay_in(UiLayer::Modal, WINDOW);
                            for (bounds, color) in fills {
                                ui.rect(*bounds, *color);
                            }
                            ui.end_overlay();
                        }
                    });
                    let whole: &[&str] = if expected { &["before", "hint", "after"] } else { &["before", "after"] };
                    assert_eq!(texts(&ui), whole, "{name} at {scale}, open: {open}");
                }
            }
        }
    }

    #[test]
    fn a_tooltip_across_a_label_removes_it() {
        let mut ui = UIContext::new();
        let anchor = Rect::new(60.0, 0.0, 30.0, 14.0);
        let mut input = InputHandler::new();
        input.mouse_mut().update_position(80.0, 5.0);
        for _ in 0..120 {
            frame(&mut ui, &input, |ui| {
                hint(ui, "hint");
                ui.tooltip(anchor, "tip");
            });
        }
        let texts = texts(&ui);
        assert!(texts.contains(&"tip"), "the tooltip is up: {texts:?}");
        assert!(!texts.contains(&"hint"), "{texts:?}");
    }

    #[test]
    fn what_is_drawn_beneath_clipped_away_or_dragged_past_a_label_leaves_it() {
        let mut ui = UIContext::new();
        frame(&mut ui, &InputHandler::new(), |ui| {
            ui.rect(CUTTING, OPAQUE);
            hint(ui, "over its background");
            ui.push_clip_rect(Rect::new(0.0, 40.0, 400.0, 260.0));
            ui.rect(CUTTING, OPAQUE);
            ui.pop_clip_rect();
            ui.begin_overlay_in(UiLayer::DragGhost, CUTTING);
            ui.rect(CUTTING, OPAQUE);
            ui.end_overlay();
        });
        assert_eq!(texts(&ui), ["over its background"]);
        frame(&mut ui, &InputHandler::new(), |ui| {
            hint(ui, "content");
            ui.begin_overlay(WINDOW);
            hint(ui, "floating");
            ui.end_overlay();
            ui.begin_overlay_in(UiLayer::PanelChrome, CUTTING);
            ui.rect(CUTTING, OPAQUE);
            ui.end_overlay();
        });
        assert_eq!(texts(&ui), ["floating"], "chrome cuts a panel's text and lies under a floating one's");
    }

    #[test]
    fn a_frame_abandoned_before_its_end_leaves_no_label_to_take_from_the_next() {
        let mut ui = UIContext::new();
        ui.begin_frame(&InputHandler::new(), Vec2::new(400.0, 300.0));
        hint(&mut ui, "abandoned");
        frame(&mut ui, &InputHandler::new(), |ui| {
            ui.label_styled("next", Vec2::splat(200.0), Color::WHITE, 12.0);
            ui.begin_overlay(CUTTING);
            ui.rect(CUTTING, OPAQUE);
            ui.end_overlay();
        });
        assert_eq!(texts(&ui), ["next"]);
    }
}
