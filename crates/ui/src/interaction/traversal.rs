//! Tab order comes from the last complete field walk. A scrollable region
//! can reveal the next field before that field starts accepting edits.

use crate::{Rect, WidgetId};

#[derive(Clone, Copy)]
pub(crate) struct FieldViewport {
    pub(crate) id: WidgetId,
    pub(crate) bounds: Rect,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct FieldKey {
    id: WidgetId,
    region: Option<WidgetId>,
}

#[derive(Clone, Copy)]
struct Field {
    key: FieldKey,
    bounds: Rect,
}

#[derive(Default)]
pub(crate) struct FieldTraversal {
    pub(crate) viewport: Option<FieldViewport>,
    current: Vec<Field>,
    previous: Vec<Field>,
    pending: Option<(FieldKey, u8)>,
    entry: Option<(WidgetId, bool)>,
    blocked: bool,
    suspended: bool,
}

impl FieldTraversal {
    pub(crate) fn begin_frame(&mut self, pointer_pressed: bool) {
        self.previous.clear();
        std::mem::swap(&mut self.previous, &mut self.current);
        self.viewport = None;
        self.blocked = false;
        self.suspended = false;
        if pointer_pressed {
            self.schedule(None);
        } else if let Some((region, backwards)) = self.entry.take() {
            let mut fields = self.previous.iter().filter(|field| field.key.region == Some(region));
            let edge = if backwards { fields.next_back() } else { fields.next() };
            self.schedule(edge.map(|field| field.key));
        }
        if let Some((key, missed_frames)) = &mut self.pending {
            if self.previous.iter().any(|field| field.key == *key) {
                *missed_frames = 0;
            } else {
                *missed_frames += 1;
                // One frame lets a collapsed layout settle. A vanished field
                // must not steal focus much later when its widget id is reused.
                if *missed_frames > 1 {
                    self.schedule(None);
                }
            }
        }
    }

    fn key(&self, id: WidgetId) -> FieldKey {
        FieldKey { id, region: self.viewport.map(|viewport| viewport.id) }
    }

    pub(crate) fn set_suspended(&mut self, suspended: bool) -> bool {
        std::mem::replace(&mut self.suspended, suspended)
    }

    pub(crate) fn current_len(&self) -> usize {
        self.current.len()
    }

    pub(crate) fn discard_prefix(&mut self, count: usize) {
        let clamped = count.min(self.current.len());
        self.current.drain(0..clamped);
    }

    pub(crate) fn register(&mut self, id: WidgetId, bounds: Rect) {
        if self.suspended {
            return;
        }
        if self.viewport.is_none_or(|viewport| bounds.height <= viewport.bounds.height) {
            self.current.push(Field { key: self.key(id), bounds });
        }
    }

    pub(crate) fn neighbour(&self, id: WidgetId, backwards: bool) -> Option<FieldKey> {
        let key = self.key(id);
        let index = self.previous.iter().position(|field| field.key == key)?;
        let (before, from_current) = self.previous.split_at(index);
        let after = &from_current[1..];
        let same_region = |field: &&Field| field.key.region == key.region;
        let next = if backwards {
            before.iter().rev().chain(after.iter().rev()).find(same_region)
        } else {
            after.iter().chain(before.iter()).find(same_region)
        };
        next.map(|field| field.key)
    }

    pub(crate) fn enter(&mut self, region: WidgetId, backwards: bool) -> bool {
        if self.suspended {
            return false;
        }
        if self.current.iter().any(|field| field.key.region == Some(region)) {
            self.entry = Some((region, backwards));
            true
        } else {
            false
        }
    }

    pub(crate) fn leave(&mut self, region: WidgetId) {
        if self.entry.is_some_and(|(entry, _)| entry == region) || self.pending.is_some_and(|(key, _)| key.region == Some(region)) {
            self.schedule(None);
        }
    }

    pub(crate) fn schedule(&mut self, key: Option<FieldKey>) {
        self.entry = None;
        self.pending = key.map(|key| (key, 0));
    }

    pub(crate) fn is_pending(&self, id: WidgetId) -> bool {
        if self.suspended {
            return false;
        }
        self.pending.is_some_and(|(key, _)| key == self.key(id))
    }

    pub(crate) fn can_focus(&self, bounds: Rect) -> bool {
        // Subtracting a fractional scroll offset can round either edge.
        const EDGE_TOLERANCE: f32 = 0.01;
        self.viewport.is_none_or(|viewport| {
            bounds.y >= viewport.bounds.y - EDGE_TOLERANCE
                && bounds.bottom() <= viewport.bounds.bottom() + EDGE_TOLERANCE
        })
    }

    pub(crate) fn note_blocked(&mut self) {
        self.blocked = true;
    }

    pub(crate) fn wants_keyboard(&self) -> bool {
        self.entry.is_some() || (self.pending.is_some() && !self.blocked)
    }

    pub(crate) fn pending_bounds(&mut self, viewport: FieldViewport) -> Option<Rect> {
        if self.suspended {
            return None;
        }
        let (key, _) = self.pending?;
        if key.region != Some(viewport.id) {
            return None;
        }
        let field = self.current.iter().find(|field| field.key == key).copied();
        if field.is_none() {
            self.schedule(None);
        }
        field.filter(|_| !self.blocked).map(|field| field.bounds)
    }
}
