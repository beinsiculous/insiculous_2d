//! One view model backs the drawn controls and the platform accessibility tree.
#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use native::Access;
#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(target_arch = "wasm32")]
pub(crate) use web::{page_tab, Access};

#[derive(Clone, PartialEq, Default, serde::Serialize)]
pub(super) struct View {
    pub heading: String,
    pub labels: Vec<String>,
    pub focus: usize,
    pub message: String,
    pub name: Option<String>,
}

#[derive(serde::Deserialize)]
pub(super) enum Command {
    Press(usize),
    Focus(usize),
    Replace(String),
    Back,
    Navigate(i8),
    Adjust(i8),
    Done,
}
