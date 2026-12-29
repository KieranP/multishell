//! A text field, themed by its owner, as GPUI has none: Return commits, Escape cancels and every
//! edit is reported. `multi_line` wraps, grows, then scrolls.

mod caret_blink;
mod drag_autoscroll;
mod dropped_files;
mod edit_history;
mod edited_text;
mod editing_menu;
mod field_layout;
mod field_scroll;
mod field_text;
mod input_method;
mod key_actions;
mod killed_text;
mod pointer_selection;
mod shortcuts;

use std::ops::RangeInclusive;
use std::rc::Rc;

use gpui::{
    App, Axis, Bounds, Context, CursorStyle, ElementId, Entity, EventEmitter, FocusHandle,
    Focusable, Hsla, IntoElement, MouseButton, Pixels, Point, Render, Role, SharedString,
    Subscription, Window, div, prelude::*,
};
use multishell_platform::discard_composition;

use super::context_menu::ContextMenuColors;
use super::scroll_bar::scroll_bar;
use crate::appearance::Appearance;
use crate::clipboard::copy_text;
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};
use caret_blink::CaretBlink;
use edit_history::EditHistory;
use edited_text::EditedText;
use field_layout::FieldLayout;
use field_scroll::FieldLines;
use field_text::FieldText;
use killed_text::{keep_killed, killed_text};
use pointer_selection::PointerSelection;
pub use shortcuts::*;

const CARET_WIDTH: f32 = 1.0;

pub const TEXT_FIELD_SCROLL_BAR: &str = "text-field-scroll-bar";

/// What happened to the field's text, for its owner to act on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TextFieldEvent {
    Changed(String),
    Commit(String),
    Cancel,
}

/// The colours a field takes from the area it is drawn in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextFieldColors {
    pub text: Hsla,
    pub caret: Hsla,
    pub placeholder: Hsla,
    pub selection: Hsla,
    pub menu: ContextMenuColors,
}

impl TextFieldColors {
    /// Of a field drawn straight on the section's background.
    pub fn of(theme: &Theme, section: InterfaceSection) -> TextFieldColors {
        let color = |key| theme.interface_color(key, section);
        TextFieldColors {
            text: color(InterfaceColorKey::Text),
            caret: color(InterfaceColorKey::Text),
            placeholder: color(InterfaceColorKey::TextTertiary),
            selection: color(InterfaceColorKey::SelectionBackground),
            menu: ContextMenuColors::of(theme),
        }
    }

    /// Of a field drawn in a well of the section's field background.
    pub fn in_well(theme: &Theme, section: InterfaceSection) -> TextFieldColors {
        let color = |key| theme.interface_color(key, section);
        TextFieldColors {
            text: color(InterfaceColorKey::FieldText),
            caret: color(InterfaceColorKey::FieldText),
            placeholder: color(InterfaceColorKey::FieldTextSecondary),
            selection: color(InterfaceColorKey::SelectionBackground),
            menu: ContextMenuColors::of(theme),
        }
    }
}

/// Text to select and copy, whose selection stays from draw to draw. `text` is
/// read once a `key`, so the key changes with it.
pub fn kept_selectable_text(
    key: impl Into<ElementId>,
    text: &str,
    colors: TextFieldColors,
    window: &mut Window,
    cx: &mut App,
) -> Entity<TextField> {
    let field = window.use_keyed_state(key, cx, |window, cx| {
        TextField::selectable_text(text, colors, window, cx)
    });
    field.update(cx, |field, cx| field.set_colors(colors, cx));
    field
}

/// Keeps the field in the colours the theme in force gives it.
pub fn recolor_with_theme(
    field: &Entity<TextField>,
    colors_in: impl Fn(&Theme) -> TextFieldColors + 'static,
    cx: &mut App,
) -> Subscription {
    let field = field.downgrade();
    cx.observe_global::<Appearance>(move |cx| {
        let colors = colors_in(cx.global::<Appearance>().theme);
        let _field_gone = field.update(cx, |field, cx| field.set_colors(colors, cx));
    })
}

pub struct TextField {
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
    pointer_selection: Option<PointerSelection>,
    /// The lines a multi-line field is tall at least and at most; `None` on one line.
    line_limits: Option<RangeInclusive<usize>>,
    breaks_lines_on_return: bool,
    is_aligned_right: bool,
    fills_height: bool,
    has_scroll_bar: bool,
    /// Across on one line, down on several.
    scroll: Point<Pixels>,
    /// An edit moved the caret, so the next paint scrolls it into sight.
    reveals_caret: bool,
    /// As last drawn, so the draw after the keyboard arrives reveals the field.
    had_keyboard: bool,
    /// GPUI leaves the focus on a field no longer drawn.
    has_left_since_drawn: bool,
    /// Where a run of Up and Down began, so a short line between keeps it.
    goal_x: Option<Pixels>,
    caret_blink: CaretBlink,
    /// The last key was Ctrl+K, so what another takes joins what it took.
    is_killing: bool,
    /// Where the right click that opened its menu fell, in the window.
    menu: Option<Point<Pixels>>,
    last_layout: Option<Rc<FieldLayout>>,
    last_bounds: Option<Bounds<Pixels>>,
    _blur: Subscription,
}

