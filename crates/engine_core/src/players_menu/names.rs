//! Preserve the body font for names and small seat numbers in themed locales.
use crate::contexts::GameContext;
use ui::{Color, Rect, TextAlign, UIContext};

/// A body face from this game's own UI, kept across locale changes.
#[derive(Clone, Copy, Default)]
pub struct PlayerFont(Option<ui::FontHandle>);

impl PlayerFont {
    /// Capture the default after the game has loaded its own font in init.
    pub fn capture(ui: &UIContext) -> Self {
        Self(ui.default_font())
    }

    /// The saved face, for text drawn beside the active one.
    pub fn handle(self) -> Option<ui::FontHandle> {
        self.0
    }

    /// Draw with the saved face, then restore the active locale or editor font.
    pub fn draw(self, ctx: &mut GameContext, draw: impl FnOnce(&mut GameContext)) {
        let (Some(body), Some(previous)) = (self.0, ctx.ui.default_font()) else {
            return draw(ctx);
        };
        ctx.ui.set_default_font(body);
        draw(ctx);
        ctx.ui.set_default_font(previous);
    }
}

/// Fit the private text returned by [super::Wardrobe::label] in a HUD row at
/// least 16 points tall. Draw a seat marker independently of the name.
pub fn draw_name(ui: &mut UIContext, label: &str, bounds: Rect, align: TextAlign, color: Color) {
    let width = bounds.width - 4.;
    if width <= 0. {
        return;
    }
    let (text, size) = fit_label(ui, label, width, 16., Label::Identity);
    if !text.is_empty() && ui.measure_text_styled(&text, size).x <= width {
        ui.label_in_bounds_styled(&text, bounds, align, color, size, 2.);
    }
}

pub(super) enum Label {
    Identity,
    Ordinary,
}

