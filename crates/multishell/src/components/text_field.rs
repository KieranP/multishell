//! A text field, themed by its owner: Return commits, Escape cancels, and
//! every edit is reported. One line scrolls across; `multi_line` wraps and
//! grows between its limits, then scrolls down. GPUI has no field of its own.

mod edit_history;
mod edited_text;
mod field_layout;
mod field_text;

use std::ops::{Range, RangeInclusive};
use std::rc::Rc;

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, EntityInputHandler, EventEmitter,
    FocusHandle, Focusable, Hsla, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels,
    Point, Render, Role, ScrollEvent, SharedString, Subscription, UTF16Selection, Window, actions,
    div, prelude::*, px, size,
};

use crate::app::Shortcut;
use edit_history::EditHistory;
use edited_text::EditedText;
use field_layout::{FieldLayout, scroll_within};
use field_text::FieldText;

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
    ]
);

pub(crate) const KEY_CONTEXT: &str = "TextField";
/// Only a multi-line field takes Up and Down, which a list under a one-line
/// field, such as the quick switcher's, keeps.
pub(crate) const MULTI_LINE_KEY_CONTEXT: &str = "MultiLineTextField";
const MULTI_LINE_KEY_CONTEXTS: &str = "TextField MultiLineTextField";
/// A multi-line field in which Return breaks the line.
pub(crate) const DRAFT_KEY_CONTEXT: &str = "DraftTextField";
const DRAFT_KEY_CONTEXTS: &str = "TextField MultiLineTextField DraftTextField";
const CARET_WIDTH: f32 = 1.0;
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

pub(crate) fn shortcuts() -> Vec<Shortcut> {
    let mut shortcuts: Vec<Shortcut> = vec![
        ("enter", Box::new(Commit)),
        ("escape", Box::new(Cancel)),
        ("backspace", Box::new(DeleteBackward)),
        ("delete", Box::new(DeleteForward)),
        ("left", Box::new(MoveLeft)),
        ("right", Box::new(MoveRight)),
        ("shift-left", Box::new(SelectLeft)),
        ("shift-right", Box::new(SelectRight)),
        ("home", Box::new(MoveToStart)),
        ("end", Box::new(MoveToEnd)),
        ("secondary-a", Box::new(SelectAll)),
        ("secondary-c", Box::new(Copy)),
        ("secondary-x", Box::new(Cut)),
        ("secondary-v", Box::new(Paste)),
        ("secondary-z", Box::new(Undo)),
        ("secondary-shift-z", Box::new(Redo)),
        ("tab", Box::new(FocusNextField)),
        ("shift-tab", Box::new(FocusPreviousField)),
    ];
    // Option moves by word on macOS, as Command moves to an end; Ctrl does elsewhere.
    let word_keys = if cfg!(target_os = "macos") {
        shortcuts.push(("cmd-left", Box::new(MoveToStart)));
        shortcuts.push(("cmd-right", Box::new(MoveToEnd)));
        shortcuts.extend(appkit_editing_shortcuts());
        MAC_WORD_KEYS
    } else {
        WORD_KEYS
    };
    let word_actions: [Box<dyn gpui::Action>; 6] = [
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
        ("cmd-backspace", Box::new(DeleteToParagraphStart)),
    ]
}

/// Option+Return breaks the line, as in an AppKit field, while Return still
/// commits.
pub(crate) fn multi_line_shortcuts() -> Vec<Shortcut> {
    let mut shortcuts: Vec<Shortcut> = vec![
        ("alt-enter", Box::new(InsertLineBreak)),
        ("up", Box::new(MoveUp)),
        ("down", Box::new(MoveDown)),
        ("shift-up", Box::new(SelectUp)),
        ("shift-down", Box::new(SelectDown)),
    ];
    if cfg!(target_os = "macos") {
        shortcuts.push(("ctrl-p", Box::new(MoveUp)));
        shortcuts.push(("ctrl-n", Box::new(MoveDown)));
    }
    shortcuts
}

/// Bound after `field_shortcuts` of a find bar, whose Shift+Return this takes
/// in a file tab.
pub(crate) fn draft_shortcuts() -> Vec<Shortcut> {
    vec![
        ("enter", Box::new(InsertLineBreak)),
        ("shift-enter", Box::new(InsertLineBreak)),
        ("secondary-enter", Box::new(Commit)),
    ]
}

/// What happened to the field's text, for its owner to act on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TextFieldEvent {
    Changed(String),
    Commit(String),
    Cancel,
}

/// The colours a field takes from the area it is drawn in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TextFieldColors {
    pub(crate) text: Hsla,
    pub(crate) placeholder: Hsla,
    pub(crate) selection: Hsla,
}

pub(crate) struct TextField {
    focus_handle: FocusHandle,
    edited: EditedText,
    history: EditHistory,
    keeps_history: bool,
    placeholder: SharedString,
    /// What a screen reader calls it, blank where its placeholder says that.
    spoken_name: SharedString,
    colors: TextFieldColors,
    commits_when_left: bool,
    /// What each edit's text is put through, as a branch name's dashes.
    rewrite: Option<fn(&str) -> String>,
    is_read_only: bool,
    is_selecting_with_pointer: bool,
    /// The lines a multi-line field is tall at least and at most; `None` on one line.
    line_limits: Option<RangeInclusive<usize>>,
    breaks_lines_on_return: bool,
    is_aligned_right: bool,
    fills_height: bool,
    /// Across on one line, down on several.
    scroll: Point<Pixels>,
    /// An edit moved the caret, so the next paint scrolls it into sight.
    reveals_caret: bool,
    /// As last drawn, so the draw after the keyboard arrives reveals the field.
    had_keyboard: bool,
    /// Where a run of Up and Down began, so a short line between keeps it.
    goal_x: Option<Pixels>,
    last_layout: Option<Rc<FieldLayout>>,
    last_bounds: Option<Bounds<Pixels>>,
    _blur: Subscription,
}

