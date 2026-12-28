//! Where everything on a creator screen is. Drawing, taps and the arrow keys all read the same
//! rectangles. Lengths are in points, a finger's size on a phone and the game's own elsewhere.
//!
//! Held upright, the character stands over the choices. Held sideways, or in a desktop window, it
//! stands to their left. The big button is in one place on every screen.
use common::Rect;
use glam::{vec2, Vec2};

use super::{Control, Step};
use crate::players::Seat;

const GAP: f32 = 8.;
/// The smallest side a choice is given while there is room to choose.
const COMFORTABLE: f32 = 80.;
const TALLEST_CHOICE: f32 = 124.;
const WIDEST: f32 = 560.;
const HEADING_HEIGHT: f32 = 28.;
const EXPLANATION_HEIGHT: f32 = 20.;
/// The character is not pushed below this height to explain something.
const SMALLEST_CHARACTER: f32 = 48.;
const TAG_HEIGHT: f32 = 38.;
/// Below this height a screen is mostly covered by a phone's keyboard.
const TYPING_ONLY_HEIGHT: f32 = 230.;

pub(super) struct Layout {
    /// Where the character stands. Empty when there is no room for it.
    pub character: Rect,
    /// The code under it, when no seat buttons take its place.
    pub tag: Rect,
    pub heading: Rect,
    /// What the letters are for, under the heading. Empty on the other screens, and where
    /// there is no room for it.
    pub explanation: Rect,
    pub places: Vec<(Control, Rect)>,
}

/// Lays controls out from the edges in, handing each its rectangle.
struct Column {
    left: f32,
    width: f32,
    top: f32,
    bottom: f32,
}

impl Column {
    fn take_top(&mut self, height: f32) -> Rect {
        let rect = Rect::new(self.left, self.top, self.width, height);
        self.top += height + GAP;
        rect
    }

    fn take_bottom(&mut self, height: f32) -> Rect {
        self.bottom -= height;
        let rect = Rect::new(self.left, self.bottom, self.width, height);
        self.bottom -= GAP;
        rect
    }

    fn height(&self) -> f32 {
        (self.bottom - self.top).max(1.)
    }
}

impl Layout {
    /// Lay `controls` out on `screen`. `step` is the one on show.
    pub(super) fn new(screen: Rect, step: Step, controls: &[Control]) -> Self {
        let margin = if screen.width < 340. { 8. } else { 14. };
        let is_sideways = screen.width >= 520. && screen.width > screen.height;
        let is_short = screen.height < 470.;
        let mut layout = Self {
            character: Rect::default(),
            tag: Rect::default(),
            heading: Rect::default(),
            explanation: Rect::default(),
            places: Vec::with_capacity(controls.len()),
        };
        let widest = if is_sideways { 1000. } else { WIDEST };
        let width = (screen.width - 2. * margin).clamp(1., widest);
        let mut column = Column {
            left: screen.x + (screen.width - width) / 2.,
            width,
            top: screen.y + if is_short { 8. } else { margin },
            bottom: screen.bottom() - if is_short { 8. } else { margin },
        };
        if step == Step::Letters && screen.height < TYPING_ONLY_HEIGHT {
            layout.typing_only(&column);
            return layout;
        }
        if is_sideways {
            let stand = (width * 0.34).floor();
            let mut left = Column { left: column.left, width: stand, top: column.top, bottom: column.bottom };
            layout.stand(&mut left, controls);
            column.left += stand + 2. * GAP;
            column.width -= stand + 2. * GAP;
        }
        let bar = column.take_top(if is_short { 44. } else { 52. });
        layout.tabs(bar, controls);
        let row = column.take_bottom(if is_short { 56. } else { 72. });
        layout.moves(row, controls);

        // Upright, the choices get what they need and the character the rest.
        let most = if is_sideways { column.height() } else { column.height() * if is_short { 0.58 } else { 0.55 } };
        let explanation = if step == Step::Letters { EXPLANATION_HEIGHT } else { 0. };
        let words = HEADING_HEIGHT + explanation;
        // Upright, the character gives up the room for the explanation, so letter keys keep their size.
        let words_beside_choices = if is_sideways { words } else { HEADING_HEIGHT };
        let room = vec2(column.width, (most - words_beside_choices - GAP).max(1.));
        let (height, choices) = arrange_choices(room, controls);
        if is_sideways {
            layout.words(column.take_top(words), explanation);
            let spare = (column.height() - height).max(0.) / 2.;
            layout.place(vec2(column.left, column.top + spare), choices);
        } else {
            let area = column.take_bottom(height);
            // Who is playing comes before what the letters are for, when there is no room for both.
            let has_room = column.height() >= words + GAP + TAG_HEIGHT + GAP + SMALLEST_CHARACTER;
            let (words, explanation) = if has_room { (words, explanation) } else { (HEADING_HEIGHT, 0.) };
            layout.words(column.take_bottom(words), explanation);
            layout.place(area.position(), choices);
            layout.stand(&mut column, controls);
        }
        layout
    }

