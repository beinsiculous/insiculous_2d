//! Seat numbers follow two moving actors, even if their outfits match exactly.
use glam::Vec2;
use ui::{Color, Rect, TextAlign, UIContext};

const SIZE: Vec2 = Vec2::new(26., 18.);
const MARGIN: f32 = 2.;
const GAP: f32 = SIZE.x + MARGIN;
const LETTERS: Color = Color::new(1., 0.97, 0.87, 1.);
const BACKGROUND: Color = Color::new(0.08, 0.06, 0.12, 0.94);
const FONT_SIZE: f32 = 15.;

/// Give each active seat a plate above its sprite, or below near the top edge.
/// Pass actor centers in the same top-left, Y-down coordinates as the area
/// available to the labels. Exclude the score bar from that area. Use the
/// greatest distance from the center to the art in any pose for `reach`.
///
/// A center can cross the edge while wrapping. Omit a seat once it despawns.
/// The layout reserves horizontal space to slide past the other actor and
/// its plate. It needs a field at least `112 + 2 * reach` units wide and
/// `40 + 2 * reach` tall. Smaller fields return no plates.
pub fn layout(area: Rect, actors: [Option<Vec2>; 2], reach: f32) -> [Option<Rect>; 2] {
    let clearance = reach + SIZE.x * 0.5 + MARGIN;
    let lift = reach + SIZE.y * 0.5 + MARGIN;
    if !(area.position().is_finite()
        && area.size().is_finite()
        && reach >= 0.
        && area.width >= SIZE.x + 2. * (clearance + GAP)
        && area.height >= SIZE.y + 2. * lift)
    {
        return [None; 2];
    }
    let top = area.top() + SIZE.y * 0.5;
    let bottom = area.bottom() - SIZE.y * 0.5;
    let actors = actors.map(|actor| actor.filter(|point| point.is_finite()));
    let initial = actors.map(|actor| {
        let point = actor?;
        let above = point.y - lift;
        Some(Vec2::new(
            point
                .x
                .clamp(area.left() + SIZE.x * 0.5, area.right() - SIZE.x * 0.5),
            if above < top {
                (point.y + lift).max(top)
            } else {
                above.min(bottom)
            },
        ))
    });
    let ([Some(one), Some(two)], [Some(first), Some(second)]) = (actors, initial) else {
        return initial.map(|center| center.map(|point| Rect::centered(point, SIZE)));
    };
    let actors = [one, two];
    let mut centers = [first, second];
    if (first.y - second.y).abs() < SIZE.y + MARGIN && (first.x - second.x).abs() < GAP {
        let left = usize::from(actors[0].x > actors[1].x);
        let middle = ((first.x + second.x) * 0.5).clamp(area.left() + GAP, area.right() - GAP);
        centers[left].x = middle - GAP * 0.5;
        centers[1 - left].x = middle + GAP * 0.5;
    }
    // A plate can cross the other actor during a vertical pass. Switch
    // sides, or slide clear of both that actor and its plate at a seam.
    for [index, other] in [[0, 1], [1, 0]] {
        let partner = actors[other];
        let neighbor = centers[other];
        let center = &mut centers[index];
        if !Rect::centered(*center, SIZE)
            .expand(reach)
            .contains(partner)
        {
            continue;
        }
        let alternate = 2. * actors[index].y - center.y;
        if (top..=bottom).contains(&alternate)
            && ((alternate - neighbor.y).abs() >= SIZE.y + MARGIN
                || (center.x - neighbor.x).abs() >= GAP)
        {
            center.y = alternate;
        } else {
            // Keep the plate level with its owner. A subpixel change in the
            // order of two nearly stacked actors must not swap sides.
            let owner = actors[index];
            let min_x = area.left() + SIZE.x * 0.5;
            let max_x = area.right() - SIZE.x * 0.5;
            let left = (partner.x - clearance).min(neighbor.x - GAP);
            let right = (partner.x + clearance).max(neighbor.x + GAP);
            let prefer_left = if (owner.x - partner.x).abs() < SIZE.x * 0.5 {
                index == 0
            } else {
                owner.x < partner.x
            };
            let slide_left = left >= min_x && (right > max_x || prefer_left);
            center.x = if slide_left { left } else { right };
            let beside = if slide_left {
                left.min(owner.x - clearance)
            } else {
                right.max(owner.x + clearance)
            };
            // Keep vertical clearance if this flank is too narrow.
            if (min_x..=max_x).contains(&beside) {
                *center = Vec2::new(beside, owner.y.clamp(top, bottom));
            }
        }
    }
    centers.map(|center| Some(Rect::centered(center, SIZE)))
}

/// Draw in UI points with the current font. Map both plates through the same
/// viewport transform as the actors. A host with fixed lanes can supply its
/// own rectangles instead of calling [layout].
pub fn draw(ui: &mut UIContext, plates: [Option<Rect>; 2]) {
    draw_labels(ui, plates, [("P1", LETTERS), ("P2", LETTERS)]);
}

/// [`draw`] with the code and color each of the two local players goes by.
pub fn draw_seats(ui: &mut UIContext, plates: [Option<Rect>; 2], identities: &crate::players::SeatIdentities) {
    let players = [input::PlayerId::P1, input::PlayerId::P2];
    let labels = players.map(|player| identities.label(player));
    let colors = players.map(|player| identities.color(player).color());
    draw_labels(ui, plates, [(&labels[0], colors[0]), (&labels[1], colors[1])]);
}

