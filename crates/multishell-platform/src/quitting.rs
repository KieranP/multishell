//! Ending the app, and answering a quit the system asked for.

use gpui::App;

#[cfg(feature = "test-support")]
use crate::desktop_asks::{DesktopAsk, note_desktop_ask};

/// Ends the app. A test only counts it.
pub fn quit(cx: &mut App) {
    #[cfg(feature = "test-support")]
    note_desktop_ask(DesktopAsk::Quit, cx);
    #[cfg(all(target_os = "macos", not(feature = "test-support")))]
    if crate::system_quit::allow() {
        return;
    }
    #[cfg(not(feature = "test-support"))]
    cx.quit();
}

/// The answer to a quit the system asked for, such as a log out, which this calls off.
pub fn keep_running() {
    #[cfg(all(target_os = "macos", not(feature = "test-support")))]
    crate::system_quit::refuse();
}