impl EventEmitter<TextFieldEvent> for TextField {}

impl TextField {
    /// An empty field; the builders below set what a use needs.
    pub(crate) fn new(
        colors: TextFieldColors,
        window: &mut Window,
        cx: &mut Context<TextField>,
    ) -> TextField {
        let focus_handle = cx.focus_handle().tab_stop(true);
        let blur = cx.on_blur(&focus_handle, window, |field, _, cx| field.leave(cx));
        TextField {
            focus_handle,
            edited: EditedText::new(""),
            history: EditHistory::default(),
            keeps_history: true,
            placeholder: SharedString::default(),
            spoken_name: SharedString::default(),
            colors,
            commits_when_left: false,
            rewrite: None,
            is_read_only: false,
            is_selecting_with_pointer: false,
            line_limits: None,
            breaks_lines_on_return: false,
            is_aligned_right: false,
            fills_height: false,
            scroll: Point::default(),
            reveals_caret: true,
            had_keyboard: false,
            goal_x: None,
            last_layout: None,
            last_bounds: None,
            _blur: blur,
        }
    }

    /// Starts with `text`, all of it selected.
    pub(crate) fn with_text(mut self, text: &str) -> TextField {
        self.edited.reset(text);
        self
    }

    pub(crate) fn with_placeholder(mut self, placeholder: SharedString) -> TextField {
        self.placeholder = placeholder;
        self
    }

    /// For a field whose placeholder is an example or says what blank means.
    pub(crate) fn spoken_as(mut self, name: impl Into<SharedString>) -> TextField {
        self.spoken_name = name.into();
        self
    }

    /// Wraps and keeps line breaks, as tall as its text within `lines`.
    pub(crate) fn multi_line(mut self, lines: RangeInclusive<usize>) -> TextField {
        self.line_limits = Some(lines);
        self.edited = self.edited.clone().keeping_line_breaks();
        self
    }

    /// Each line ends at the field's right edge, as a number's does and a
    /// grouped form's value.
    pub(crate) fn aligned_right(mut self) -> TextField {
        self.is_aligned_right = true;
        self
    }

    /// For a multi-line field: as tall as what holds it, whatever its text.
    pub(crate) fn filling_height(mut self) -> TextField {
        self.fills_height = true;
        self
    }

    /// Return breaks the line and Command+Return commits, as for a comment.
    pub(crate) fn breaking_lines_on_return(mut self) -> TextField {
        self.breaks_lines_on_return = true;
        self
    }

    /// Wrapping text to select and copy, with no caret, which Tab passes by.
    pub(crate) fn selectable_text(
        text: &str,
        colors: TextFieldColors,
        window: &mut Window,
        cx: &mut Context<TextField>,
    ) -> TextField {
        let mut field = TextField::new(colors, window, cx)
            .multi_line(1..=usize::MAX)
            .with_text(text);
        field.edited.move_to_start();
        field.is_read_only = true;
        field.focus_handle = field.focus_handle.tab_stop(false);
        field
    }

    /// Commits when focus or a click goes elsewhere, as an edit made in place
    /// does; a search field keeps its text and says nothing.
    pub(crate) fn commits_when_left(mut self) -> TextField {
        self.commits_when_left = true;
        self
    }

    /// Undo and Redo do nothing in it.
    pub(crate) fn without_undo(mut self) -> TextField {
        self.keeps_history = false;
        self
    }

    /// Puts the text through `rewrite` at each edit, once an input method is
    /// done composing.
    pub(crate) fn rewriting_text(mut self, rewrite: fn(&str) -> String) -> TextField {
        self.rewrite = Some(rewrite);
        self
    }

    /// A prompt that follows what the field is for, as the quick switcher's scope.
    pub(crate) fn set_placeholder(
        &mut self,
        placeholder: SharedString,
        cx: &mut Context<TextField>,
    ) {
        if self.placeholder != placeholder {
            self.placeholder = placeholder;
            cx.notify();
        }
    }

    /// Text that can still be selected and copied, while its form is busy.
    pub(crate) fn set_read_only(&mut self, is_read_only: bool, cx: &mut Context<TextField>) {
        if self.is_read_only != is_read_only {
            self.is_read_only = is_read_only;
            cx.notify();
        }
    }

    /// The colours of the area it is drawn in, which changed.
    pub(crate) fn set_colors(&mut self, colors: TextFieldColors, cx: &mut Context<TextField>) {
        if self.colors != colors {
            self.colors = colors;
            cx.notify();
        }
    }

    pub(crate) fn text(&self) -> &str {
        self.edited.text()
    }

    /// An input method's text is in it and may yet be changed or dropped.
    pub(crate) fn is_composing(&self) -> bool {
        self.edited.marked().is_some()
    }

    /// Empties the field, reporting the change as an edit would.
    pub(crate) fn clear(&mut self, cx: &mut Context<TextField>) {
        self.set_text("", cx);
    }

    /// Replaces the text as an edit would, caret at its end and nothing to undo.
    /// Text already held is left alone: an owner writes back what was typed.
    pub(crate) fn set_text(&mut self, text: &str, cx: &mut Context<TextField>) {
        if text != self.edited.text() {
            self.start_over_with(text, cx);
        }
    }

    /// As `set_text`, where the field now stands for something else, so that no
    /// undo brings back what was typed for the last.
    pub(crate) fn start_over_with(&mut self, text: &str, cx: &mut Context<TextField>) {
        self.edit(
            |edited| {
                edited.reset(text);
                edited.move_to_end();
            },
            cx,
        );
        self.history = EditHistory::default();
    }