/// The header and selected row can include the seat, a nickname and arrows.
/// Keep the profile number on screen when two names have the same prefix.
/// Parentheses cannot occur in a nickname.
pub(super) fn fit_label(
    ui: &UIContext,
    text: &str,
    width: f32,
    preferred: f32,
    kind: Label,
) -> (String, f32) {
    let natural = ui.measure_text_styled(text, preferred).x;
    if natural <= width {
        return (text.to_owned(), preferred);
    }
    let size = (preferred * width / natural.max(1.)).clamp(preferred.min(13.), preferred);
    let measure = |candidate: &str| ui.measure_text_styled(candidate, size).x;
    if measure(text) <= width {
        return (text.to_owned(), size);
    }
    if let Label::Ordinary = kind {
        return (ui::ellipsize(text, width, measure), size);
    }
    if let Some(start) = text.rfind(" (") {
        let (prefix, suffix) = text.split_at(start);
        let number = suffix.trim_end_matches("  >").trim_start();
        if number
            .strip_prefix('(')
            .and_then(|value| value.strip_suffix(')'))
            .is_some_and(|digits| digits.parse::<u32>().is_ok())
        {
            let fit = ui::ellipsize(prefix, width, |name| measure(&format!("{name}{suffix}")));
            let short = format!("{fit}{suffix}");
            if measure(&short) <= width {
                return (short, size);
            }
            if measure(number) <= width {
                return (number.to_owned(), size);
            }
            return (String::new(), size);
        }
    }
    (ui::ellipsize(text, width, measure), size)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{game::Game, game_config::GameConfig, test_support::GameHarness};
    const BODY: &[u8] = include_bytes!("../../../../examples/assets/fonts/font.ttf");
    const DISPLAY: &[u8] =
        include_bytes!("../../../../examples/assets/fonts/BlackSamsGold-ej5e.ttf");
    struct Demo;
    impl Game for Demo {
        fn update(&mut self, _: &mut GameContext) {}
    }

    #[test]
    fn drawing_with_the_body_font_restores_the_locale_and_handles_no_font() {
        let mut run = GameHarness::new(Demo, GameConfig::new("Name cards"));
        run.context(|_, ctx| {
            let none = PlayerFont::capture(ctx.ui);
            let mut calls = 0;
            none.draw(ctx, |_| calls += 1);
            assert_eq!(calls, 1);
            let body = ctx.ui.load_font(BODY).unwrap();
            ctx.ui.set_default_font(body);
            let saved = PlayerFont::capture(ctx.ui);
            let display = ctx.ui.load_font(DISPLAY).unwrap();
            ctx.ui.set_default_font(display);
            saved.draw(ctx, |ctx| {
                assert_eq!(ctx.ui.default_font(), Some(body));
                draw_name(
                    ctx.ui,
                    "Éloïse (2)",
                    Rect::new(2., 2., 200., 16.),
                    TextAlign::Left,
                    Color::WHITE,
                );
                let Some(ui::DrawCommand::Text { data, .. }) = ctx.ui.draw_list().commands().last()
                else {
                    panic!("name draws")
                };
                assert_eq!(data.font_id, body.id);
                assert_eq!(data.text, "Éloïse (2)");
            });
            assert_eq!(ctx.ui.default_font(), Some(display));
            none.draw(ctx, |ctx| assert_eq!(ctx.ui.default_font(), Some(display)));
            ctx.ui.set_default_font(body);
            saved.draw(ctx, |ctx| assert_eq!(ctx.ui.default_font(), Some(body)));
            assert_eq!(ctx.ui.default_font(), Some(body));
        });
    }

    #[test]
    fn words_that_start_small_are_cut_short_and_never_grow() {
        let mut ui = UIContext::new();
        let font = ui.load_font(BODY).unwrap();
        ui.set_default_font(font);
        for preferred in [11., 12.9, 13., 18.] {
            let (shown, size) = fit_label(&ui, "Aquamarine", 13., preferred, Label::Ordinary);
            assert!(size <= preferred, "{preferred}: {shown} at {size}");
        }
    }

    #[test]
    fn equipment_with_a_number_retains_its_descriptive_prefix() {
        let mut ui = UIContext::new();
        ui.load_font(BODY).unwrap();
        let label = "Houndstooth (2)";
        let (gear, _) = fit_label(&ui, label, 65., 17., Label::Ordinary);
        let (profile, _) = fit_label(&ui, label, 65., 17., Label::Identity);
        assert!(gear.starts_with('H') && gear.ends_with('…'));
        assert!(profile.ends_with("(2)"));
    }

    #[test]
    fn a_long_name_keeps_its_number_in_the_heading_profile_row_and_hud() {
        let mut ui = UIContext::new();
        ui.load_font(BODY).unwrap();
        for label in [
            "Players     P2  WWWWWWWWWWWWWWWW (2)",
            "<  P1  WWWWWWWWWWWWWWWW (1)  >",
            "WWW WWW WWW WWWW (4294967294)",
        ] {
            let id = label.split_once('(').unwrap().1.split_once(')').unwrap().0;
            for width in [115., 180., 220., 480.] {
                let (shown, size) = fit_label(&ui, label, width, 17., Label::Identity);
                assert!(shown.contains(&format!("({id})")));
                assert!(ui.measure_text_styled(&shown, size).x <= width);
                assert!(size >= 13.);
                if width == 480. {
                    assert_eq!(label, shown);
                }
            }
        }
        let (ordinary, _) = fit_label(&ui, "Gear (unavailable)", 85., 17., Label::Ordinary);
        assert!(ordinary.ends_with('…'));
        assert!(fit_label(&ui, "Max (1)", 10., 16., Label::Identity)
            .0
            .is_empty());
        draw_name(
            &mut ui,
            "Max (1)",
            Rect::new(0., 0., 10., 16.),
            TextAlign::Left,
            Color::WHITE,
        );
        assert!(ui.draw_list().commands().is_empty());
    }
}
