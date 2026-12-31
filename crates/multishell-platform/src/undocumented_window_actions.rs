//! AppKit's Zoom All and Arrange in Front, which it runs for its own Window menu and documents
//! nowhere.
#![expect(
    unsafe_code,
    reason = "AppKit has no public call for either; see docs/develop/unsafe-code.md"
)]

use objc2::runtime::Sel;
use objc2::sel;

use crate::shared_application::shared_application;

pub fn zoom_all() {
    send(sel!(zoomAll:));
}

pub fn arrange_in_front() {
    send(sel!(alternateArrangeInFront:));
}

/// Whether anything took it: a macOS without the action does nothing.
fn send(action: Sel) -> bool {
    let Some(app) = shared_application() else {
        return false;
    };
    // SAFETY: both actions take one object, which may be nil, and AppKit sends an action only to
    // an object that responds to it. The app is had on the main thread alone.
    unsafe { app.sendAction_to_from(action, None, None) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_action_is_sent_off_the_main_thread() {
        assert!(!send(sel!(zoomAll:)));
    }
}
