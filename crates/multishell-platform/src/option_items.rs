//! The Window menu's items that stand in for others while ⌥ is held. AppKit adds its own to
//! items with its own actions alone, which GPUI's have not.

use objc2_app_kit::{NSEventModifierFlags, NSMenu};

use crate::shared_application::shared_application;

/// Has each item titled one of `titles` stand in for the one above it while ⌥ is held. For each
/// bar set, as GPUI makes its items anew.
pub fn show_with_option(titles: &[String]) {
    if let Some(menu) = shared_application().and_then(|app| app.windowsMenu()) {
        pair_with_items_above(&menu, titles);
    }
}

/// AppKit pairs two items of one key whose modifiers differ.
fn pair_with_items_above(menu: &NSMenu, titles: &[String]) {
    let items = menu.itemArray().to_vec();
    for pair in items.windows(2) {
        let [above, item] = pair else {
            continue;
        };
        if !titles.contains(&item.title().to_string()) {
            continue;
        }
        if above.keyEquivalent().is_empty() {
            above.setKeyEquivalentModifierMask(NSEventModifierFlags::empty());
        }
        let with_option = above.keyEquivalentModifierMask() | NSEventModifierFlags::Option;
        item.setKeyEquivalentModifierMask(with_option);
        item.setAlternate(true);
    }
}
