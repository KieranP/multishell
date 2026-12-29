//! Making the app the active one, which showing a window of its does not.

use gpui::App;

#[cfg(feature = "test-support")]
use crate::desktop_asks::{DesktopAsk, note_desktop_ask};

/// Over whatever app is in front.
pub fn bring_app_forward(cx: &mut App) {
    #[cfg(feature = "test-support")]
    note_desktop_ask(DesktopAsk::BringForward, cx);
    cx.activate(true);
}
