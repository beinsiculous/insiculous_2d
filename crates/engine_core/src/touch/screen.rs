//! The fingers: which control each one holds, and the one that is the pointer.
//!
//! A finger belongs to what it landed on until it lifts. One that landed on a control
//! holds that control, and slides between a pad's directions or drives a floating stick;
//! the first one on the picture is the pointer. The pointer clicks when it **lifts**,
//! where it landed, down and up in one frame — so a tap is a single edge in a single
//! frame, and the screen that tap opened is drawn before anything can press a row on it.
//! A finger that travelled has scrolled or dragged instead, and a cancelled one has done nothing.

use common::Rect;
use glam::Vec2;
use input::{InputHandler, InputSettings, PlayerId, PlayerSource, TouchEvent, TouchPhase};

use super::placement::{place, Control, ControlKind, Placement, SafeInsets, StickRole, Surface};
use super::swipe::Swipe;
use super::stick::{self, StickVisual};
use super::{Presentation, TouchControls, TouchStyle, TouchView};
use crate::user_settings::SettingsManager;

/// How far, in points, a finger may wander and still have tapped.
const TAP_SLOP_POINTS: f32 = 12.0;
/// Points of travel that scroll one wheel notch: a settings row with its gap.
const POINTS_PER_NOTCH: f32 = 37.0;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Hold {
    Swipe(Swipe),
    /// A control by index, and the actions it holds under this finger now.
    Control { index: usize, mask: u32, landing_y: f32 },
    /// A single-owner floating thumbstick.
    Stick {
        index: usize,
        role: StickRole,
        logical_origin: Vec2,
        visual_anchor: Vec2,
        visual_puck: Vec2,
        axes: Vec2,
        engaged: bool,
    },
    Pointer { landed: Vec2, last: Vec2, travel: Option<Travel> },
    /// Beside the controls, or a second finger on the picture or an owned stick.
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
    /// The active style matching the current placement.
    active_style: TouchStyle,
    /// The requested style from the game's setting, applied once no finger is down.
    wanted_style: TouchStyle,
    /// The first player can put the controls away with keys or a gamepad.
    yields_to_keys: bool,
    placement: Option<Placement>,
    insets: SafeInsets,
    fingers: Vec<Finger>,
    /// A menu has the whole surface, so the controls are away and every finger points.
    covered: bool,
    board_swipes: bool,
}

impl TouchScreen {
    /// `touch_first` is a device whose main pointer is a finger, so the controls are up
    /// from the start; `yields_to_keys` is off where there is nothing but the screen.
    pub(crate) fn new(controls: Option<TouchControls>, touch_first: bool, yields_to_keys: bool) -> Self {
        let up = touch_first && controls.is_some();
        let default_style = controls.as_ref().map_or(TouchStyle::Dpads, |controls| controls.style.for_layout(controls.layout));
        Self {
            controls,
            in_use: up,
            shown: up,
            wanted: up,
            active_style: default_style,
            wanted_style: default_style,
            yields_to_keys,
            ..Self::default()
        }
    }

    /// Synchronize the desired control style from `settings`. Before the first placement,
    /// update `active_style` immediately so a persisted boot preference applies right away.
    pub(crate) fn sync_style(&mut self, settings: &SettingsManager) {
        let Some(controls) = self.controls.as_ref() else {
            return;
        };
        let desired = match controls.style_setting_key.as_deref() {
            Some(key) => {
                let raw = settings.custom_text(key, controls.style.as_str());
                TouchStyle::from_setting(&raw, controls.style)
            }
            None => controls.style,
        }.for_layout(controls.layout);
        self.wanted_style = desired;
        if self.placement.is_none() {
            self.active_style = desired;
        }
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
        let view = TouchView::new(
            controls,
            self.active_style,
            self.placement.as_ref().map_or(1.0, |placement| placement.menu_scale),
        );
        #[cfg(feature = "player-menu")]
        let view = view.over(self.surface());
        view
    }

    /// The surface in design coordinates.
    fn surface(&self) -> Option<Rect> {
        let presentation = self.presentation()?;
        Some(presentation.to_design(Rect::from_pos_size(Vec2::ZERO, presentation.surface())))
    }

    pub(crate) fn set_board_swipes(&mut self, enabled: bool, input: &mut InputHandler) {
        if enabled != self.board_swipes && self.active_style == TouchStyle::Swipes {
            // No gesture or pending tap may cross between menus and a live board.
            self.fingers.clear();
            input.retire_touches_after_update();
        }
        self.board_swipes = enabled;
    }

    /// Give a menu the whole surface, or take it back. Whatever a finger held on the controls it
    /// lets go of.
    pub(crate) fn cover(&mut self, covered: bool, input: &mut InputHandler) {
        if covered != self.covered {
            self.covered = covered;
            self.fingers.clear();
            input.retire_touches_after_update();
        }
    }