    /// The heading, with the last `explanation` points of `area` for what explains it.
    fn words(&mut self, area: Rect, explanation: f32) {
        self.heading = Rect::new(area.x, area.y, area.width, area.height - explanation);
        self.explanation = Rect::new(area.x, self.heading.bottom(), area.width, explanation);
    }

    /// Letters and the big button, side by side above a keyboard that takes everything else.
    fn typing_only(&mut self, column: &Column) {
        let height = column.height().min(64.);
        let next = (column.width * 0.38).min(180.);
        let field = Rect::new(column.left, column.top, column.width - next - GAP, height);
        self.places.push((Control::Field, field));
        self.places.push((Control::Next, Rect::new(field.right() + GAP, column.top, next, height)));
    }

    /// The character and, under it, who they are: a tag, or one button for each seat.
    fn stand(&mut self, column: &mut Column, controls: &[Control]) {
        let under = column.take_bottom(TAG_HEIGHT);
        self.character = Rect::new(column.left, column.top, column.width, column.height());
        let seats = [Seat::One, Seat::Two].map(Control::Seat);
        if controls.contains(&seats[0]) {
            let width = ((under.width - GAP) / 2.).min(130.);
            let left = under.x + (under.width - 2. * width - GAP) / 2.;
            for (index, seat) in seats.into_iter().enumerate() {
                let bounds = Rect::new(left + index as f32 * (width + GAP), under.y, width, under.height);
                self.places.push((seat, bounds));
            }
        } else {
            let width = under.width.min(130.);
            self.tag = Rect::new(under.x + (under.width - width) / 2., under.y, width, under.height);
        }
    }

    /// A picture for each step, and the way out in the corner.
    fn tabs(&mut self, bar: Rect, controls: &[Control]) {
        let close = Rect::new(bar.right() - 44., bar.y, 44., 44.);
        let tabs: Vec<_> = controls.iter().copied().filter(|control| matches!(control, Control::Tab(_))).collect();
        let room = bar.width - close.width - GAP;
        let width = (room + GAP) / tabs.len().max(1) as f32 - GAP;
        for (index, tab) in tabs.into_iter().enumerate() {
            self.places.push((tab, Rect::new(bar.x + index as f32 * (width + GAP), bar.y, width, bar.height)));
        }
        self.places.push((Control::Close, close));
    }

    /// Back, then the big button. The big one does not move when Back has nowhere to go.
    fn moves(&mut self, row: Rect, controls: &[Control]) {
        let back = Rect::new(row.x, row.y, row.height, row.height);
        if controls.contains(&Control::Back) {
            self.places.push((Control::Back, back));
        }
        let left = back.right() + GAP;
        self.places.push((Control::Next, Rect::new(left, row.y, row.right() - left, row.height)));
    }

    fn place(&mut self, corner: Vec2, choices: Vec<(Control, Rect)>) {
        self.places.extend(choices.into_iter().map(|(control, rect)| (control, rect.translate(corner))));
    }

