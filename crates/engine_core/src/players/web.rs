//! What the page does for a roster: Web Locks, which serialize a synchronous store transaction across
//! same-origin tabs, and saving to its own profiles.

use super::{
    site_store::{parse_answer, Saver},
    SaveStatus,
};
use js_sys::{Function, Object, Promise, Reflect};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use wasm_bindgen::{prelude::*, JsCast};
use wasm_bindgen_futures::JsFuture;

pub(super) async fn locked(
    name: String,
    busy: SaveStatus,
    action: impl FnOnce() -> SaveStatus + 'static,
) -> Result<SaveStatus, JsValue> {
    let navigator = Reflect::get(&js_sys::global(), &"navigator".into())?;
    let locks = Reflect::get(&navigator, &"locks".into())?;
    let request = Reflect::get(&locks, &"request".into())?.dyn_into::<Function>()?;
    let options = Object::new();
    Reflect::set(&options, &"ifAvailable".into(), &JsValue::TRUE)?;
    let result = Rc::new(Cell::new(None));
    let completed = result.clone();
    let callback = Closure::once(move |lock: JsValue| {
        if !lock.is_null() && !lock.is_undefined() {
            completed.set(Some(action()));
        }
    });
    let promise = request
        .call3(&locks, &name.into(), &options, callback.as_ref())?
        .dyn_into::<Promise>()?;
    JsFuture::from(promise).await?;
    Ok(result.take().unwrap_or(busy))
}

thread_local! {
    static PAGE_SAVER: RefCell<Option<Function>> = const { RefCell::new(None) };
}

/// Let this game save its players to the page's own profiles.
///
/// Call it as soon as the bundle's `init` has resolved, and as `set_profile_saver?.(…)`: earlier
/// bundles lack the export. Without it a game asks nobody for a code or a color. `saver` takes one
/// request, `{"profile", "code", "color", "look"}` as JSON with only what changed, and a null profile
/// for a new one. It must always resolve, to `{"profile"}` as JSON or to `{"error"}` having saved nothing.
#[wasm_bindgen]
pub fn set_profile_saver(saver: Option<Function>) {
    PAGE_SAVER.with(|slot| *slot.borrow_mut() = saver);
}

pub(super) fn page_saver() -> Option<Saver> {
    let saver = PAGE_SAVER.with(|slot| slot.borrow().clone())?;
    Some(Rc::new(move |request: String| {
        let reply = Rc::new(RefCell::new(None));
        let answered = reply.clone();
        let sent = saver.call1(&JsValue::NULL, &request.into());
        wasm_bindgen_futures::spawn_local(async move {
            let answer = match sent.and_then(|sent| sent.dyn_into::<Promise>()) {
                Ok(promise) => JsFuture::from(promise).await,
                Err(error) => Err(error),
            };
            let answer = answer
                .map_err(|error| format!("{error:?}"))
                .and_then(|text| parse_answer(&text.as_string().unwrap_or_default()));
            *answered.borrow_mut() = Some(answer);
        });
        reply
    }))
}
