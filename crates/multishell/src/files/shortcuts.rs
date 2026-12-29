//! The keys a file or All changes tab takes: Copy, Select All and find, and those that scroll its
//! text or, with Shift, grow the selection. No caret is drawn; see docs/design/files/file-tabs.md.

use gpui::Action;
use multishell_core::model::settings::{ShortcutOverrides, ShortcutPlatform};
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_ui::components::text_field::{Copy, SelectAll};
use multishell_ui::key_binding::{OwnedShortcut, Shortcut};

use super::diff::caret_movement::Stride;
use crate::find::{self, OpenFind};

pub(crate) const KEY_CONTEXT: &str = "FileTab";
/// The find field over a file or All changes tab.
pub(crate) const FIND_FIELD_KEY_CONTEXT: &str = "FileTab > TextField";

/// Picks `mac` on macOS and `other` elsewhere.
fn window_keys(platform: ShortcutPlatform, mac: &'static str, other: &'static str) -> &'static str {
    match platform {
        ShortcutPlatform::Linux => other,
        ShortcutPlatform::Mac => mac,
    }
}

#[derive(Clone, PartialEq, Action)]
#[action(namespace = files, no_json)]
pub(super) struct ScrollText {
    pub(super) stride: Stride,
    pub(super) direction: CycleDirection,
}

#[derive(Clone, PartialEq, Action)]
#[action(namespace = files, no_json)]
pub(super) struct GrowSelection {
    pub(super) stride: Stride,
    pub(super) direction: CycleDirection,
}

/// A file tab holds no shell, so Ctrl and a letter are free off macOS, where
/// Ctrl+F finds as well as the menu's keys.
pub(crate) fn shortcuts(shortcuts: &ShortcutOverrides) -> Vec<OwnedShortcut> {
    let platform = shortcuts.platform();
    let mut own: Vec<Shortcut> = vec![
        (window_keys(platform, "cmd-c", "ctrl-c"), Box::new(Copy)),
        (
            window_keys(platform, "cmd-a", "ctrl-a"),
            Box::new(SelectAll),
        ),
    ];
    if platform == ShortcutPlatform::Linux {
        own.push(("ctrl-f", Box::new(OpenFind)));
    }
    own.extend(scroll_and_selection_shortcuts(platform));
    let mut all = find::shortcuts(shortcuts);
    all.extend(
        own.into_iter()
            .map(|(keys, action)| (keys.to_owned(), action)),
    );
    all
}

fn scroll_and_selection_shortcuts(platform: ShortcutPlatform) -> Vec<Shortcut> {
    use CycleDirection::{Next, Previous};
    let scroll = |keys, stride, direction| -> Shortcut {
        (keys, Box::new(ScrollText { stride, direction }))
    };
    let grow = |keys, stride, direction| -> Shortcut {
        (keys, Box::new(GrowSelection { stride, direction }))
    };
    let mut shortcuts = vec![
        scroll("up", Stride::Row, Previous),
        scroll("down", Stride::Row, Next),
        scroll("pageup", Stride::Page, Previous),
        scroll("pagedown", Stride::Page, Next),
        scroll("home", Stride::Whole, Previous),
        scroll("end", Stride::Whole, Next),
        scroll(
            window_keys(platform, "cmd-up", "ctrl-home"),
            Stride::Whole,
            Previous,
        ),
        scroll(
            window_keys(platform, "cmd-down", "ctrl-end"),
            Stride::Whole,
            Next,
        ),
        grow("shift-left", Stride::Character, Previous),
        grow("shift-right", Stride::Character, Next),
        grow("shift-up", Stride::Row, Previous),
        grow("shift-down", Stride::Row, Next),
        grow("shift-pageup", Stride::Page, Previous),
        grow("shift-pagedown", Stride::Page, Next),
        grow("shift-home", Stride::Whole, Previous),
        grow("shift-end", Stride::Whole, Next),
        grow(
            window_keys(platform, "cmd-shift-up", "ctrl-shift-home"),
            Stride::Whole,
            Previous,
        ),
        grow(
            window_keys(platform, "cmd-shift-down", "ctrl-shift-end"),
            Stride::Whole,
            Next,
        ),
        grow(
            window_keys(platform, "alt-shift-left", "ctrl-shift-left"),
            Stride::Word,
            Previous,
        ),
        grow(
            window_keys(platform, "alt-shift-right", "ctrl-shift-right"),
            Stride::Word,
            Next,
        ),
    ];
    if platform == ShortcutPlatform::Mac {
        shortcuts.extend([
            grow("cmd-shift-left", Stride::RowEnd, Previous),
            grow("cmd-shift-right", Stride::RowEnd, Next),
            grow("alt-shift-up", Stride::Paragraph, Previous),
            grow("alt-shift-down", Stride::Paragraph, Next),
        ]);
    }
    shortcuts
}