    pub(super) fn of(&self, control: Control) -> Option<Rect> {
        self.places.iter().find(|(placed, _)| *placed == control).map(|(_, rect)| *rect)
    }

    /// Those of `controls` that had room, still in Tab's order. Nothing else can be reached.
    pub(super) fn shown(&self, controls: &[Control]) -> Vec<Control> {
        controls.iter().copied().filter(|control| self.of(*control).is_some()).collect()
    }

    pub(super) fn hit(&self, position: Vec2) -> Option<Control> {
        self.places.iter().find(|(_, rect)| rect.contains(position)).map(|(control, _)| *control)
    }

    /// The nearest control from `from` in a direction, one of its axes zero, y down. Whatever lies
    /// straight that way comes before what is nearer but off to a side.
    pub(super) fn neighbor(&self, from: Control, direction: Vec2) -> Option<Control> {
        let start = self.of(from)?;
        let span = |rect: &Rect| if direction.x == 0. { (rect.x, rect.right()) } else { (rect.y, rect.bottom()) };
        let (low, high) = span(&start);
        self.places
            .iter()
            .filter(|(control, _)| *control != from)
            .filter_map(|(control, rect)| {
                let way = rect.center() - start.center();
                let ahead = way.dot(direction);
                let (near, far) = span(rect);
                let aside = (way - direction * ahead).length();
                let overlap = high.min(far) - low.max(near);
                // Sideways, only what shares the row counts, or Right would leave for another one.
                let is_reachable = ahead > 1. && (direction.x == 0. || overlap > 1.);
                let miss = if overlap > 1. { 0. } else { 1000. };
                is_reachable.then_some((*control, ahead * 4. + aside + miss))
            })
            .min_by(|(_, one), (_, other)| one.total_cmp(other))
            .map(|(control, _)| control)
    }
}

/// The step's own controls in at most `room`, from its top left corner, and the height they take.
fn arrange_choices(room: Vec2, controls: &[Control]) -> (f32, Vec<(Control, Rect)>) {
    let letters: Vec<_> = controls.iter().copied().filter(|control| matches!(control, Control::Letter(_) | Control::Erase)).collect();
    let choices: Vec<_> = controls.iter().copied().filter(|control| matches!(control, Control::Choice(_))).collect();
    if controls.contains(&Control::Field) {
        let field = if letters.is_empty() { (room.y * 0.5).clamp(48., 76.) } else { (room.y * 0.24).min(56.) };
        let mut placed = vec![(Control::Field, Rect::new(0., 0., room.x, field))];
        if letters.is_empty() {
            return (field, placed);
        }
        let top = field + GAP;
        let (height, grid) = grid(vec2(room.x, room.y - top), &letters, 32., 48.);
        placed.extend(grid.into_iter().map(|(control, rect)| (control, rect.translate(vec2(0., top)))));
        return (top + height, placed);
    }
    let delete = controls.contains(&Control::Delete).then_some(40.);
    let below = delete.map_or(0., |height| height + GAP);
    let (height, mut placed) = grid(vec2(room.x, room.y - below), &choices, COMFORTABLE, TALLEST_CHOICE);
    if let Some(delete) = delete {
        let width = room.x.min(200.);
        placed.push((Control::Delete, Rect::new((room.x - width) / 2., height + GAP, width, delete)));
    }
    (height + below, placed)
}

