//! The Window menu's Minimize All, which GPUI has no call for.

use crate::shared_application::shared_application;

/// Every window of the app that can go to the Dock.
pub fn minimize_all() {
    if let Some(app) = shared_application() {
        app.miniaturizeAll(None);
    }
}
