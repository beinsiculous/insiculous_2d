//! Web Locks serialize a synchronous store transaction across same-origin tabs.

use super::SaveStatus;
use js_sys::{Function, Object, Promise, Reflect};
use std::{cell::Cell, rc::Rc};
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