    fn leave(&mut self, cx: &mut Context<TextField>) {
        if self.commits_when_left {
            cx.emit(TextFieldEvent::Commit(self.edited.text().to_owned()));
        }
    }

    fn edit(&mut self, change: impl FnOnce(&mut EditedText), cx: &mut Context<TextField>) {
        let before = self.edited.clone();
        change(&mut self.edited);
        if let Some(rewrite) = self.rewrite {
            self.edited.rewrite(rewrite);
        }
        if self.is_read_only && self.edited.text() != before.text() {
            self.edited = before;
            return;
        }
        if self.keeps_history {
            self.history.record(&before, &self.edited);
        }
        self.edited_from(&before, cx);
    }

    /// Round `rewrite`, which the text it brings back has been through.
    fn step_history(
        &mut self,
        step: impl FnOnce(&mut EditHistory, &mut EditedText),
        cx: &mut Context<TextField>,
    ) {
        let before = self.edited.clone();
        step(&mut self.history, &mut self.edited);
        self.edited_from(&before, cx);
    }

    fn edited_from(&mut self, before: &EditedText, cx: &mut Context<TextField>) {
        self.reveals_caret = true;
        self.goal_x = None;
        if self.edited.text() != before.text() {
            cx.emit(TextFieldEvent::Changed(self.edited.text().to_owned()));
        }
        cx.notify();
    }

    fn commit(&mut self, _: &Commit, _: &mut Window, cx: &mut Context<TextField>) {
        cx.emit(TextFieldEvent::Commit(self.edited.text().to_owned()));
    }

    fn cancel(&mut self, _: &Cancel, _: &mut Window, cx: &mut Context<TextField>) {
        cx.emit(TextFieldEvent::Cancel);
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<TextField>) {
        let selected = self.edited.selected_text();
        if !selected.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(selected.to_owned()));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<TextField>) {
        if self.is_read_only {
            return;
        }
        self.copy(&Copy, window, cx);
        self.edit(|edited| edited.replace(None, ""), cx);
    }

    fn paste(&mut self, _: &Paste, _: &mut Window, cx: &mut Context<TextField>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.edit(|edited| edited.replace(None, &text), cx);
        }
    }

    /// A line up or down from the caret, at the column the run of moves began in.
    fn move_vertically(&mut self, is_down: bool, is_selecting: bool, cx: &mut Context<Self>) {
        let Some(layout) = self.last_layout.clone() else {
            return;
        };
        let caret = self.edited.caret();
        let x = self.goal_x.unwrap_or_else(|| layout.position_of(caret).x);
        let to = if is_down {
            layout.offset_below(caret, x, self.edited.text().len())
        } else {
            layout.offset_above(caret, x)
        };
        self.edit(
            |edited| match is_selecting {
                true => edited.select_to(to),
                false => edited.place_caret(to),
            },
            cx,
        );
        self.goal_x = Some(x);
    }

    /// The scroll across one line, before its start where shorter text is held
    /// at the right edge.
    fn aligned(&self, scroll: f32, view: f32, content: f32) -> Pixels {
        match self.is_aligned_right {
            true => px(scroll.min(content - view)),
            false => px(scroll),
        }
    }

    /// From window coordinates, through the scroll, to the text's offset.
    fn offset_at(&self, position: Point<Pixels>) -> usize {
        let (Some(bounds), Some(layout)) = (self.last_bounds, self.last_layout.as_ref()) else {
            return 0;
        };
        layout.offset_at(position - bounds.origin + self.scroll)
    }

    /// The click is the field's alone: a row holding it would otherwise take
    /// it as its own and move the keyboard away. Stopping it skips GPUI's focus.
    fn pointer_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        window.focus(&self.focus_handle, cx);
        self.is_selecting_with_pointer = true;
        let offset = self.offset_at(event.position);
        if event.modifiers.shift {
            self.edit(|edited| edited.select_to(offset), cx);
        } else {
            self.edit(|edited| edited.place_caret(offset), cx);
        }
    }

    fn pointer_moved(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.is_selecting_with_pointer {
            let offset = self.offset_at(event.position);
            self.edit(|edited| edited.select_to(offset), cx);
        }
    }

    /// Taken only when the text moves, so a field with nowhere to scroll
    /// leaves the wheel to what holds it.
    fn wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let (Some(bounds), Some(layout)) = (self.last_bounds, self.last_layout.as_ref()) else {
            return;
        };
        let delta = event.delta.pixel_delta(layout.line_height());
        let before = self.scroll;
        if self.line_limits.is_some() {
            let scrolled = f32::from(self.scroll.y - delta.y);
            let view = f32::from(bounds.size.height);
            self.scroll.y = px(scroll_within(scrolled, view, f32::from(layout.height())));
        } else {
            let scrolled = f32::from(self.scroll.x - delta.x);
            let content = f32::from(layout.width()) + CARET_WIDTH;
            let view = f32::from(bounds.size.width);
            self.scroll.x = self.aligned(scroll_within(scrolled, view, content), view, content);
        }
        if self.scroll != before {
            cx.stop_propagation();
            cx.notify();
        }
    }
}

