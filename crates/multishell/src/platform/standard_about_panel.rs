//! AppKit's About panel with words of ours beside the version, which only its
//! options call takes. Docs/develop/rust-port.md lists the safe ways tried.
#![expect(unsafe_code, reason = "objc2 cannot check what the options hold")]

use objc2::MainThreadMarker;
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSAboutPanelOptionVersion, NSApplication};
use objc2_foundation::{NSDictionary, NSString};

/// `beside_version` is drawn in parentheses after the version. Whether the
/// panel was opened: not off the main thread, the only one AppKit draws on.
pub(super) fn show(beside_version: &str) -> bool {
    let Some(main_thread) = MainThreadMarker::new() else {
        return false;
    };
    // SAFETY: a constant string AppKit sets as it loads and never changes,
    // there since macOS 10.13.
    let key = unsafe { NSAboutPanelOptionVersion };
    let value = NSString::from_str(beside_version);
    let value: &AnyObject = &value;
    let options = NSDictionary::from_slices(&[key], &[value]);
    let app = NSApplication::sharedApplication(main_thread);
    // SAFETY: the one key is AppKit's own and holds the string it asks for.
    unsafe { app.orderFrontStandardAboutPanelWithOptions(&options) };
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_panel_is_opened_off_the_main_thread() {
        let is_shown = std::thread::spawn(|| show("1204")).join().unwrap();
        assert!(!is_shown);
    }
}
