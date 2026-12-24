//! Whether files a game can start without are still on their way.
//!
//! A web bundle fetches its music after the title screen is up, so a song asked for at `init` may
//! have no files yet. That is a song to wait for, not a song that failed. Natively every file is on
//! the disk and nothing is ever on its way.

use std::cell::Cell;

thread_local! {
    static ARRIVING: Cell<bool> = const { Cell::new(false) };
}

/// Whether some of the game's files have not arrived and still may.
pub(crate) fn arriving() -> bool {
    ARRIVING.with(Cell::get)
}

/// Said by the page's boot when it leaves files for later, and again once every one of them has
/// arrived or been given up.
#[cfg(any(target_arch = "wasm32", test, feature = "test-support"))]
pub(crate) fn set_arriving(arriving: bool) {
    ARRIVING.with(|cell| cell.set(arriving));
}