impl Focusable for TextField {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for TextField {
    fn render(&mut self, _: &mut Window, cx: &mut Context<TextField>) -> impl IntoElement {
        let key_context = match self.line_limits {
            Some(_) if self.breaks_lines_on_return => DRAFT_KEY_CONTEXTS,
            Some(_) => MULTI_LINE_KEY_CONTEXTS,
            None => KEY_CONTEXT,
        };
        let role = match self.line_limits {
            Some(_) if self.is_read_only => Role::Label,
            Some(_) => Role::MultilineTextInput,
            None => Role::TextInput,
        };
        let name = match self.spoken_name.is_empty() {
            true => &self.placeholder,
            false => &self.spoken_name,
        };
        let has_example = !self.spoken_name.is_empty() && !self.placeholder.is_empty();
        div()
            .id("text-field")
            .role(role)
            .when(!name.is_empty(), |field| field.aria_label(name.clone()))
            .when(has_example, |field| {
                field.aria_placeholder(self.placeholder.clone())
            })
            .aria_value(self.text().to_owned())
            .key_context(key_context)
            .track_focus(&self.focus_handle)
            .cursor(CursorStyle::IBeam)
            .w_full()
            .when(self.fills_height, |field| field.h_full())
            .on_action(cx.listener(Self::commit))
            .on_action(cx.listener(Self::cancel))
            .on_action(|_: &FocusNextField, window, cx| window.focus_next(cx))
            .on_action(|_: &FocusPreviousField, window, cx| window.focus_prev(cx))
            .on_action(cx.listener(|field, _: &DeleteBackward, _, cx| {
                field.edit(EditedText::delete_backward, cx)
            }))
            .on_action(cx.listener(|field, _: &DeleteForward, _, cx| {
                field.edit(EditedText::delete_forward, cx)
            }))
            .on_action(
                cx.listener(|field, _: &MoveLeft, _, cx| field.edit(EditedText::move_left, cx)),
            )
            .on_action(
                cx.listener(|field, _: &MoveRight, _, cx| field.edit(EditedText::move_right, cx)),
            )
            .on_action(
                cx.listener(|field, _: &SelectLeft, _, cx| field.edit(EditedText::select_left, cx)),
            )
            .on_action(
                cx.listener(|field, _: &SelectRight, _, cx| {
                    field.edit(EditedText::select_right, cx)
                }),
            )
            .on_action(cx.listener(|field, _: &MoveWordLeft, _, cx| {
                field.edit(EditedText::move_word_left, cx)
            }))
            .on_action(cx.listener(|field, _: &MoveWordRight, _, cx| {
                field.edit(EditedText::move_word_right, cx)
            }))
            .on_action(cx.listener(|field, _: &SelectWordLeft, _, cx| {
                field.edit(EditedText::select_word_left, cx)
            }))
            .on_action(cx.listener(|field, _: &SelectWordRight, _, cx| {
                field.edit(EditedText::select_word_right, cx)
            }))
            .on_action(cx.listener(|field, _: &DeleteWordBackward, _, cx| {
                field.edit(EditedText::delete_word_backward, cx)
            }))
            .on_action(cx.listener(|field, _: &DeleteWordForward, _, cx| {
                field.edit(EditedText::delete_word_forward, cx)
            }))
            .on_action(cx.listener(|field, _: &MoveToStart, _, cx| {
                field.edit(EditedText::move_to_start, cx)
            }))
            .on_action(
                cx.listener(|field, _: &MoveToEnd, _, cx| field.edit(EditedText::move_to_end, cx)),
            )
            .on_action(cx.listener(|field, _: &MoveToParagraphStart, _, cx| {
                field.edit(EditedText::move_to_paragraph_start, cx)
            }))
            .on_action(cx.listener(|field, _: &MoveToParagraphEnd, _, cx| {
                field.edit(EditedText::move_to_paragraph_end, cx)
            }))
            .on_action(cx.listener(|field, _: &DeleteToParagraphStart, _, cx| {
                field.edit(EditedText::delete_to_paragraph_start, cx)
            }))
            .on_action(cx.listener(|field, _: &DeleteToParagraphEnd, _, cx| {
                field.edit(EditedText::delete_to_paragraph_end, cx)
            }))
            .on_action(
                cx.listener(|field, _: &SelectAll, _, cx| field.edit(EditedText::select_all, cx)),
            )
            .on_action(cx.listener(|field, _: &InsertLineBreak, _, cx| {
                field.edit(|edited| edited.replace(None, "\n"), cx)
            }))
            .on_action(
                cx.listener(|field, _: &MoveUp, _, cx| field.move_vertically(false, false, cx)),
            )
            .on_action(
                cx.listener(|field, _: &MoveDown, _, cx| field.move_vertically(true, false, cx)),
            )
            .on_action(
                cx.listener(|field, _: &SelectUp, _, cx| field.move_vertically(false, true, cx)),
            )
            .on_action(
                cx.listener(|field, _: &SelectDown, _, cx| field.move_vertically(true, true, cx)),
            )
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::paste))
            // Only with a step to take: the Edit menu greys what nothing listens for.
            .when(self.history.can_undo(), |field| {
                field.on_action(
                    cx.listener(|field, _: &Undo, _, cx| field.step_history(EditHistory::undo, cx)),
                )
            })
            .when(self.history.can_redo(), |field| {
                field.on_action(
                    cx.listener(|field, _: &Redo, _, cx| field.step_history(EditHistory::redo, cx)),
                )
            })
            .on_mouse_down(MouseButton::Left, cx.listener(Self::pointer_down))
            // A click on chrome that takes no focus would not blur the field.
            .on_mouse_down_out(cx.listener(|field, _, _, cx| field.leave(cx)))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|field, _, _, _| field.is_selecting_with_pointer = false),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|field, _, _, _| field.is_selecting_with_pointer = false),
            )
            .on_mouse_move(cx.listener(Self::pointer_moved))
            .on_scroll(cx.listener(Self::wheel))
            .child(FieldText { field: cx.entity() })
    }
}

