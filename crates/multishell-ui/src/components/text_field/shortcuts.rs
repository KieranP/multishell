//! The keys a text field takes, by the kind of field, and what each asks of it.

use gpui::{Action, App, Window, actions};
use multishell_core::shared::cycle_direction::CycleDirection;

use crate::components::tab_stepping;
use crate::key_binding::Shortcut;

actions!(
    text_field,
    [
        Commit,
        Cancel,
        DeleteBackward,
        DeleteForward,
        MoveLeft,
        MoveRight,
        SelectLeft,
        SelectRight,
        MoveWordLeft,
        MoveWordRight,
        SelectWordLeft,
        SelectWordRight,
        DeleteWordBackward,
        DeleteWordForward,
        MoveToStart,
        MoveToEnd,
        MoveToParagraphStart,
        MoveToParagraphEnd,
        DeleteToParagraphStart,
        DeleteToParagraphEnd,
        SelectAll,
        Copy,
        Cut,
        Paste,
        Undo,
        Redo,
        FocusNextField,
        FocusPreviousField,
        InsertLineBreak,
        MoveUp,
        MoveDown,
        SelectUp,
        SelectDown,
        MoveParagraphBackward,
        MoveParagraphForward,
        SelectParagraphBackward,
        SelectParagraphForward,
        SelectToParagraphStart,
        SelectToParagraphEnd,
        SelectToStart,
        SelectToEnd,
        MovePageUp,
        MovePageDown,
        SelectPageUp,
        SelectPageDown,
        ScrollPageUp,
        ScrollPageDown,
        Transpose,
        PutBackKilledText,
        InsertTab,
        SelectOnArrival,
    ]
);

pub const KEY_CONTEXT: &str = "TextField";
/// Only a multi-line field takes Up and Down, which a list under a one-line
/// field, such as the quick switcher's, keeps.
pub const MULTI_LINE_KEY_CONTEXT: &str = "MultiLineTextField";
pub(super) const MULTI_LINE_KEY_CONTEXTS: &str = "TextField MultiLineTextField";
/// A multi-line field in which Return breaks the line.
pub const DRAFT_KEY_CONTEXT: &str = "DraftTextField";
pub(super) const DRAFT_KEY_CONTEXTS: &str = "TextField MultiLineTextField DraftTextField";
/// Word left and right, selecting each way, and deleting each way.
const MAC_WORD_KEYS: [&str; 6] = [
    "alt-left",
    "alt-right",
    "alt-shift-left",
    "alt-shift-right",
    "alt-backspace",
    "alt-delete",
];
const WORD_KEYS: [&str; 6] = [
    "ctrl-left",
    "ctrl-right",
    "ctrl-shift-left",
    "ctrl-shift-right",
    "ctrl-backspace",
    "ctrl-delete",
];

/// GPUI matches modifiers exactly, so a key Shift does not change is bound with it too: it is
/// often still down from the letter before.
pub fn shortcuts() -> Vec<Shortcut> {
    let mut shortcuts: Vec<Shortcut> = vec![
        ("enter", Box::new(Commit)),
        ("shift-enter", Box::new(Commit)),
        ("escape", Box::new(Cancel)),
        ("backspace", Box::new(DeleteBackward)),
        ("shift-backspace", Box::new(DeleteBackward)),
        ("delete", Box::new(DeleteForward)),
        ("left", Box::new(MoveLeft)),
        ("right", Box::new(MoveRight)),
        ("shift-left", Box::new(SelectLeft)),
        ("shift-right", Box::new(SelectRight)),
        ("home", Box::new(MoveToStart)),
        ("end", Box::new(MoveToEnd)),
        ("shift-home", Box::new(SelectToStart)),
        ("shift-end", Box::new(SelectToEnd)),
        ("secondary-a", Box::new(SelectAll)),
        ("secondary-c", Box::new(Copy)),
        ("secondary-x", Box::new(Cut)),
        ("secondary-v", Box::new(Paste)),
        ("secondary-z", Box::new(Undo)),
        ("secondary-shift-z", Box::new(Redo)),
    ];
    shortcuts.extend(tab_stepping::shortcuts());
    let word_keys = if cfg!(target_os = "macos") {
        shortcuts.extend(appkit_editing_shortcuts());
        MAC_WORD_KEYS
    } else {
        WORD_KEYS
    };
    let word_actions: [Box<dyn Action>; 6] = [
        Box::new(MoveWordLeft),
        Box::new(MoveWordRight),
        Box::new(SelectWordLeft),
        Box::new(SelectWordRight),
        Box::new(DeleteWordBackward),
        Box::new(DeleteWordForward),
    ];
    shortcuts.extend(word_keys.into_iter().zip(word_actions));
    shortcuts
}

