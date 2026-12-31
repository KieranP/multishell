//! The system's own panels, such as About, which GPUI has no window for.

use crate::shared_application::shared_application;

/// Closes the one with the keyboard, as its close button would, and answers whether one had it.
pub fn close_key_panel() -> bool {
    let Some(app) = shared_application() else {
        return false;
    };
    let Some(key) = app.keyWindow() else {
        return false;
    };
    let is_main = app.mainWindow().is_some_and(|main| main == key);
    if is_main || key.sheetParent().is_some() {
        return false;
    }
    key.performClose(None);
    true
}
