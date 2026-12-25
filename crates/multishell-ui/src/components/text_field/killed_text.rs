//! What Ctrl+K and Cmd+Delete last took, which Ctrl+Y puts back in any field, as
//! AppKit keeps it apart from the clipboard.

use gpui::{App, BorrowAppContext, Global};

#[derive(Default)]
struct KilledText(String);

impl Global for KilledText {}

pub(super) fn killed_text(cx: &App) -> String {
    cx.try_global::<KilledText>()
        .map(|killed| killed.0.clone())
        .unwrap_or_default()
}

pub(super) fn keep_killed(text: &str, joins_last: bool, cx: &mut App) {
    cx.update_default_global(|killed: &mut KilledText, _| {
        if !joins_last {
            killed.0.clear();
        }
        killed.0.push_str(text);
    });
}