/// Every key a field deletes backward with, by a character, a word or a paragraph.
pub fn delete_backward_keys() -> impl Iterator<Item = &'static str> {
    let deletes_backward = |action: &dyn Action| {
        let action = action.as_any();
        action.is::<DeleteBackward>()
            || action.is::<DeleteWordBackward>()
            || action.is::<DeleteToParagraphStart>()
    };
    let keys = shortcuts().into_iter();
    keys.filter_map(move |(key, action)| deletes_backward(&*action).then_some(key))
}

/// What AppKit's own key bindings give every Mac text field.
fn appkit_editing_shortcuts() -> Vec<Shortcut> {
    vec![
        ("ctrl-a", Box::new(MoveToParagraphStart)),
        ("ctrl-e", Box::new(MoveToParagraphEnd)),
        ("ctrl-b", Box::new(MoveLeft)),
        ("ctrl-f", Box::new(MoveRight)),
        ("ctrl-h", Box::new(DeleteBackward)),
        ("ctrl-d", Box::new(DeleteForward)),
        ("ctrl-k", Box::new(DeleteToParagraphEnd)),
        ("ctrl-t", Box::new(Transpose)),
        ("ctrl-y", Box::new(PutBackKilledText)),
        ("ctrl-backspace", Box::new(DeleteBackward)),
        ("shift-delete", Box::new(DeleteForward)),
        ("alt-shift-backspace", Box::new(DeleteWordBackward)),
        ("ctrl-alt-backspace", Box::new(DeleteWordBackward)),
        ("cmd-backspace", Box::new(DeleteToParagraphStart)),
        ("cmd-shift-backspace", Box::new(DeleteToParagraphStart)),
        ("ctrl-left", Box::new(MoveToParagraphStart)),
        ("ctrl-right", Box::new(MoveToParagraphEnd)),
        ("ctrl-shift-left", Box::new(SelectToParagraphStart)),
        ("ctrl-shift-right", Box::new(SelectToParagraphEnd)),
        ("cmd-left", Box::new(MoveToParagraphStart)),
        ("cmd-right", Box::new(MoveToParagraphEnd)),
        ("cmd-shift-left", Box::new(SelectToParagraphStart)),
        ("cmd-shift-right", Box::new(SelectToParagraphEnd)),
        ("cmd-up", Box::new(MoveToStart)),
        ("cmd-down", Box::new(MoveToEnd)),
        ("cmd-shift-up", Box::new(SelectToStart)),
        ("cmd-shift-down", Box::new(SelectToEnd)),
        ("alt-up", Box::new(MoveParagraphBackward)),
        ("alt-down", Box::new(MoveParagraphForward)),
        ("alt-shift-up", Box::new(SelectParagraphBackward)),
        ("alt-shift-down", Box::new(SelectParagraphForward)),
        ("cmd-.", Box::new(Cancel)),
    ]
}

/// Option+Return breaks the line, as in an AppKit field, while Return still
/// commits.
pub fn multi_line_shortcuts() -> Vec<Shortcut> {
    let mut shortcuts: Vec<Shortcut> = vec![
        ("alt-enter", Box::new(InsertLineBreak)),
        ("up", Box::new(MoveUp)),
        ("down", Box::new(MoveDown)),
        ("shift-up", Box::new(SelectUp)),
        ("shift-down", Box::new(SelectDown)),
        ("shift-pageup", Box::new(SelectPageUp)),
        ("shift-pagedown", Box::new(SelectPageDown)),
    ];
    // The page keys scroll in AppKit and take the caret along in GTK.
    let page_and_line_keys: Vec<Shortcut> = if cfg!(target_os = "macos") {
        vec![
            ("ctrl-p", Box::new(MoveUp)),
            ("ctrl-n", Box::new(MoveDown)),
            ("pageup", Box::new(ScrollPageUp)),
            ("pagedown", Box::new(ScrollPageDown)),
            ("alt-pageup", Box::new(MovePageUp)),
            ("alt-pagedown", Box::new(MovePageDown)),
            ("ctrl-v", Box::new(MovePageDown)),
        ]
    } else {
        vec![
            ("pageup", Box::new(MovePageUp)),
            ("pagedown", Box::new(MovePageDown)),
        ]
    };
    shortcuts.extend(page_and_line_keys);
    shortcuts
}

/// Bound after `shortcuts` and a find bar's `field_shortcuts`, whose Shift+Return this takes.
pub fn draft_shortcuts() -> Vec<Shortcut> {
    vec![
        ("enter", Box::new(InsertLineBreak)),
        ("shift-enter", Box::new(InsertLineBreak)),
        ("secondary-enter", Box::new(Commit)),
        ("tab", Box::new(InsertTab)),
    ]
}

/// Tab's way on, by which a one-line field is reached with its text selected.
pub fn focus_next_field(window: &mut Window, cx: &mut App) {
    tab_stepping::step(CycleDirection::Next, window, cx);
    window.dispatch_action(Box::new(SelectOnArrival), cx);
}

pub fn focus_previous_field(window: &mut Window, cx: &mut App) {
    tab_stepping::step(CycleDirection::Previous, window, cx);
    window.dispatch_action(Box::new(SelectOnArrival), cx);
}
