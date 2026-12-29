//! What the app copies, and whether the clipboard holds anything Paste takes: asked as the app
//! comes to the front, so the menus follow it at no cost. See docs/design/shortcuts.md.

use gpui::{App, ClipboardItem, Global};

#[derive(Default)]
struct KnownClipboard {
    has_nothing_to_paste: bool,
}

impl Global for KnownClipboard {}

pub fn copy_text(text: String, cx: &mut App) {
    set_has_nothing_to_paste(text.is_empty(), cx);
    cx.write_to_clipboard(ClipboardItem::new_string(text));
}

/// Writes no entry at all, as an empty text would still be offered to paste.
pub fn clear_clipboard(cx: &mut App) {
    set_has_nothing_to_paste(true, cx);
    cx.write_to_clipboard(ClipboardItem {
        entries: Vec::new(),
    });
}

/// Other apps copy while they are in front, so this one looks as it comes back.
pub fn look(cx: &mut App) {
    let has_something = multishell_platform::has_something_to_paste(cx);
    set_has_nothing_to_paste(!has_something, cx);
}

pub fn has_nothing_to_paste(cx: &App) -> bool {
    cx.try_global::<KnownClipboard>()
        .is_some_and(|known| known.has_nothing_to_paste)
}

fn set_has_nothing_to_paste(has_nothing: bool, cx: &mut App) {
    if has_nothing_to_paste(cx) == has_nothing {
        return;
    }
    cx.set_global(KnownClipboard {
        has_nothing_to_paste: has_nothing,
    });
    cx.refresh_windows();
}
