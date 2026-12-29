//! Files, folders and addresses handed to the app the desktop opens each with.

use std::path::Path;

use gpui::App;

#[cfg(feature = "test-support")]
use crate::desktop_asks::{DesktopAsk, note_desktop_ask};

/// Shows `path` selected in Finder, or in Linux's file manager. A test only
/// records it, as GPUI's test platform panics on a reveal.
pub fn reveal_in_file_browser(path: &Path, cx: &mut App) {
    #[cfg(feature = "test-support")]
    note_desktop_ask(DesktopAsk::Reveal(path.to_path_buf()), cx);
    #[cfg(not(feature = "test-support"))]
    cx.reveal_path(path);
}

/// Hands a file or folder to the app the desktop opens it with. A test only
/// records it.
pub fn open_in_default_application(target: &Path, cx: &mut App) {
    #[cfg(feature = "test-support")]
    note_desktop_ask(
        DesktopAsk::OpenInDefaultApplication(target.to_path_buf()),
        cx,
    );
    #[cfg(not(feature = "test-support"))]
    cx.open_with_system(target);
}

/// Hands `url` to the app the desktop opens it with, saying whether one took
/// it. A test only records it.
#[cfg(feature = "test-support")]
pub fn open_url(url: &str, cx: &mut App) -> bool {
    note_desktop_ask(DesktopAsk::OpenUrl(url.to_owned()), cx);
    !url.contains(REFUSED_HOST_FOR_TEST)
}

#[cfg(feature = "test-support")]
pub const REFUSED_HOST_FOR_TEST: &str = "refused.invalid";

// GPUI's own drops NSWorkspace's answer.
#[cfg(all(target_os = "macos", not(feature = "test-support")))]
pub fn open_url(url: &str, _: &mut App) -> bool {
    objc2_foundation::NSURL::URLWithString(&objc2_foundation::NSString::from_str(url))
        .is_some_and(|url| objc2_app_kit::NSWorkspace::sharedWorkspace().openURL(&url))
}

/// GPUI logs a portal's refusal and answers nothing, so every link counts as taken.
#[cfg(all(target_os = "linux", not(feature = "test-support")))]
pub fn open_url(url: &str, cx: &mut App) -> bool {
    cx.open_url(url);
    true
}