/// `controls` in rows of one size, every one in view. As few rows as keep a side `comfortable`,
/// else as many as make the smaller side of each the largest it can be.
fn grid(room: Vec2, controls: &[Control], comfortable: f32, tallest: f32) -> (f32, Vec<(Control, Rect)>) {
    let count = controls.len().max(1);
    let cell = |columns: usize| {
        let rows = count.div_ceil(columns) as f32;
        let width = (room.x + GAP) / columns as f32 - GAP;
        let height = ((room.y + GAP) / rows - GAP).min(tallest).min((width * 1.3).max(44.));
        vec2(width.max(1.), height.max(1.))
    };
    let side = |columns: usize| cell(columns).min_element().min(comfortable);
    // At the same size, the fewest rows, and then the fewest columns, which fills them evenly.
    let columns = (1..=count)
        .max_by(|one, other| {
            let rows = |columns: usize| count.div_ceil(columns);
            side(*one).total_cmp(&side(*other)).then(rows(*other).cmp(&rows(*one))).then(other.cmp(one))
        })
        .unwrap_or(1);
    let size = cell(columns);
    let rows = count.div_ceil(columns);
    let placed = controls.iter().enumerate().map(|(index, control)| {
        let (row, column) = (index / columns, index % columns);
        let corner = vec2(column as f32, row as f32) * (size + GAP);
        (*control, Rect::from_pos_size(corner, size))
    });
    (rows as f32 * (size.y + GAP) - GAP, placed.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn controls(step: Step, choices: usize, steps: &[Step]) -> Vec<Control> {
        let mut all: Vec<_> = (0..choices).map(Control::Choice).collect();
        if step == Step::Letters {
            all.push(Control::Field);
        }
        all.extend([Control::Next, Control::Back]);
        all.extend(steps.iter().copied().map(Control::Tab));
        all.push(Control::Close);
        all
    }

    const STEPS: [Step; 6] = [Step::Who, Step::Letters, Step::Color, Step::Look, Step::Gear(0), Step::Gear(1)];
    /// A phone upright, with its keyboard up, sideways, a small one, and a desktop window.
    const SCREENS: [Vec2; 6] = [
        vec2(390., 560.),
        vec2(390., 350.),
        vec2(844., 330.),
        vec2(320., 480.),
        vec2(800., 600.),
        vec2(1280., 720.),
    ];

    #[test]
    fn everything_fits_on_every_screen_and_nothing_overlaps() {
        for size in SCREENS {
            let screen = Rect::new(10., -40., size.x, size.y);
            for step in STEPS {
                let counts: &[usize] = if step == Step::Letters { &[0] } else { &[1, 3, 4, 5, 8, 17] };
                for &count in counts {
                    let all = controls(step, count, &STEPS);
                    let layout = Layout::new(screen, step, &all);
                    assert_eq!(layout.places.len(), all.len(), "{size} {step:?}: every control has a place");
                    for (index, (control, rect)) in layout.places.iter().enumerate() {
                        let where_ = format!("{size} {step:?} {count}: {control:?} {rect:?}");
                        assert!(rect.x >= screen.x && rect.right() <= screen.right() + 0.1, "{where_}");
                        assert!(rect.y >= screen.y && rect.bottom() <= screen.bottom() + 0.1, "{where_}");
                        let least = if size.y >= 480. && count <= 8 { 34. } else { 24. };
                        assert!(rect.width >= least && rect.height >= least, "{where_} is too small to tap");
                        for (other, taken) in &layout.places[index + 1..] {
                            let apart = rect.right() <= taken.x || taken.right() <= rect.x || rect.bottom() <= taken.y || taken.bottom() <= rect.y;
                            assert!(apart, "{where_} is over {other:?} {taken:?}");
                        }
                    }
                    let has_words = step == Step::Letters;
                    assert_eq!(layout.explanation.height > 0., has_words, "{size} {step:?}: only the letters are explained");
                    for (control, rect) in &layout.places {
                        let words = layout.explanation;
                        let is_over = has_words && rect.x < words.right() && words.x < rect.right() && rect.y < words.bottom() && words.y < rect.bottom();
                        assert!(!is_over, "{size}: {control:?} is over what the letters are for");
                    }
                    // Only the letters are asked for in what a phone's keyboard leaves.
                    let least = if size.y > 400. || size.x >= 520. || step == Step::Letters { 60. } else { 24. };
                    assert!(layout.character.height >= least, "{size} {step:?} {count}: the character shows: {:?}", layout.character);
                }
            }
        }
    }

    #[test]
    fn letters_picked_with_a_controller_stay_big_enough_to_tap() {
        for size in SCREENS.into_iter().filter(|size| size.y >= 480. || size.x >= 520.) {
            let screen = Rect::new(0., 0., size.x, size.y);
            let mut all = controls(Step::Letters, 0, &STEPS);
            all.extend(('A'..='Z').map(Control::Letter));
            all.push(Control::Erase);
            let layout = Layout::new(screen, Step::Letters, &all);
            assert!(layout.explanation.height > 0.);
            for (index, (control, rect)) in layout.places.iter().enumerate() {
                assert!(rect.width >= 24. && rect.height >= 24., "{size}: {control:?} {rect:?} is too small to tap");
                let words = layout.explanation;
                for taken in layout.places[index + 1..].iter().map(|(_, taken)| *taken).chain([words]) {
                    let apart = rect.right() <= taken.x || taken.right() <= rect.x || rect.bottom() <= taken.y || taken.bottom() <= rect.y;
                    assert!(apart, "{size}: {control:?} {rect:?} is over {taken:?}");
                }
            }
        }
    }

    #[test]
    fn both_seats_stay_clear_of_the_tabs_whatever_a_keyboard_leaves() {
        for height in 255..600 {
            let screen = Rect::new(0., 0., 390., height as f32);
            let mut all = controls(Step::Letters, 0, &STEPS);
            all.extend([Seat::One, Seat::Two].map(Control::Seat));
            let layout = Layout::new(screen, Step::Letters, &all);
            assert_eq!(layout.places.len(), all.len(), "{height}: every control has a place");
            let is_crowded = layout.explanation.height > 0. && layout.character.height < SMALLEST_CHARACTER;
            assert!(!is_crowded, "{height}: {:?}", layout.character);
            for (index, (control, rect)) in layout.places.iter().enumerate() {
                for (other, taken) in &layout.places[index + 1..] {
                    let apart = rect.right() <= taken.x || taken.right() <= rect.x || rect.bottom() <= taken.y || taken.bottom() <= rect.y;
                    assert!(apart, "{height}: {control:?} {rect:?} is over {other:?} {taken:?}");
                }
            }
        }
    }

    #[test]
    fn the_big_button_never_moves() {
        for size in SCREENS {
            let screen = Rect::new(0., 0., size.x, size.y);
            let place = |step, choices| Layout::new(screen, step, &controls(step, choices, &STEPS)).of(Control::Next).unwrap();
            let first = place(Step::Letters, 0);
            for (step, choices) in [(Step::Color, 8), (Step::Look, 4), (Step::Gear(1), 3)] {
                assert_eq!(place(step, choices), first, "{size} {step:?}");
            }
        }
    }

    #[test]
    fn a_keyboard_that_leaves_a_strip_leaves_the_letters_and_the_big_button() {
        let screen = Rect::new(0., 0., 844., 120.);
        let layout = Layout::new(screen, Step::Letters, &controls(Step::Letters, 0, &STEPS));
        for control in [Control::Field, Control::Next] {
            let rect = layout.of(control).unwrap();
            assert!(rect.height >= 44. && rect.bottom() <= 120., "{control:?} {rect:?}");
        }
    }

    #[test]
    fn the_arrow_keys_go_where_they_point() {
        let screen = Rect::new(0., 0., 390., 560.);
        let layout = Layout::new(screen, Step::Color, &controls(Step::Color, 8, &STEPS));
        let (up, down, left, right) = (vec2(0., -1.), vec2(0., 1.), vec2(-1., 0.), vec2(1., 0.));
        assert_eq!(layout.neighbor(Control::Choice(0), right), Some(Control::Choice(1)));
        assert_eq!(layout.neighbor(Control::Choice(1), down), Some(Control::Choice(5)));
        assert_eq!(layout.neighbor(Control::Choice(3), right), None);
        assert_eq!(layout.neighbor(Control::Choice(0), left), None);
        assert_eq!(layout.neighbor(Control::Next, left), Some(Control::Back));
        assert!(matches!(layout.neighbor(Control::Next, up), Some(Control::Choice(4..=7))));
        assert!(matches!(layout.neighbor(Control::Choice(2), up), Some(Control::Tab(_))));
    }
}
