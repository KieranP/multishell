//! The Mac's Help menu, which AppKit puts its search of every menu's items in
//! once told which menu it is. GPUI tells it of the Window menu alone.

use objc2::MainThreadMarker;
use objc2_app_kit::NSApplication;

/// The last of the bar as it stands, so each bar set is told of again.
pub(crate) fn name_help_menu() {
    let Some(main_thread) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(main_thread);
    let last = app
        .mainMenu()
        .and_then(|bar| bar.itemArray().lastObject()?.submenu());
    app.setHelpMenu(last.as_deref());
}
