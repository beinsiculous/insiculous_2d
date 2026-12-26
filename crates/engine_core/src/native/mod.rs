//! What a build with a file system asks its platform: where the game's files are, and, on a
//! phone, what covers the edges of the screen.

#[cfg(target_os = "android")]
pub mod android;
#[cfg(any(target_os = "android", test))]
mod asset_bundle;
mod places;

pub use places::GamePlaces;

/// How far the notch and the system's bars reach over the window's edges.
#[cfg(any(target_os = "android", target_os = "ios"))]
pub(crate) fn safe_insets(window: &winit::window::Window) -> crate::touch::SafeInsets {
    #[cfg(target_os = "android")]
    let (surface, clear) = {
        use winit::platform::android::WindowExtAndroid;
        let (size, clear) = (window.inner_size(), window.content_rect());
        ((size.width, size.height), (clear.left, clear.top, clear.right, clear.bottom))
    };
    #[cfg(target_os = "ios")]
    let (surface, clear) = {
        let (size, clear) = (window.outer_size(), window.inner_size());
        let (left, top) = match (window.inner_position(), window.outer_position()) {
            (Ok(inner), Ok(outer)) => (inner.x - outer.x, inner.y - outer.y),
            _ => return crate::touch::SafeInsets::default(),
        };
        ((size.width, size.height), (left, top, left + clear.width as i32, top + clear.height as i32))
    };
    crate::touch::SafeInsets::around(surface, clear)
}