    /// Arrange the picture and the controls on `surface`. Fingers held the old arrangement,
    /// so they hold nothing in the new one.
    pub(crate) fn arrange(&mut self, surface: &Surface, design: Vec2) -> Presentation {
        self.fingers.clear();
        let shown = self.controls.as_ref().filter(|_| self.shown).map(|controls| (controls, self.active_style));
        let placement = place(surface, design, shown);
        let presentation = placement.presentation;
        self.placement = Some(placement);
        self.insets = surface.insets;
        presentation
    }

    /// Put the controls up or away, or switch control style, if due and no finger is down.
    /// `true` when the arrangement changed and [`Self::arrange`] must follow.
    pub(crate) fn settle(&mut self, input: &InputHandler) -> bool {
        let style_changed = self.shown && self.active_style != self.wanted_style;
        // A finger still in the queue is down too, and moving the controls would drop it.
        if (self.shown == self.wanted && !style_changed)
            || !input.touches().contacts().is_empty()
            || input.is_touch_queued()
        {
            return false;
        }
        self.shown = self.wanted;
        self.active_style = self.wanted_style;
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
        // Focus loss clears `InputHandler`'s contacts before later same-frame touches arrive;
        // drop prior finger ownership before replaying them so a new touch can claim the stick.
        if input.touches().was_reset() {
            self.fingers.clear();
        }
        let events: Vec<(u32, TouchEvent)> = input.touches().timed_events().collect();
        for (serial, event) in events {
            self.wanted = true;
            let previous = input.touches().controls().action_mask();
            self.apply(serial, event, input, design);
            self.push_held_at(input, serial);
            if matches!(event.phase, TouchPhase::Cancelled | TouchPhase::Started) {
                // A recycled identifier also displaces its previous owner without a lift.
                input.interrupt_touch_actions(serial, previous & !input.touches().controls().action_mask());
            }
        }
        // Focus loss lifts every finger without an event for each.
        let contacts = input.touches().contacts();
        self.fingers.retain(|finger| contacts.iter().any(|contact| contact.id == finger.id));
    }

    fn push_held_at(&self, input: &mut InputHandler, serial: u32) {
        let (mask, move_x, move_y, aim_x, aim_y) = self.held_axes();
        input.hold_touch_axes_at(serial, mask, move_x, move_y, aim_x, aim_y);
    }

