//! The Window menu's Bring All to Front, which GPUI has no call for.

use crate::shared_application::shared_application;

/// Every window of the app over other apps', in the order they stand.
pub fn bring_all_to_front() {
    if let Some(app) = shared_application() {
        app.arrangeInFront(None);
    }
}
