//! The system's alert sound.

use gpui::App;

#[cfg(feature = "test-support")]
use crate::desktop_asks::{DesktopAsk, note_desktop_ask};

/// Deferred, as a click asks for it while its own window is being updated. A
/// test only counts it.
pub fn beep(cx: &mut App) {
    #[cfg(feature = "test-support")]
    note_desktop_ask(DesktopAsk::Beep, cx);
    #[cfg(not(feature = "test-support"))]
    cx.defer(|cx| {
        if let Some(window) = cx.active_window() {
            let _closed = window.update(cx, |_, window, _| window.play_system_bell());
        }
    });
}