    fn apply(&mut self, serial: u32, event: TouchEvent, input: &mut InputHandler, design: Vec2) {
        let units_per_point = self.placement.as_ref().map_or(1.0, |placement| placement.units_per_point);
        let known = self.fingers.iter().position(|finger| finger.id == event.id);
        if let (TouchPhase::Moved | TouchPhase::Ended, Some(index)) = (event.phase, known) {
            if let Hold::Swipe(mut swipe) = self.fingers[index].hold {
                let blocked = self.fingers.iter().any(|finger| {
                    finger.id != event.id && matches!(finger.hold, Hold::Swipe(other) if other.mask != 0)
                });
                if blocked {
                    swipe = Swipe::new(event.position);
                } else {
                    swipe.sample(event.position, units_per_point);
                }
                self.fingers[index].hold = Hold::Swipe(swipe);
                if event.phase == TouchPhase::Ended {
                    self.push_held_at(input, serial);
                    self.fingers.remove(index);
                }
                return;
            }
        }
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
                    Hold::Control { index, mask, landing_y } => {
                        let climb = (*landing_y - event.position.y) / units_per_point;
                        *mask = controls.get(*index).map_or(0, |control| control.slide(event.position, climb, *mask));
                    }
                    Hold::Stick {
                        index,
                        role,
                        logical_origin,
                        visual_anchor,
                        visual_puck,
                        axes,
                        engaged,
                    } => {
                        if let Some(control) = controls.get(*index) {
                            let sample = stick::evaluate(
                                control.bounds, Some(*logical_origin), event.position, matches!(role, StickRole::Aim { .. }),
                            );
                            *logical_origin = sample.logical_origin;
                            *visual_anchor = sample.visual_anchor;
                            *visual_puck = sample.visual_puck;
                            *axes = sample.axes;
                            // Latch only the aim stick so pulling back across center keeps grip;
                            // the move stick puck dims as soon as the thumb returns to neutral.
                            *engaged = if matches!(role, StickRole::Aim { .. }) {
                                *engaged || sample.deflected
                            } else {
                                sample.deflected
                            };
                        }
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
                    Hold::Swipe(_) | Hold::Nothing => {}
                }
            }
            (TouchPhase::Ended, Some(index)) => {
                // Sample a stick's final lift endpoint so fast flicks land before releasing ownership.
                let updated_stick = {
                    let controls = self.placement.as_ref().map_or(&[][..], |placement| &placement.controls);
                    if let Hold::Stick {
                        index: control_index,
                        role,
                        logical_origin,
                        visual_anchor,
                        visual_puck,
                        axes,
                        engaged,
                    } = &mut self.fingers[index].hold
                    {
                        if let Some(control) = controls.get(*control_index) {
                            let sample = stick::evaluate(
                                control.bounds, Some(*logical_origin), event.position, matches!(role, StickRole::Aim { .. }),
                            );
                            *logical_origin = sample.logical_origin;
                            *visual_anchor = sample.visual_anchor;
                            *visual_puck = sample.visual_puck;
                            *axes = sample.axes;
                            *engaged = if matches!(role, StickRole::Aim { .. }) {
                                *engaged || sample.deflected
                            } else {
                                sample.deflected
                            };
                            true
                        } else {
                            false
                        }
                    } else {
                        false
                    }
                };
                if updated_stick {
                    self.push_held_at(input, serial);
                }
                let finger = self.fingers.remove(index);
                if let Hold::Pointer { landed, travel: None, .. } = finger.hold {
                    input.click_at_serial(serial, landed);
                }
            }
            (TouchPhase::Cancelled, Some(index)) => {
                self.fingers.remove(index);
            }
            (_, None) => {}
        }
    }

    /// What a finger landing at `position` holds.
    fn landing(&self, position: Vec2, design: Vec2) -> Hold {
        let controls = self.placement.as_ref().map_or(&[][..], |placement| &placement.controls);
        let control = controls.iter().position(|control| control.bounds.contains(position));
        if let Some(index) = control.filter(|_| !self.covered) {
            if controls[index].kind == ControlKind::Swipe {
                return Hold::Swipe(Swipe::new(position));
            }
            if let ControlKind::Stick { role } = controls[index].kind {
                let already_owned = self
                    .fingers
                    .iter()
                    .any(|finger| matches!(finger.hold, Hold::Stick { index: held, .. } if held == index));
                if already_owned {
                    return Hold::Nothing;
                }
                let sample = stick::evaluate(controls[index].bounds, None, position, matches!(role, StickRole::Aim { .. }));
                return Hold::Stick {
                    index,
                    role,
                    logical_origin: sample.logical_origin,
                    visual_anchor: sample.visual_anchor,
                    visual_puck: sample.visual_puck,
                    axes: sample.axes,
                    engaged: sample.deflected,
                };
            }
            return Hold::Control { index, landing_y: position.y, mask: controls[index].held_by(position) };
        }
        let pointer_down = self.fingers.iter().any(|finger| matches!(finger.hold, Hold::Pointer { .. }));
        let picture = Rect::from_pos_size(Vec2::ZERO, design);
        let area = if self.covered { self.surface().unwrap_or(picture) } else { picture };
        if pointer_down || !area.contains(position) {
            return Hold::Nothing;
        }
        if !self.covered && self.board_swipes && self.shown && self.active_style == TouchStyle::Swipes {
            return Hold::Swipe(Swipe::new(position));
        }
        Hold::Pointer { landed: position, last: position, travel: None }
    }

    /// Every action bit and analog stick axis held across active fingers.
    fn held_axes(&self) -> (u32, f32, f32, f32, f32) {
        let mut mask = 0;
        let mut move_x = 0.0;
        let mut move_y = 0.0;
        let mut aim_x = 0.0;
        let mut aim_y = 0.0;
        for finger in &self.fingers {
            match finger.hold {
                Hold::Swipe(swipe) => mask |= swipe.mask,
                Hold::Control { mask: held, .. } => mask |= held,
                Hold::Stick { role: StickRole::Move, axes, .. } => {
                    move_x = axes.x;
                    move_y = axes.y;
                }
                Hold::Stick {
                    role: StickRole::Aim { engage_bit },
                    axes,
                    engaged,
                    ..
                } => {
                    aim_x = axes.x;
                    aim_y = axes.y;
                    if engaged {
                        mask |= engage_bit;
                    }
                }
                Hold::Pointer { .. } | Hold::Nothing => {}
            }
        }
        (mask, move_x, move_y, aim_x, aim_y)
    }

    /// Each control with the actions held on it now and optional active stick geometry.
    pub(super) fn controls_with_holds(&self) -> impl Iterator<Item = (&Control, u32, Option<StickVisual>)> {
        let placement = self.placement.as_ref().filter(|_| !self.covered);
        let controls = placement.map_or(&[][..], |placement| &placement.controls);
        controls.iter().enumerate().map(|(index, control)| {
            let held = self.fingers.iter().fold(0, |held, finger| match finger.hold {
                Hold::Swipe(swipe) if control.kind == ControlKind::Swipe => held | swipe.mask,
                Hold::Control { index: of, mask, .. } if of == index => held | mask,
                Hold::Control { index: of, mask, .. } if mask & input::REMOTE_ACTION_CUSTOM[3] != 0
                    && matches!(controls[of].kind, ControlKind::Pad { reach: super::placement::PadReach::Turn, .. })
                    && matches!(control.kind, ControlKind::Button { bit: input::REMOTE_ACTION_MOVE_UP, .. }) => {
                        held | input::REMOTE_ACTION_MOVE_UP
                    }
                _ => held,
            });
            let stick_visual = self.fingers.iter().find_map(|finger| match finger.hold {
                Hold::Stick {
                    index: of,
                    visual_anchor,
                    visual_puck,
                    axes,
                    engaged,
                    ..
                } if of == index => Some(StickVisual {
                    anchor: visual_anchor,
                    puck: visual_puck,
                    lit: engaged || axes != Vec2::ZERO,
                }),
                _ => None,
            });
            (control, held, stick_visual)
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
    /// Whether any placed control is a floating thumbstick.
    pub(crate) fn has_sticks(&self) -> bool {
        self.placement.as_ref().is_some_and(|placement| {
            placement
                .controls
                .iter()
                .any(|control| matches!(control.kind, ControlKind::Stick { .. }))
        })
    }

    /// Bounds of the stick control for `aim` (`false` = move stick, `true` = aim stick),
    /// in surface pixels.
    pub(crate) fn stick_bounds(&self, aim: bool) -> Option<Rect> {
        let placement = self.placement.as_ref()?;
        placement.controls.iter().find_map(|control| {
            let matches_role = matches!(
                (aim, control.kind.clone()),
                (false, ControlKind::Stick { role: StickRole::Move })
                    | (true, ControlKind::Stick { role: StickRole::Aim { .. } })
            );
            matches_role.then(|| placement.presentation.to_surface(control.bounds))
        })
    }

    /// Start and active surface coordinates to trigger `action`. For buttons and pads both
    /// points match; for sticks the start is the center and the active point drags outward.
    pub(crate) fn control_gesture(&self, action: input::GameAction) -> Option<(Vec2, Vec2)> {
        let placement = self.placement.as_ref()?;
        let to_surface = |point: Vec2| placement.presentation.to_surface(Rect::from_pos_size(point, Vec2::ZERO)).position();
        if let Some(bit) = input::remote_action_bit(action) {
            if let Some(found) = placement.controls.iter().find_map(|control| {
                let bounds = control.bounds;
                [(0.5, 0.5), (0.1, 0.5), (0.9, 0.5), (0.5, 0.1), (0.5, 0.9)]
                    .map(|(across, along)| bounds.position() + bounds.size() * Vec2::new(across, along))
                    .into_iter()
                    .find(|&position| control.held_by(position) == bit)
                    .map(|position| {
                        let surface = to_surface(position);
                        (surface, surface)
                    })
            }) {
                return Some(found);
            }
        }
        let (is_aim, offset) = match action {
            input::GameAction::MoveLeft => (false, Vec2::new(-0.35, 0.0)),
            input::GameAction::MoveRight => (false, Vec2::new(0.35, 0.0)),
            input::GameAction::MoveUp => (false, Vec2::new(0.0, -0.35)),
            input::GameAction::MoveDown => (false, Vec2::new(0.0, 0.35)),
            input::GameAction::Custom(0) => (true, Vec2::new(-0.35, 0.0)),
            input::GameAction::Custom(1) => (true, Vec2::new(0.35, 0.0)),
            input::GameAction::Custom(2) => (true, Vec2::new(0.0, 0.35)),
            input::GameAction::Custom(3) => (true, Vec2::new(0.0, -0.35)),
            _ => return None,
        };
        placement.controls.iter().find_map(|control| {
            let matches_role = matches!(
                (is_aim, &control.kind),
                (false, ControlKind::Swipe | ControlKind::Stick { role: StickRole::Move })
                    | (true, ControlKind::Stick { role: StickRole::Aim { .. } })
            );
            matches_role.then(|| {
                let center = control.bounds.center();
                let active = center + control.bounds.size() * offset;
                (to_surface(center), to_surface(active))
            })
        })
    }

    /// Where a finger must land, in surface pixels, to hold `action` on a single-point control.
    /// Returns `None` for floating thumbsticks, which require a drag via [`Self::control_gesture`].
    pub(crate) fn control_position(&self, action: input::GameAction) -> Option<Vec2> {
        self.control_gesture(action)
            .and_then(|(start, active)| (start == active).then_some(active))
    }

    /// Where `position` in the game's window is on the surface.
    pub(crate) fn surface_position(&self, position: Vec2) -> Vec2 {
        self.presentation().map_or(position, |presentation| {
            presentation.to_surface(Rect::from_pos_size(position, Vec2::ZERO)).position()
        })
    }
}