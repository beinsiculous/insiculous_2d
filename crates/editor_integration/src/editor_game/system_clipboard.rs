//! The host's text clipboard, kept apart from the editor's entity clipboard.

/// A host facility that copies text to the operating system clipboard.
pub trait TextClipboard: Send + Sync {
    /// Copy `text`, or return the refusal to show beside the status bar's Copy control.
    fn copy(&self, text: String) -> Result<(), String>;
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
pub(super) struct ArboardClipboard {
    // Linux serves the selection from its owner: dropping the last handle can drop the text.
    clipboard: std::sync::Mutex<Option<arboard::Clipboard>>,
}

#[cfg(not(target_arch = "wasm32"))]
impl TextClipboard for ArboardClipboard {
    fn copy(&self, text: String) -> Result<(), String> {
        let mut clipboard = self.clipboard.lock().map_err(|_| "the clipboard lock is poisoned".to_string())?;
        if clipboard.is_none() {
            *clipboard = Some(arboard::Clipboard::new().map_err(|error| error.to_string())?);
        }
        match clipboard.as_mut() {
            Some(clipboard) => clipboard.set_text(text).map_err(|error| error.to_string()),
            None => Err("the clipboard could not be initialized".to_string()),
        }
    }
}
