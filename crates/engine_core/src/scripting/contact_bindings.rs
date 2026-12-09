//! Rhai bindings for `ScriptContact` and `ScriptView::contact` queries.

use std::rc::Rc;

use rhai::{Dynamic, Engine, ImmutableString};

use super::view::{ScriptContact, ScriptView, SelfView};

fn contact_value(contact: Option<ScriptContact>) -> Dynamic {
    contact.map_or(Dynamic::UNIT, Dynamic::from)
}

/// Register the `ScriptContact` value type and `view.contact(...)` overloads.
pub(crate) fn register_contact_bindings(engine: &mut Engine) {
    engine.register_type_with_name::<ScriptContact>("ScriptContact");
    engine.register_get("point", |contact: &mut ScriptContact| contact.point);
    engine.register_get("normal", |contact: &mut ScriptContact| contact.normal);

    engine.register_fn(
        "contact",
        |view: &mut Rc<ScriptView>, first: &str, second: &str| {
            contact_value(view.contact(first, second))
        },
    );
    engine.register_fn(
        "contact",
        |view: &mut Rc<ScriptView>, first: ImmutableString, second: ImmutableString| {
            contact_value(view.contact(first.as_str(), second.as_str()))
        },
    );
    engine.register_fn(
        "contact",
        |view: &mut Rc<ScriptView>, me: Rc<SelfView>, other: &str| {
            contact_value(view.contact_with(&me, other))
        },
    );
    engine.register_fn(
        "contact",
        |view: &mut Rc<ScriptView>, me: Rc<SelfView>, other: ImmutableString| {
            contact_value(view.contact_with(&me, other.as_str()))
        },
    );
}
