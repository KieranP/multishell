//! The Mac's Help menu, which AppKit puts its search of every menu's items in
//! once told which menu it is. GPUI tells it of the Window menu alone.

use crate::shared_application::shared_application;

/// The last of the bar as it stands, so each bar set is told of again.
pub fn name_help_menu() {
    let Some(app) = shared_application() else {
        return;
    };
    let last = app
        .mainMenu()
        .and_then(|bar| bar.itemArray().lastObject()?.submenu());
    app.setHelpMenu(last.as_deref());
}