/// [`draw`] with each player's own label and color, shrunk to its plate when it is long.
pub fn draw_labels(ui: &mut UIContext, plates: [Option<Rect>; 2], labels: [(&str, Color); 2]) {
    let density = ui.pixels_per_point();
    for ((label, color), plate) in labels.into_iter().zip(plates) {
        let Some(bounds) = plate else { continue };
        let scale = (bounds.height / SIZE.y).min(bounds.width / SIZE.x);
        if scale > 0. {
            ui.rect(bounds, BACKGROUND);
            // Fractional motion must not change how the small digits sample.
            let origin = (bounds.position() * density).round() / density;
            let size = FONT_SIZE * scale;
            let room = bounds.width - 2. * scale;
            let size = size * (room / ui.measure_text_styled(label, size).x.max(1.)).min(1.);
            ui.label_in_bounds_styled(
                label,
                Rect::from_pos_size(origin, bounds.size()),
                TextAlign::Center,
                color,
                size,
                0.,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_digits_keep_the_same_pixel_alignment_during_subpixel_motion() {
        let position = |offset: f32| {
            let mut ui = UIContext::new();
            ui.set_pixels_per_point(1.5);
            draw(
                &mut ui,
                [Some(Rect::new(8. + offset, 12. + offset, 26., 18.)), None],
            );
            ui.draw_list()
                .commands()
                .iter()
                .find_map(|command| match command {
                    ui::DrawCommand::TextPlaceholder { position, .. } => Some(*position),
                    _ => None,
                })
                .unwrap()
        };
        assert_eq!(position(0.), position(0.3));
        assert!((position(0.5) - position(0.)).abs_diff_eq(Vec2::ONE, 0.0001));
    }

    #[test]
    fn an_edge_does_not_reverse_the_order_of_adjacent_seats() {
        let area = Rect::new(0., 0., 800., 600.);
        let [one, two] = layout(
            area,
            [Some(Vec2::new(7., 30.)), Some(Vec2::new(2., 30.))],
            16.,
        )
        .map(Option::unwrap);
        assert!(two.right() < one.left());
    }

    #[test]
    fn second_seat_keeps_its_number_without_the_first_actor() {
        let mut ui = UIContext::new();
        let area = Rect::new(15., 24., 420., 320.);
        let plates = layout(area, [None, Some(area.center())], 20.);
        draw(&mut ui, plates);
        let labels: Vec<_> = ui
            .draw_list()
            .commands()
            .iter()
            .filter_map(|command| match command {
                ui::DrawCommand::TextPlaceholder { text, .. } => Some(text.as_str()),
                ui::DrawCommand::Text { data, .. } => Some(data.text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(labels, ["P2"]);
    }

    #[test]
    fn a_vertical_pass_leaves_both_players_and_both_plates_clear() {
        let area = Rect::new(12., 46., 480., 300.);
        for reach in [16., 24., 30., 48.] {
            for x in [area.left(), area.center().x, area.right()] {
                for y in [area.top(), area.center().y, area.bottom()] {
                    for step in -64..=64 {
                        let one = Vec2::new(x, y);
                        let two = Vec2::new(x, y + step as f32);
                        let [first, second] =
                            layout(area, [Some(one), Some(two)], reach).map(Option::unwrap);
                        let distance = (first.center() - second.center()).abs();
                        assert!(distance.x >= SIZE.x || distance.y >= SIZE.y);
                        for plate in [first, second] {
                            assert!(plate.left() >= area.left() && plate.right() <= area.right());
                            assert!(plate.top() >= area.top() && plate.bottom() <= area.bottom());
                            assert!(!plate.expand(reach).contains(one));
                            assert!(!plate.expand(reach).contains(two));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn stacked_actors_at_an_edge_keep_each_plate_by_its_owner() {
        let area = Rect::new(12., 46., 480., 300.);
        for (first, second) in [(330., 289.), (101., 60.)] {
            for offset in [-0.1, 0., 0.1] {
                let actors = [Vec2::new(252., first), Vec2::new(252. + offset, second)];
                let plates = layout(area, actors.map(Some), 30.).map(Option::unwrap);
                for (index, plate) in plates.into_iter().enumerate() {
                    let center = plate.center();
                    assert!(center.distance(actors[index]) < center.distance(actors[1 - index]));
                }
                if first > area.center().y {
                    assert!(plates[0].right() < actors[0].x);
                } else {
                    assert!(plates[1].left() > actors[1].x);
                }
            }
        }
    }

    #[test]
    fn a_missing_seat_leaves_the_other_on_its_own_centerline() {
        let area = Rect::new(0., 46., 800., 554.);
        let point = Vec2::new(400., 300.);
        let expected = Some(Rect::centered(Vec2::new(400., 259.), SIZE));
        assert_eq!(layout(area, [Some(point), None], 30.), [expected, None]);
        assert_eq!(layout(area, [None, Some(point)], 30.), [None, expected]);
        assert_eq!(layout(area, [None; 2], 30.), [None; 2]);
        assert_eq!(
            layout(Rect::new(0., 0., 18., 35.), [Some(point); 2], 30.),
            [None; 2]
        );
    }

    #[test]
    fn coincident_players_keep_their_numbers_in_order_at_each_corner() {
        let area = Rect::new(40., 76., 720., 500.);
        for point in [
            area.center(),
            Vec2::new(25., 46.),
            Vec2::new(783., 54.),
            Vec2::new(12., 590.),
            Vec2::new(790., 598.),
        ] {
            let [one, two] = layout(area, [Some(point); 2], 30.).map(Option::unwrap);
            assert!(one.right() < two.left());
            for marker in [one, two] {
                assert!(marker.left() >= area.left() && marker.right() <= area.right());
                assert!(marker.top() >= area.top() && marker.bottom() <= area.bottom());
                assert!(!marker.expand(30.).contains(point));
            }
        }
    }
}