impl EntityInputHandler for TextField {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.edited.range_from_utf16(&range);
        actual_range.replace(self.edited.range_to_utf16(&range));
        self.edited.text().get(range).map(str::to_owned)
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.edited.range_to_utf16(&self.edited.selection()),
            reversed: self.edited.is_reversed(),
        })
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = self.edited.range_from_utf16(&range);
        self.edit(|edited| edited.set_selection(range), cx);
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.edited.text().encode_utf16().count())
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.edited
            .marked()
            .map(|range| self.edited.range_to_utf16(&range))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.edit(EditedText::unmark, cx);
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range.map(|range| self.edited.range_from_utf16(&range));
        self.edit(|edited| edited.replace(range, text), cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range.map(|range| self.edited.range_from_utf16(&range));
        // The selection is counted within the new text, in its own UTF-16.
        let selected = selected.map(|range| {
            let within = EditedText::new(text);
            within.range_from_utf16(&range)
        });
        self.edit(|edited| edited.replace_and_mark(range, text, selected), cx);
    }

    /// The first line's part of `range`, where an input method puts its window.
    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let layout = self.last_layout.as_ref()?;
        let range = self.edited.range_from_utf16(&range);
        let origin = bounds.origin - self.scroll;
        let first = layout
            .range_boxes(range.clone())
            .into_iter()
            .next()
            .unwrap_or_else(|| {
                let at = layout.position_of(range.start);
                Bounds::new(at, size(px(0.0), layout.line_height()))
            });
        Some(Bounds::new(first.origin + origin, first.size))
    }

    fn character_index_for_point(
        &mut self,
        position: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        self.last_bounds?.localize(&position)?;
        Some(self.edited.offset_to_utf16(self.offset_at(position)))
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Entity, TestAppContext, hsla, point};

    use super::*;

    struct TwoFields {
        first: Entity<TextField>,
        second: Entity<TextField>,
    }

    impl Render for TwoFields {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().child(self.first.clone()).child(self.second.clone())
        }
    }

    fn colors() -> TextFieldColors {
        TextFieldColors {
            text: hsla(0.0, 0.0, 0.0, 1.0),
            placeholder: hsla(0.0, 0.0, 0.5, 1.0),
            selection: hsla(0.6, 0.5, 0.5, 0.3),
        }
    }

    struct NarrowField {
        field: Entity<TextField>,
    }

    impl Render for NarrowField {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().w(px(100.0)).child(self.field.clone())
        }
    }

    fn narrow_field(
        cx: &mut TestAppContext,
        build: impl FnOnce(TextField) -> TextField + 'static,
    ) -> (Entity<TextField>, &mut gpui::VisualTestContext) {
        cx.update(|cx| {
            crate::app::bind_keys_in(KEY_CONTEXT, shortcuts(), cx);
            crate::app::bind_keys_in(MULTI_LINE_KEY_CONTEXT, multi_line_shortcuts(), cx);
        });
        let (view, cx) = cx.add_window_view(|window, cx| NarrowField {
            field: cx.new(|cx| build(TextField::new(colors(), window, cx))),
        });
        let field = view.read_with(cx, |view, _| view.field.clone());
        cx.update(|window, cx| window.focus(&field.focus_handle(cx), cx));
        cx.run_until_parked();
        (field, cx)
    }

    fn caret_bounds(
        field: &Entity<TextField>,
        cx: &mut gpui::VisualTestContext,
    ) -> (Bounds<Pixels>, Bounds<Pixels>) {
        cx.update(|window, cx| {
            field.update(cx, |field, cx| {
                let bounds = field.last_bounds.expect("the field drawn");
                let caret = field.edited.offset_to_utf16(field.edited.caret());
                let caret = field
                    .bounds_for_range(caret..caret, bounds, window, cx)
                    .expect("the caret placed");
                (bounds, caret)
            })
        })
    }

    #[test]
    fn the_caret_at_the_end_of_a_line_longer_than_the_field_stays_inside_it() {
        let mut cx = TestAppContext::single();
        let (field, cx) = narrow_field(&mut cx, |field| field);
        field.update(cx, |field, cx| {
            field.set_text("a branch name far longer than the field is wide", cx)
        });
        cx.run_until_parked();

        let (bounds, caret) = caret_bounds(&field, cx);

        assert!(caret.left() >= bounds.left(), "{caret:?} in {bounds:?}");
        assert!(caret.right() <= bounds.right(), "{caret:?} in {bounds:?}");
    }

    #[test]
    fn each_line_of_a_tall_field_aligned_right_ends_at_its_right_edge_and_takes_clicks_there() {
        let mut cx = TestAppContext::single();
        let (field, cx) = narrow_field(&mut cx, |field| field.multi_line(3..=8).aligned_right());
        field.update(cx, |field, cx| field.set_text("ab\ncdef", cx));
        cx.run_until_parked();
        let line_height = line_height_of(&field, cx);

        let (bounds, caret) = caret_bounds(&field, cx);
        assert_eq!(caret.left(), bounds.right() - px(CARET_WIDTH));

        let first_line = point(bounds.left() + px(1.0), bounds.top() + line_height / 2.0);
        cx.simulate_click(first_line, gpui::Modifiers::none());
        assert_eq!(caret_of(&field, cx), 0);
        let (_, caret) = caret_bounds(&field, cx);
        assert!(caret.left() > bounds.center().x, "{caret:?} in {bounds:?}");

        let first_line_end = point(bounds.right() - px(1.0), first_line.y);
        cx.simulate_click(first_line_end, gpui::Modifiers::none());
        assert_eq!(caret_of(&field, cx), 2);
        let (_, caret) = caret_bounds(&field, cx);
        assert_eq!(caret.left(), bounds.right() - px(CARET_WIDTH));
    }

    #[test]
    fn a_wrapped_line_aligned_right_is_selected_where_it_is_drawn() {
        let mut cx = TestAppContext::single();
        let (field, cx) = narrow_field(&mut cx, |field| field.multi_line(1..=8).aligned_right());
        field.update(cx, |field, cx| {
            field.set_text("several words that wrap to a short end", cx)
        });
        cx.run_until_parked();

        let boxes = field.read_with(cx, |field, _| {
            let layout = field.last_layout.as_ref().expect("laid out");
            layout.range_boxes(0..field.edited.text().len())
        });

        assert!(boxes.len() > 1, "{boxes:?}");
        let right_edge = px(100.0 - CARET_WIDTH);
        for line in &boxes {
            let gap = (line.right() - right_edge).abs();
            assert!(gap < px(0.01), "{line:?} ends at {right_edge:?}");
        }
    }

    #[test]
    fn a_field_aligned_right_ends_its_text_at_its_right_edge_and_takes_clicks_there() {
        let mut cx = TestAppContext::single();
        let (field, cx) = narrow_field(&mut cx, TextField::aligned_right);
        field.update(cx, |field, cx| field.set_text("3000", cx));
        cx.run_until_parked();

        let (bounds, caret) = caret_bounds(&field, cx);
        assert_eq!(caret.left(), bounds.right() - px(CARET_WIDTH));

        cx.simulate_event(ScrollEvent {
            position: bounds.center(),
            delta: gpui::ScrollDelta::Pixels(point(px(-20.0), px(0.0))),
            ..Default::default()
        });
        cx.simulate_click(
            point(bounds.left() + px(1.0), bounds.center().y),
            gpui::Modifiers::none(),
        );
        assert_eq!(caret_of(&field, cx), 0);
        let (_, caret) = caret_bounds(&field, cx);
        assert!(caret.left() > bounds.center().x, "{caret:?} in {bounds:?}");

        field.update(cx, |field, cx| {
            field.set_text("a number far longer than the field is wide", cx)
        });
        cx.run_until_parked();
        let (bounds, caret) = caret_bounds(&field, cx);
        assert_eq!(caret.left(), bounds.right() - px(CARET_WIDTH));
    }

    fn text_of(field: &Entity<TextField>, cx: &mut gpui::VisualTestContext) -> String {
        field.read_with(cx, |field, _| field.edited.text().to_owned())
    }

    fn caret_of(field: &Entity<TextField>, cx: &mut gpui::VisualTestContext) -> usize {
        field.read_with(cx, |field, _| field.edited.caret())
    }

    fn line_height_of(field: &Entity<TextField>, cx: &mut gpui::VisualTestContext) -> Pixels {
        field.read_with(cx, |field, _| {
            field.last_layout.as_ref().expect("laid out").line_height()
        })
    }

    fn height_of(field: &Entity<TextField>, cx: &mut gpui::VisualTestContext) -> Pixels {
        field.read_with(cx, |field, _| field.last_bounds.expect("drawn").size.height)
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn controls_editing_keys_move_and_delete_within_the_carets_paragraph() {
        for (key, caret, text, caret_after) in [
            ("ctrl-a", 5, "ab\ncdef\ng", 3),
            ("ctrl-e", 4, "ab\ncdef\ng", 7),
            ("ctrl-b", 5, "ab\ncdef\ng", 4),
            ("ctrl-f", 5, "ab\ncdef\ng", 6),
            ("ctrl-d", 5, "ab\ncdf\ng", 5),
            ("ctrl-h", 5, "ab\ncef\ng", 4),
            ("ctrl-k", 5, "ab\ncd\ng", 5),
            ("ctrl-k", 7, "ab\ncdefg", 7),
            ("cmd-backspace", 5, "ab\nef\ng", 3),
            ("cmd-backspace", 3, "abcdef\ng", 2),
            ("ctrl-p", 4, "ab\ncdef\ng", 1),
            ("ctrl-n", 1, "ab\ncdef\ng", 4),
        ] {
            let mut cx = TestAppContext::single();
            let (field, cx) = narrow_field(&mut cx, |field| field.multi_line(3..=8));
            field.update(cx, |field, cx| field.set_text("ab\ncdef\ng", cx));
            cx.run_until_parked();
            field.update(cx, |field, cx| {
                field.edit(|edited| edited.place_caret(caret), cx)
            });
            cx.run_until_parked();

            cx.simulate_keystrokes(key);

            assert_eq!(text_of(&field, cx), text, "{key} at {caret}");
            assert_eq!(caret_of(&field, cx), caret_after, "{key} at {caret}");
        }
    }

    #[test]
    fn option_return_breaks_the_line_and_return_still_commits() {
        let mut cx = TestAppContext::single();
        let (field, cx) = narrow_field(&mut cx, |field| field.multi_line(3..=8));
        let commits = Rc::new(std::cell::RefCell::new(Vec::new()));
        let heard = commits.clone();
        cx.update(|_, cx| {
            cx.subscribe(&field, move |_, event: &TextFieldEvent, _| {
                heard.borrow_mut().push(event.clone());
            })
            .detach()
        });

        cx.simulate_input("fix");
        cx.simulate_keystrokes("alt-enter");
        cx.simulate_input("it");
        cx.simulate_keystrokes("enter");

        assert_eq!(text_of(&field, cx), "fix\nit");
        assert_eq!(
            commits.borrow().last(),
            Some(&TextFieldEvent::Commit("fix\nit".to_owned()))
        );
    }

    #[test]
    fn a_one_line_field_takes_no_line_break_from_option_return() {
        let mut cx = TestAppContext::single();
        let (field, cx) = narrow_field(&mut cx, |field| field);

        cx.simulate_input("fix");
        cx.simulate_keystrokes("alt-enter");

        assert_eq!(text_of(&field, cx), "fix");
    }

    #[test]
    fn a_multi_line_field_grows_from_its_least_lines_to_its_most_then_scrolls() {
        let mut cx = TestAppContext::single();
        let (field, cx) = narrow_field(&mut cx, |field| field.multi_line(3..=8));
        let line = line_height_of(&field, cx);
        assert_eq!(height_of(&field, cx), line * 3.0);

        field.update(cx, |field, cx| field.set_text("1\n2\n3\n4\n5", cx));
        cx.run_until_parked();
        assert_eq!(height_of(&field, cx), line * 5.0);

        field.update(cx, |field, cx| {
            field.set_text("1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12", cx)
        });
        cx.run_until_parked();
        assert_eq!(height_of(&field, cx), line * 8.0);
        let scroll = field.read_with(cx, |field, _| field.scroll.y);
        assert_eq!(scroll, line * 4.0);
        let (bounds, caret) = caret_bounds(&field, cx);
        assert!(caret.bottom() <= bounds.bottom(), "{caret:?} in {bounds:?}");
    }

    #[test]
    fn a_long_line_wraps_onto_the_next_rather_than_running_past_the_field() {
        let mut cx = TestAppContext::single();
        let (field, cx) = narrow_field(&mut cx, |field| field.multi_line(3..=8));

        field.update(cx, |field, cx| {
            field.set_text("start the agent on a task that wraps", cx)
        });
        cx.run_until_parked();

        let (bounds, caret) = caret_bounds(&field, cx);
        assert!(caret.right() <= bounds.right(), "{caret:?} in {bounds:?}");
        assert!(caret.top() > bounds.top(), "{caret:?} in {bounds:?}");
    }

    #[test]
    fn up_and_down_move_the_caret_a_line_keeping_its_column() {
        let mut cx = TestAppContext::single();
        let (field, cx) = narrow_field(&mut cx, |field| field.multi_line(3..=8));
        field.update(cx, |field, cx| field.set_text("abcd\nx\nabcd", cx));
        cx.run_until_parked();
        field.update(cx, |field, cx| {
            field.edit(|edited| edited.place_caret(3), cx)
        });
        cx.run_until_parked();

        cx.simulate_keystrokes("down");
        assert_eq!(caret_of(&field, cx), "abcd\nx".len());
        cx.simulate_keystrokes("down");
        assert_eq!(caret_of(&field, cx), "abcd\nx\nabc".len());
        cx.simulate_keystrokes("up up");
        assert_eq!(caret_of(&field, cx), 3);
        cx.simulate_keystrokes("up");
        assert_eq!(caret_of(&field, cx), 0);
    }

    #[test]
    fn shift_down_selects_to_the_same_column_a_line_down() {
        let mut cx = TestAppContext::single();
        let (field, cx) = narrow_field(&mut cx, |field| field.multi_line(3..=8));
        field.update(cx, |field, cx| field.set_text("ab\ncd", cx));
        cx.run_until_parked();
        field.update(cx, |field, cx| {
            field.edit(|edited| edited.place_caret(1), cx)
        });
        cx.run_until_parked();

        cx.simulate_keystrokes("shift-down");

        let selected = field.read_with(cx, |field, _| field.edited.selected_text().to_owned());
        assert_eq!(selected, "b\nc");
    }

    #[test]
    fn a_click_on_a_later_line_puts_the_caret_on_that_line() {
        let mut cx = TestAppContext::single();
        let (field, cx) = narrow_field(&mut cx, |field| field.multi_line(3..=8));
        field.update(cx, |field, cx| field.set_text("ab\ncd\nef", cx));
        cx.run_until_parked();
        let line = line_height_of(&field, cx);
        let bounds = field.read_with(cx, |field, _| field.last_bounds.expect("drawn"));

        cx.simulate_click(
            bounds.origin + point(px(0.0), line * 1.5),
            gpui::Modifiers::none(),
        );

        assert_eq!(caret_of(&field, cx), "ab\n".len());
    }

    #[test]
    fn an_input_methods_window_goes_under_the_line_it_composes_on() {
        let mut cx = TestAppContext::single();
        let (field, cx) = narrow_field(&mut cx, |field| field.multi_line(3..=8));
        field.update(cx, |field, cx| field.set_text("ab\ncd", cx));
        cx.run_until_parked();
        let line = line_height_of(&field, cx);

        let (bounds, caret) = caret_bounds(&field, cx);

        assert_eq!(caret.top(), bounds.top() + line);
    }

    #[test]
    fn the_wheel_scrolls_a_tall_field_and_holds_at_its_last_line() {
        let mut cx = TestAppContext::single();
        let (field, cx) = narrow_field(&mut cx, |field| field.multi_line(3..=3));
        field.update(cx, |field, cx| field.set_text("1\n2\n3\n4\n5", cx));
        cx.run_until_parked();
        field.update(cx, |field, cx| field.edit(EditedText::move_to_start, cx));
        cx.run_until_parked();
        let line = line_height_of(&field, cx);
        let bounds = field.read_with(cx, |field, _| field.last_bounds.expect("drawn"));

        cx.simulate_event(ScrollEvent {
            position: bounds.center(),
            delta: gpui::ScrollDelta::Pixels(point(px(0.0), -line * 10.0)),
            ..Default::default()
        });

        let scroll = field.read_with(cx, |field, _| field.scroll.y);
        assert_eq!(scroll, line * 2.0);
    }

    #[test]
    fn undo_and_redo_step_through_the_field_telling_its_owner_each_text() {
        let mut cx = TestAppContext::single();
        let (field, cx) = narrow_field(&mut cx, |field| {
            field.rewriting_text(|text| text.replace(' ', "-"))
        });
        let changes = Rc::new(std::cell::RefCell::new(Vec::new()));
        let heard = changes.clone();
        cx.update(|_, cx| {
            cx.subscribe(&field, move |_, event: &TextFieldEvent, _| {
                if let TextFieldEvent::Changed(text) = event {
                    heard.borrow_mut().push(text.clone());
                }
            })
            .detach();
            cx.write_to_clipboard(ClipboardItem::new_string("fix the menu".to_owned()));
        });

        cx.simulate_input("my ");
        cx.simulate_keystrokes("secondary-v");
        assert_eq!(text_of(&field, cx), "my-fix-the-menu");
        changes.borrow_mut().clear();
        cx.simulate_keystrokes("secondary-z secondary-z secondary-shift-z");

        assert_eq!(*changes.borrow(), ["my-", "", "my-"]);
        assert_eq!(text_of(&field, cx), "my-");
    }

    #[test]
    fn each_field_undoes_its_own_edits_alone() {
        let mut cx = TestAppContext::single();
        cx.update(|cx| crate::app::bind_keys_in(KEY_CONTEXT, shortcuts(), cx));
        let (fields, cx) = cx.add_window_view(|window, cx| TwoFields {
            first: cx.new(|cx| TextField::new(colors(), window, cx)),
            second: cx.new(|cx| TextField::new(colors(), window, cx)),
        });
        let texts = |cx: &mut gpui::VisualTestContext| {
            fields.read_with(cx, |fields, cx| {
                [&fields.first, &fields.second].map(|it| it.read(cx).text().to_owned())
            })
        };
        cx.update(|window, cx| window.focus(&fields.read(cx).first.focus_handle(cx), cx));
        cx.run_until_parked();
        cx.simulate_input("one");
        cx.simulate_keystrokes("tab");

        cx.simulate_keystrokes("secondary-z");
        assert_eq!(texts(cx), ["one", ""]);

        cx.simulate_input("two");
        cx.simulate_keystrokes("secondary-z secondary-z");
        assert_eq!(texts(cx), ["one", ""]);

        cx.simulate_keystrokes("shift-tab secondary-z secondary-shift-z secondary-z");
        assert_eq!(texts(cx), ["", ""]);
    }

    #[test]
    fn text_the_owner_sets_cannot_be_undone_but_writing_back_what_was_typed_can() {
        let mut cx = TestAppContext::single();
        let (field, cx) = narrow_field(&mut cx, |field| field);
        cx.simulate_input("ac");
        cx.simulate_keystrokes("left");
        cx.simulate_input("b");
        field.update(cx, |field, cx| field.set_text("abc", cx));
        assert_eq!(caret_of(&field, cx), 2);
        cx.simulate_keystrokes("secondary-z");
        assert_eq!(text_of(&field, cx), "ac");

        field.update(cx, |field, cx| field.set_text("other", cx));
        cx.simulate_keystrokes("secondary-z secondary-shift-z");
        assert_eq!(text_of(&field, cx), "other");
    }

    #[test]
    fn text_set_while_typing_leaves_the_caret_at_its_end_so_typing_carries_on() {
        let mut cx = TestAppContext::single();
        let (field, cx) = cx.add_window_view(|window, cx| TextField::new(colors(), window, cx));
        cx.update(|window, cx| window.focus(&field.focus_handle(cx), cx));
        cx.run_until_parked();
        field.update(cx, |field, cx| field.set_text("my-", cx));
        cx.run_until_parked();

        cx.simulate_input("b");

        let text = field.read_with(cx, |field, _| field.edited.text().to_owned());
        assert_eq!(text, "my-b");
    }

    #[test]
    fn a_click_on_a_field_without_the_keyboard_gives_it_the_keyboard() {
        let mut cx = TestAppContext::single();
        let (fields, cx) = cx.add_window_view(|window, cx| TwoFields {
            first: cx.new(|cx| TextField::new(colors(), window, cx)),
            second: cx.new(|cx| TextField::new(colors(), window, cx)),
        });
        cx.update(|window, cx| window.focus(&fields.read(cx).first.focus_handle(cx), cx));
        cx.run_until_parked();
        let second = fields.read_with(cx, |fields, _| fields.second.clone());
        let bounds = second
            .read_with(cx, |field, _| field.last_bounds)
            .expect("the second field drawn");

        cx.simulate_click(bounds.center(), gpui::Modifiers::none());

        let is_focused = cx.update(|window, cx| second.focus_handle(cx).is_focused(window));
        assert!(is_focused);
    }

    #[test]
    fn tab_moves_to_the_next_field_and_shift_tab_back() {
        let mut cx = TestAppContext::single();
        cx.update(|cx| crate::app::bind_keys_in(KEY_CONTEXT, shortcuts(), cx));
        let colors = colors();
        let (fields, cx) = cx.add_window_view(|window, cx| TwoFields {
            first: cx.new(|cx| TextField::new(colors, window, cx)),
            second: cx.new(|cx| TextField::new(colors, window, cx)),
        });
        let focused_field = |cx: &mut gpui::VisualTestContext| {
            cx.update(|window, cx| {
                let fields = fields.read(cx);
                let is_on = |field: &Entity<TextField>| field.focus_handle(cx).is_focused(window);
                (is_on(&fields.first), is_on(&fields.second))
            })
        };
        cx.update(|window, cx| window.focus(&fields.read(cx).first.focus_handle(cx), cx));
        cx.run_until_parked();

        cx.simulate_keystrokes("tab");
        assert_eq!(focused_field(cx), (false, true));

        cx.simulate_keystrokes("shift-tab");
        assert_eq!(focused_field(cx), (true, false));
    }
}
