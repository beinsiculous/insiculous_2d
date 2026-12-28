//! The fingers: which control each one holds, and the one that is the pointer.
//!
//! A finger belongs to what it landed on until it lifts. One that landed on a control
//! holds that control, and slides between a pad's directions; the first one on the
//! picture is the pointer. The pointer clicks when it **lifts**, where it landed, down
//! and up in one frame — so a tap is a single edge in a single frame, and the screen
//! that tap opened is drawn before anything can press a row on it. A finger that
//! travelled has scrolled or dragged instead, and a cancelled one has done nothing.

use common::Rect;
use glam::Vec2;
use input::{InputHandler, InputSettings, PlayerId, PlayerSource, TouchEvent, TouchPhase};

use super::placement::{place, Control, Placement, SafeInsets, Surface};
use super::{Presentation, TouchControls, TouchView};

/// How far, in points, a finger may wander and still have tapped.
const TAP_SLOP_POINTS: f32 = 12.0;
/// Points of travel that scroll one wheel notch: a settings row with its gap.
const POINTS_PER_NOTCH: f32 = 37.0;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Hold {
    /// A control by index, and the actions it holds under this finger now.
    Control { index: usize, mask: u32 },
    Pointer { landed: Vec2, last: Vec2, travel: Option<Travel> },
    /// Beside the controls, or a second finger on the picture.
    Nothing,
}

/// Which way a finger set off. It keeps to it, so a slider's drag never scrolls its page.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Travel {
    Across,
    Along,
}

#[derive(Debug, Clone, Copy)]
struct Finger {
    id: u64,
    hold: Hold,
}

/// The touch screen of one running game.
#[derive(Debug, Default)]
pub(crate) struct TouchScreen {
    controls: Option<TouchControls>,
    /// This is a screen touched at least once, or one the platform says is touched. It
    /// never goes back: a phone with a keyboard still shows a small picture.
    in_use: bool,
    /// The controls are up.
    shown: bool,
    /// The controls should be up, from the next moment no finger is down.
    wanted: bool,
    /// The first player can put the controls away with keys or a gamepad.
    yields_to_keys: bool,
    placement: Option<Placement>,
    insets: SafeInsets,
    fingers: Vec<Finger>,
    /// A menu has the whole surface, so the controls are away and every finger points.
    covered: bool,
}

impl TouchScreen {
    /// `touch_first` is a device whose main pointer is a finger, so the controls are up
    /// from the start; `yields_to_keys` is off where there is nothing but the screen.
    pub(crate) fn new(controls: Option<TouchControls>, touch_first: bool, yields_to_keys: bool) -> Self {
        let up = touch_first && controls.is_some();
        Self { controls, in_use: up, shown: up, wanted: up, yields_to_keys, ..Self::default() }
    }

    /// Whether the picture is placed inside the surface rather than filling it.
    pub(crate) fn is_in_use(&self) -> bool {
        self.in_use
    }

    pub(crate) fn presentation(&self) -> Option<&Presentation> {
        self.placement.as_ref().map(|placement| &placement.presentation)
    }

    /// What covered the surface's edges when it was last arranged.
    pub(crate) fn insets(&self) -> SafeInsets {
        self.insets
    }

