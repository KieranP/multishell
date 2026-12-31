//! Ending what an input method is composing, which GPUI does for a click alone.

use gpui::App;

#[cfg(feature = "test-support")]
use crate::desktop_asks::{DesktopAsk, note_desktop_ask};

/// Has the input method forget its text, or its next key would bring all of it to whatever has the
/// keyboard then. Spawned, as AppKit may answer into the view being updated.
pub fn discard_composition(cx: &mut App) {
    #[cfg(feature = "test-support")]
    note_desktop_ask(DesktopAsk::DiscardComposition, cx);
    #[cfg(all(target_os = "macos", not(feature = "test-support")))]
    cx.spawn(async |_| {
        let main_thread = objc2::MainThreadMarker::new();
        let context = main_thread.and_then(objc2_app_kit::NSTextInputContext::currentInputContext);
        if let Some(context) = context {
            context.discardMarkedText();
        }
    })
    .detach();
    // GPUI's Linux platforms offer no call for it.
    #[cfg(all(not(target_os = "macos"), not(feature = "test-support")))]
    let _ = cx;
}