impl EventEmitter<TextFieldEvent> for TextField {}

impl TextField {
    /// An empty field; the builders below set what a use needs.
    pub fn new(
        colors: TextFieldColors,
        window: &mut Window,
        cx: &mut Context<TextField>,
    ) -> TextField {
        let focus_handle = cx.focus_handle().tab_stop(true);
        let blur = cx.on_blur(&focus_handle, window, |field, _, cx| {
            field.has_left_since_drawn = true;
            field.leave(cx);
        });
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
            pointer_selection: None,
            line_limits: None,
            breaks_lines_on_return: false,
            is_aligned_right: false,
            fills_height: false,
            has_scroll_bar: false,
            scroll: Point::default(),
            reveals_caret: true,
            had_keyboard: false,
            has_left_since_drawn: false,
            goal_x: None,
            caret_blink: CaretBlink::new(cx.background_executor().now()),
            is_killing: false,
            menu: None,
            last_layout: None,
            last_bounds: None,
            _blur: blur,
        }
    }

    /// Starts with `text`, all of it selected.
    pub fn with_text(mut self, text: &str) -> TextField {
        self.edited.reset(text);
        self
    }

    pub fn with_placeholder(mut self, placeholder: SharedString) -> TextField {
        self.placeholder = placeholder;
        self
    }

    /// For a field whose placeholder is an example or says what blank means.
    pub fn spoken_as(mut self, name: impl Into<SharedString>) -> TextField {
        self.spoken_name = name.into();
        self
    }

    /// Wraps and keeps line breaks, as tall as its text within `lines`.
    pub fn multi_line(mut self, lines: RangeInclusive<usize>) -> TextField {
        self.line_limits = Some(lines);
        self.edited = self.edited.clone().keeping_line_breaks();
        self
    }

    /// Each line ends at the field's right edge, as a number's does and a
    /// grouped form's value.
    pub fn aligned_right(mut self) -> TextField {
        self.is_aligned_right = true;
        self
    }

    /// For a multi-line field: as tall as what holds it, whatever its text.
    pub fn filling_height(mut self) -> TextField {
        self.fills_height = true;
        self
    }

    /// For a multi-line field: a bar over its edge while its text does not fit.
    fn with_scroll_bar(mut self) -> TextField {
        self.has_scroll_bar = true;
        self
    }

    /// Return breaks the line and Command+Return commits, as for a comment.
    fn breaking_lines_on_return(mut self) -> TextField {
        self.breaks_lines_on_return = true;
        self
    }

    /// For a script, message or comment typed in a `text_editor_box`.
    pub fn filling_an_editor_box(self) -> TextField {
        self.multi_line(1..=usize::MAX)
            .filling_height()
            .with_scroll_bar()
            .breaking_lines_on_return()
    }

    /// Wrapping text to select and copy, with no caret, which Tab passes by.
    pub fn selectable_text(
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
    pub fn commits_when_left(mut self) -> TextField {
        self.commits_when_left = true;
        self
    }

    /// Undo and Redo do nothing in it.
    pub fn without_undo(mut self) -> TextField {
        self.keeps_history = false;
        self
    }

    /// Puts the text through `rewrite` at each edit, once an input method is
    /// done composing.
    pub fn rewriting_text(mut self, rewrite: fn(&str) -> String) -> TextField {
        self.rewrite = Some(rewrite);
        self
    }

    /// A prompt that follows what the field is for, as the quick switcher's scope.
    pub fn set_placeholder(&mut self, placeholder: SharedString, cx: &mut Context<TextField>) {
        if self.placeholder != placeholder {
            self.placeholder = placeholder;
            cx.notify();
        }
    }

    /// Text that can still be selected and copied, while its form is busy.
    pub fn set_read_only(&mut self, is_read_only: bool, cx: &mut Context<TextField>) {
        if self.is_read_only != is_read_only {
            self.is_read_only = is_read_only;
            cx.notify();
        }
    }

    #[cfg(test)]
    pub(super) fn colors_for_test(&self) -> TextFieldColors {
        self.colors
    }

    /// The colours of the area it is drawn in, which changed.
    pub fn set_colors(&mut self, colors: TextFieldColors, cx: &mut Context<TextField>) {
        if self.colors != colors {
            self.colors = colors;
            cx.notify();
        }
    }

    pub fn text(&self) -> &str {
        self.edited.text()
    }

    /// An input method's text is in it and may yet be changed or dropped.
    pub fn is_composing(&self) -> bool {
        self.edited.marked().is_some()
    }

    /// Empties the field, reporting the change as an edit would.
    pub fn clear(&mut self, cx: &mut Context<TextField>) {
        self.set_text("", cx);
    }

    /// Replaces the text as an edit would, caret at its end and nothing to undo.
    /// Text already held is left alone: an owner writes back what was typed.
    pub fn set_text(&mut self, text: &str, cx: &mut Context<TextField>) {
        if text != self.edited.text() {
            self.start_over_with(text, cx);
        }
    }

    /// As `set_text`, where the field now stands for something else, so that no
    /// undo brings back what was typed for the last.
    pub fn start_over_with(&mut self, text: &str, cx: &mut Context<TextField>) {
        self.edit(
            |edited| {
                edited.reset(text);
                edited.move_to_end();
            },
            cx,
        );
        self.history = EditHistory::default();
    }

    /// Asked for by name rather than clicked: a one-line field new to the
    /// keyboard has its text selected, so typing replaces it.
    pub fn take_keyboard(&mut self, window: &mut Window, cx: &mut Context<TextField>) {
        if self.focus_handle.is_focused(window) && !self.has_left_since_drawn {
            return;
        }
        window.focus(&self.focus_handle, cx);
        self.select_on_arrival(cx);
    }

    fn select_on_arrival(&mut self, cx: &mut Context<TextField>) {
        if self.line_limits.is_none() {
            self.edit(EditedText::select_all, cx);
        }
    }

    fn leave(&mut self, cx: &mut Context<TextField>) {
        if self.edited.marked().is_some() {
            self.edit(EditedText::unmark, cx);
            discard_composition(cx);
        }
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
        if self.is_read_only {
            return;
        }
        let before = self.edited.clone();
        step(&mut self.history, &mut self.edited);
        self.edited_from(&before, cx);
    }

    fn edited_from(&mut self, before: &EditedText, cx: &mut Context<TextField>) {
        self.reveals_caret = true;
        self.caret_blink.relight(cx.background_executor().now());
        self.goal_x = None;
        self.is_killing = false;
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
            copy_text(selected.to_owned(), cx);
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

    fn delete_to_paragraph_start(
        &mut self,
        _: &DeleteToParagraphStart,
        _: &mut Window,
        cx: &mut Context<TextField>,
    ) {
        self.kill(EditedText::delete_to_paragraph_start, false, cx);
    }

    fn delete_to_paragraph_end(
        &mut self,
        _: &DeleteToParagraphEnd,
        _: &mut Window,
        cx: &mut Context<TextField>,
    ) {
        self.kill(EditedText::delete_to_paragraph_end, self.is_killing, cx);
        self.is_killing = true;
    }

    fn kill(
        &mut self,
        delete: fn(&mut EditedText) -> String,
        joins_last: bool,
        cx: &mut Context<TextField>,
    ) {
        if self.is_read_only {
            return;
        }
        let mut killed = String::new();
        self.edit(|edited| killed = delete(edited), cx);
        if !killed.is_empty() {
            keep_killed(&killed, joins_last, cx);
        }
    }

    fn put_back_killed_text(
        &mut self,
        _: &PutBackKilledText,
        _: &mut Window,
        cx: &mut Context<TextField>,
    ) {
        let killed = killed_text(cx);
        if !killed.is_empty() {
            self.edit(|edited| edited.replace(None, &killed), cx);
        }
    }

    /// `lines` down from the caret, or up for fewer than none, at the column the
    /// run of moves began in.
    fn move_vertically(&mut self, lines: isize, is_selecting: bool, cx: &mut Context<Self>) {
        let Some(layout) = self.last_layout.clone() else {
            return;
        };
        let caret = self.edited.caret();
        let x = self.goal_x.unwrap_or_else(|| layout.position_of(caret).x);
        let distance = lines.unsigned_abs();
        let to = if lines > 0 {
            layout.offset_below(caret, x, distance, self.edited.text().len())
        } else {
            layout.offset_above(caret, x, distance)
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

    fn move_by_pages(&mut self, pages: isize, is_selecting: bool, cx: &mut Context<Self>) {
        self.move_vertically(pages * self.lines_per_page(), is_selecting, cx);
    }
}

impl Focusable for TextField {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for TextField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<TextField>) -> impl IntoElement {
        let bar = self.has_scroll_bar.then(|| {
            let (lines, color) = (FieldLines(cx.entity()), self.colors.placeholder);
            let id = TEXT_FIELD_SCROLL_BAR;
            scroll_bar(id, Axis::Vertical, lines, color, window, cx)
        });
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
            .relative()
            .w_full()
            .when(self.fills_height, |field| field.h_full())
            .map(|field| self.with_key_actions(field, cx))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::pointer_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::open_menu))
            // A click on chrome that takes no focus would not blur the field.
            .on_mouse_down_out(cx.listener(|field, _, _, cx| {
                if field.menu.is_none() {
                    field.leave(cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|field, _, _, _| field.pointer_selection = None),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|field, _, _, _| field.pointer_selection = None),
            )
            .on_scroll(cx.listener(Self::wheel))
            .when(!self.is_read_only, |field| {
                field.on_drop(cx.listener(Self::take_dropped_files))
            })
            .child(FieldText { field: cx.entity() })
            .children(bar)
            .children(self.drawn_menu(cx))
    }
}

#[cfg(test)]
mod caret_tests;
#[cfg(test)]
mod keys_tests;
#[cfg(test)]
mod menu_tests;
#[cfg(test)]
mod wrapped_lines_tests;

#[cfg(test)]
mod tests;