    /// What the game is told.
    pub(crate) fn view(&self) -> TouchView<'_> {
        let controls = self.controls.as_ref().filter(|_| self.shown);
        let view = TouchView::new(controls, self.placement.as_ref().map_or(1.0, |placement| placement.menu_scale));
        #[cfg(feature = "player-menu")]
        let view = view.over(self.surface());
        view
    }

    /// The surface in design coordinates.
    fn surface(&self) -> Option<Rect> {
        let presentation = self.presentation()?;
        Some(presentation.to_design(Rect::from_pos_size(Vec2::ZERO, presentation.surface())))
    }

    /// Give a menu the whole surface, or take it back. Whatever a finger held on the controls it
    /// lets go of.
    pub(crate) fn cover(&mut self, covered: bool, input: &mut InputHandler) {
        if covered != self.covered {
            self.covered = covered;
            self.fingers.clear();
            input.hold_touch_controls(0);
        }
    }

    /// Arrange the picture and the controls on `surface`. Fingers held the old arrangement,
    /// so they hold nothing in the new one.
    pub(crate) fn arrange(&mut self, surface: &Surface, design: Vec2) -> Presentation {
        self.fingers.clear();
        let shown = self.controls.as_ref().filter(|_| self.shown);
        let placement = place(surface, design, shown);
        let presentation = placement.presentation;
        self.placement = Some(placement);
        self.insets = surface.insets;
        presentation
    }

    /// Put the controls up or away if that is due and no finger is down. `true` when the
    /// arrangement changed and [`Self::arrange`] must follow.
    pub(crate) fn settle(&mut self, input: &InputHandler) -> bool {
        // A finger still in the queue is down too, and moving the controls would drop it.
        if self.shown == self.wanted || !input.touches().contacts().is_empty() || input.is_touch_queued() {
            return false;
        }
        self.shown = self.wanted;
        self.in_use = true;
        true
    }

    /// Turn this frame's finger changes into held controls and pointer input. Call it
    /// after the queued events are processed, before anything reads input.
    pub(crate) fn update(&mut self, input: &mut InputHandler, players: &InputSettings, design: Vec2) {
        if self.controls.is_none() {
            return;
        }
        if self.yields_to_keys && switched_from_touch(input, players) {
            self.wanted = false;
        }
        let events = input.touches().events().to_vec();
        for event in events {
            self.wanted = true;
            self.apply(event, input, design);
            input.hold_touch_controls(self.held());
        }
        // Focus loss lifts every finger without an event for each.
        let contacts = input.touches().contacts();
        self.fingers.retain(|finger| contacts.iter().any(|contact| contact.id == finger.id));
    }

    fn apply(&mut self, event: TouchEvent, input: &mut InputHandler, design: Vec2) {
        let units_per_point = self.placement.as_ref().map_or(1.0, |placement| placement.units_per_point);
        let known = self.fingers.iter().position(|finger| finger.id == event.id);
        match (event.phase, known) {
            (TouchPhase::Started, _) => {
                self.fingers.retain(|finger| finger.id != event.id);
                let hold = self.landing(event.position, design);
                if matches!(hold, Hold::Pointer { .. }) {
                    input.place_cursor(event.position);
                }
                self.fingers.push(Finger { id: event.id, hold });
            }
            (TouchPhase::Moved, Some(index)) => {
                let controls = self.placement.as_ref().map_or(&[][..], |placement| &placement.controls);
                match &mut self.fingers[index].hold {
                    Hold::Control { index, mask } => {
                        *mask = controls.get(*index).map_or(0, |control| control.held_by(event.position));
                    }
                    Hold::Pointer { landed, last, travel } => {
                        let way = event.position - *landed;
                        if travel.is_none() && way.length() > TAP_SLOP_POINTS * units_per_point {
                            *travel = Some(if way.x.abs() > way.y.abs() { Travel::Across } else { Travel::Along });
                        }
                        if let Some(travel) = travel {
                            let notches = match travel {
                                Travel::Across => 0.0,
                                Travel::Along => (event.position.y - last.y) / (POINTS_PER_NOTCH * units_per_point),
                            };
                            input.drag_cursor(event.position, notches);
                            *last = event.position;
                        }
                    }
                    Hold::Nothing => {}
                }
            }
            (TouchPhase::Ended | TouchPhase::Cancelled, Some(index)) => {
                let finger = self.fingers.remove(index);
                if let (TouchPhase::Ended, Hold::Pointer { landed, travel: None, .. }) = (event.phase, finger.hold) {
                    input.click_at(landed);
                }
            }
            (_, None) => {}
        }
    }

    /// What a finger landing at `position` holds.
    fn landing(&self, position: Vec2, design: Vec2) -> Hold {
        let controls = self.placement.as_ref().map_or(&[][..], |placement| &placement.controls);
        let control = controls.iter().position(|control| control.bounds.contains(position));
        if let Some(index) = control.filter(|_| !self.covered) {
            return Hold::Control { index, mask: controls[index].held_by(position) };
        }
        let pointer_down = self.fingers.iter().any(|finger| matches!(finger.hold, Hold::Pointer { .. }));
        let picture = Rect::from_pos_size(Vec2::ZERO, design);
        let area = if self.covered { self.surface().unwrap_or(picture) } else { picture };
        if pointer_down || !area.contains(position) {
            return Hold::Nothing;
        }
        Hold::Pointer { landed: position, last: position, travel: None }
    }

    /// Every action the fingers on the controls hold.
    fn held(&self) -> u32 {
        self.fingers.iter().fold(0, |held, finger| match finger.hold {
            Hold::Control { mask, .. } => held | mask,
            _ => held,
        })
    }

    /// Each control with the actions held on it now.
    pub(super) fn controls_with_holds(&self) -> impl Iterator<Item = (&Control, u32)> {
        let placement = self.placement.as_ref().filter(|_| !self.covered);
        let controls = placement.map_or(&[][..], |placement| &placement.controls);
        controls.iter().enumerate().map(|(index, control)| {
            let held = self.fingers.iter().fold(0, |held, finger| match finger.hold {
                Hold::Control { index: of, mask } if of == index => held | mask,
                _ => held,
            });
            (control, held)
        })
    }

    /// Design units in one point.
    pub(super) fn units_per_point(&self) -> f32 {
        self.placement.as_ref().map_or(1.0, |placement| placement.units_per_point)
    }
}

