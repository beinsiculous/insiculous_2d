//! One view model backs the drawn controls and the platform accessibility tree.
#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use native::Access;
#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(target_arch = "wasm32")]
pub(crate) use web::{frame_presented, page_tab, picture_allowed, sharing_picture, Access};

#[cfg(all(test, not(target_arch = "wasm32")))]
thread_local! {
    pub(super) static SHARING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(all(test, not(target_arch = "wasm32")))]
pub(super) fn sharing_picture() -> bool {
    SHARING.get()
}

#[derive(Clone, PartialEq, Default, serde::Serialize)]
pub(super) struct View {
    pub heading: String,
    pub labels: Vec<String>,
    pub focus: usize,
    pub message: String,
    pub name: Option<String>,
    /// Which controls can be on, and whether they are. Empty when none can.
    pub pressed: Vec<Option<bool>>,
    /// Where the box for the name is drawn, as its left, top, width and height from 0 to 1 of the
    /// canvas. The page lays the real one over it, so a tap there opens a phone's own keyboard.
    pub field: Option<[f32; 4]>,
    /// The most characters the box takes when they are letters of a code, and 0 for a name.
    pub letters: usize,
    /// The arrow keys move the way they point, and not along a list.
    pub is_grid: bool,
    /// The game draws controls big enough for a finger. Without them a page shows its own.
    pub has_pictures: bool,
}

#[derive(serde::Deserialize)]
pub(super) enum Command {
    Press(usize),
    Focus(usize),
    Replace(String),
    Back,
    Navigate(i8),
    Adjust(i8),
    /// Across, then down.
    Move(i8, i8),
    /// How far down the canvas what can still be seen of it starts and ends, from 0 to 1, while a
    /// phone's keyboard is up.
    InView(f32, f32),
    Done,
}

#[derive(Default)]
enum Surface {
    #[default]
    Game,
    Dialog,
    Returning,
}

/// A game may finish drawing the dialog before it draws the underlying menu
/// again. Bridge just that frame so a blank announcement cannot swallow the
/// returning choice. A second blank frame means gameplay really has resumed.
#[derive(Default)]
struct MenuSelection {
    last: String,
    surface: Surface,
}

impl MenuSelection {
    fn open(&mut self) {
        self.surface = Surface::Dialog;
    }

    fn close(&mut self) {
        if matches!(self.surface, Surface::Dialog) {
            self.surface = Surface::Returning;
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn holds_surface(&self) -> bool {
        matches!(self.surface, Surface::Dialog | Surface::Returning)
    }

    fn choice(&mut self, label: &str) -> Option<&str> {
        match self.surface {
            Surface::Dialog => return None,
            Surface::Returning if label.is_empty() => {}
            _ => label.clone_into(&mut self.last),
        }
        self.surface = Surface::Game;
        Some(&self.last)
    }
}