/// A second player pressing their own controls must not take the first player's pad away.
/// Check assignments on the press so swapping pads and rebinding keys work immediately.
fn switched_from_touch(input: &InputHandler, players: &InputSettings) -> bool {
    let key_pressed = input.keyboard().just_pressed_keys().iter().any(|&key| {
        let source = PlayerSource::Keyboard(key);
        let bound = |player| {
            players.player(player).is_some_and(|bindings| {
                bindings
                    .all_bindings()
                    .any(|(_, sources)| sources.contains(&source))
            })
        };
        bound(PlayerId::P1) && !bound(PlayerId::P2)
    });
    key_pressed
        || input.gamepads().iter().any(|(id, pad)| {
            Some(id) == players.pad_of(PlayerId::P1)
                && Some(id) != players.pad_of(PlayerId::P2)
                && !pad.just_pressed_buttons().is_empty()
        })
}

#[cfg(any(test, feature = "test-support"))]
impl TouchScreen {
    /// Where a finger must land, in surface pixels, to hold `action` on the controls.
    pub(crate) fn control_position(&self, action: input::GameAction) -> Option<Vec2> {
        let bit = input::remote_action_bit(action)?;
        let placement = self.placement.as_ref()?;
        placement.controls.iter().find_map(|control| {
            let bounds = control.bounds;
            // A pad's directions are found by trying its edges, a button by its middle.
            [(0.5, 0.5), (0.1, 0.5), (0.9, 0.5), (0.5, 0.1), (0.5, 0.9)]
                .map(|(across, along)| bounds.position() + bounds.size() * Vec2::new(across, along))
                .into_iter()
                .find(|&position| control.held_by(position) == bit)
                .map(|position| placement.presentation.to_surface(Rect::from_pos_size(position, Vec2::ZERO)).position())
        })
    }

    /// Where `position` in the game's window is on the surface.
    pub(crate) fn surface_position(&self, position: Vec2) -> Vec2 {
        self.presentation().map_or(position, |presentation| {
            presentation.to_surface(Rect::from_pos_size(position, Vec2::ZERO)).position()
        })
    }
}
