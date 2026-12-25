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
mod shortcuts;

use std::ops::{Range, RangeInclusive};
use std::rc::Rc;

use gpui::{
    App, Axis, Bounds, Context, CursorStyle, ElementId, Entity, EventEmitter, FocusHandle,
    Focusable, Hsla, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point,
    Render, Role, ScrollEvent, SharedString, Subscription, Task, Window, div, prelude::*, px,
};

use super::context_menu::ContextMenuColors;
use super::scroll_bar::scroll_bar;
use crate::appearance::Appearance;
use crate::clipboard::copy_text;
use crate::metrics::rows_per_page;
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};
use caret_blink::CaretBlink;
use edit_history::EditHistory;
use edited_text::EditedText;
use field_layout::{FieldLayout, scroll_within};
use field_scroll::FieldLines;
use field_text::FieldText;
use killed_text::{keep_killed, killed_text};
pub use shortcuts::*;

const CARET_WIDTH: f32 = 1.0;

/// What happened to the field's text, for its owner to act on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TextFieldEvent {
    Changed(String),
    Commit(String),
    Cancel,
}

/// What each click of a run chooses, and a drag from it goes on by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ClickUnit {
    Character,
    Word,
    Paragraph,
}

/// A press still held: what it chose, which every move keeps selected.
struct PointerSelection {
    clicked: Range<usize>,
    unit: ClickUnit,
    /// Where it last was in the window, for the next autoscroll step.
    position: Point<Pixels>,
    autoscroll: Option<Task<()>>,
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
    pub fn with_scroll_bar(mut self) -> TextField {
        self.has_scroll_bar = true;
        self
    }

    /// Return breaks the line and Command+Return commits, as for a comment.
    pub fn breaking_lines_on_return(mut self) -> TextField {
        self.breaks_lines_on_return = true;
        self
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
    pub(crate) fn colors_for_test(&self) -> TextFieldColors {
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

    fn lines_per_page(&self) -> isize {
        let (Some(bounds), Some(layout)) = (self.last_bounds, self.last_layout.as_ref()) else {
            return 1;
        };
        rows_per_page(bounds.size.height.into(), layout.line_height().into()) as isize
    }

    fn scroll_by_pages(&mut self, pages: isize, cx: &mut Context<Self>) {
        if let Some(layout) = self.last_layout.clone() {
            let lines = pages * self.lines_per_page();
            self.scroll_down_by(layout.line_height() * lines as f32);
            cx.notify();
        }
    }

    fn scroll_down_by(&mut self, distance: Pixels) {
        if let (Some(bounds), Some(layout)) = (self.last_bounds, self.last_layout.as_ref()) {
            let scrolled = f32::from(self.scroll.y + distance);
            let view = f32::from(bounds.size.height);
            self.scroll.y = px(scroll_within(scrolled, view, f32::from(layout.height())));
        }
    }

    fn scroll_across_by(&mut self, distance: Pixels) {
        if let (Some(bounds), Some(layout)) = (self.last_bounds, self.last_layout.as_ref()) {
            let scrolled = f32::from(self.scroll.x + distance);
            let content = f32::from(layout.width()) + CARET_WIDTH;
            let view = f32::from(bounds.size.width);
            self.scroll.x = self.aligned(scroll_within(scrolled, view, content), view, content);
        }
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
        self.reached_by(position, ClickUnit::Character).start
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
        let unit = match event.click_count {
            _ if event.modifiers.shift => ClickUnit::Character,
            0 | 1 => ClickUnit::Character,
            2 => ClickUnit::Word,
            _ => ClickUnit::Paragraph,
        };
        let clicked = match event.modifiers.shift {
            true => {
                let still = self.edited.still_end();
                still..still
            }
            false => self.reached_by(event.position, unit),
        };
        self.pointer_selection = Some(PointerSelection {
            clicked,
            unit,
            position: event.position,
            autoscroll: None,
        });
        cx.notify();
        self.select_to_pointer(event.position, cx);
    }

    /// Heard for the whole window, so a drag goes on outside the field.
    fn pointer_moved(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select_to_pointer(event.position, cx);
        self.scroll_while_held_past_an_edge(event.position, window, cx);
    }

    fn select_to_pointer(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(selection) = &self.pointer_selection else {
            return;
        };
        let clicked = selection.clicked.clone();
        let reached = self.reached_by(position, selection.unit);
        self.edit(|edited| edited.select_across(clicked, reached), cx);
    }

    fn reached_by(&self, position: Point<Pixels>, unit: ClickUnit) -> Range<usize> {
        let (Some(bounds), Some(layout)) = (self.last_bounds, self.last_layout.as_ref()) else {
            return 0..0;
        };
        let within = position - bounds.origin + self.scroll;
        match unit {
            ClickUnit::Character => {
                let offset = layout.offset_at(within);
                offset..offset
            }
            ClickUnit::Word => self.edited.word_around(layout.character_at(within)),
            ClickUnit::Paragraph => self.edited.paragraph_around(layout.character_at(within)),
        }
    }

    /// Taken only when the text moves, so a field with nowhere to scroll
    /// leaves the wheel to what holds it.
    fn wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(layout) = self.last_layout.as_ref() else {
            return;
        };
        let delta = event.delta.pixel_delta(layout.line_height());
        let before = self.scroll;
        if self.line_limits.is_some() {
            self.scroll_down_by(-delta.y);
        } else {
            self.scroll_across_by(-delta.x);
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<TextField>) -> impl IntoElement {
        let bar = self.has_scroll_bar.then(|| {
            let (lines, color) = (FieldLines(cx.entity()), self.colors.placeholder);
            let id = "text-field-scroll-bar";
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
mod tests {
    use gpui::{ClipboardItem, Entity, EntityInputHandler, TestAppContext, hsla, point};

    use super::*;

    pub(super) struct TwoFields {
        pub(super) first: Entity<TextField>,
        pub(super) second: Entity<TextField>,
    }

    impl Render for TwoFields {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().child(self.first.clone()).child(self.second.clone())
        }
    }

    pub(super) fn colors() -> TextFieldColors {
        TextFieldColors {
            text: hsla(0.0, 0.0, 0.0, 1.0),
            caret: hsla(0.0, 0.0, 0.0, 1.0),
            placeholder: hsla(0.0, 0.0, 0.5, 1.0),
            selection: hsla(0.6, 0.5, 0.5, 0.3),
            menu: ContextMenuColors::of(crate::theme::default_theme()),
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

    pub(super) fn narrow_field(
        cx: &mut TestAppContext,
        build: impl FnOnce(TextField) -> TextField + 'static,
    ) -> (Entity<TextField>, &mut gpui::VisualTestContext) {
        cx.update(|cx| {
            crate::key_binding::bind_keys_in(KEY_CONTEXT, shortcuts(), cx);
            crate::key_binding::bind_keys_in(MULTI_LINE_KEY_CONTEXT, multi_line_shortcuts(), cx);
            crate::key_binding::bind_keys_in(DRAFT_KEY_CONTEXT, draft_shortcuts(), cx);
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

    pub(super) fn press_at(
        position: Point<Pixels>,
        click_count: usize,
        cx: &mut gpui::VisualTestContext,
    ) {
        cx.simulate_event(MouseDownEvent {
            position,
            button: MouseButton::Left,
            modifiers: gpui::Modifiers::none(),
            click_count,
            first_mouse: false,
        });
    }

    fn drag_to(position: Point<Pixels>, cx: &mut gpui::VisualTestContext) {
        cx.simulate_mouse_move(position, MouseButton::Left, gpui::Modifiers::none());
    }

    pub(super) fn selected(field: &Entity<TextField>, cx: &mut gpui::VisualTestContext) -> String {
        field.read_with(cx, |field, _| field.edited.selected_text().to_owned())
    }

    /// In the middle of the character at `offset`.
    pub(super) fn place_of(
        offset: usize,
        field: &Entity<TextField>,
        cx: &mut gpui::VisualTestContext,
    ) -> Point<Pixels> {
        field.read_with(cx, |field, _| {
            let layout = field.last_layout.as_ref().expect("laid out");
            let character = layout.range_boxes(offset..offset + 1)[0].center();
            character + field.last_bounds.expect("drawn").origin - field.scroll
        })
    }

    #[test]
    fn two_clicks_select_a_word_and_three_its_line_and_a_drag_goes_on_by_them() {
        let mut cx = TestAppContext::single();
        let (field, cx) = narrow_field(&mut cx, |field| field.multi_line(1..=8));
        field.update(cx, |field, cx| field.set_text("ab cd, ef\ngh ij\nkl", cx));
        cx.run_until_parked();
        let [c, d, comma, f, i, k] = [3, 4, 5, 8, 13, 16].map(|at| place_of(at, &field, cx));

        for (at, word) in [(c, "cd"), (d, "cd"), (comma, ",")] {
            press_at(at, 2, cx);
            assert_eq!(selected(&field, cx), word);
        }
        press_at(d, 2, cx);
        drag_to(f, cx);
        assert_eq!(selected(&field, cx), "cd, ef");
        let first = place_of(0, &field, cx);
        drag_to(first, cx);
        assert_eq!(selected(&field, cx), "ab cd");

        press_at(i, 3, cx);
        assert_eq!(selected(&field, cx), "gh ij\n");
        drag_to(k, cx);
        assert_eq!(selected(&field, cx), "gh ij\nkl");
    }

    #[test]
    fn a_drag_goes_on_outside_the_field_until_the_button_is_let_go() {
        let mut cx = TestAppContext::single();
        let (field, cx) = narrow_field(&mut cx, |field| field.multi_line(1..=8));
        field.update(cx, |field, cx| field.set_text("ab\ncd", cx));
        cx.run_until_parked();
        let below = point(px(90.0), px(300.0));

        let start = place_of(1, &field, cx) - point(px(3.0), px(0.0));
        press_at(start, 1, cx);
        drag_to(below, cx);
        assert_eq!(selected(&field, cx), "b\ncd");

        let none = gpui::Modifiers::none();
        cx.simulate_mouse_up(below, MouseButton::Left, none);
        let first = place_of(0, &field, cx);
        cx.simulate_mouse_move(first, None, none);
        assert_eq!(selected(&field, cx), "b\ncd");
    }

    pub(super) fn text_of(field: &Entity<TextField>, cx: &mut gpui::VisualTestContext) -> String {
        field.read_with(cx, |field, _| field.edited.text().to_owned())
    }

    pub(super) fn caret_of(field: &Entity<TextField>, cx: &mut gpui::VisualTestContext) -> usize {
        field.read_with(cx, |field, _| field.edited.caret())
    }

    pub(super) fn line_height_of(
        field: &Entity<TextField>,
        cx: &mut gpui::VisualTestContext,
    ) -> Pixels {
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
            ("cmd-backspace", 3, "ab\ncdef\ng", 3),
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
        cx.update(|cx| crate::key_binding::bind_keys_in(KEY_CONTEXT, shortcuts(), cx));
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
        cx.update(|cx| crate::key_binding::bind_keys_in(KEY_CONTEXT, shortcuts(), cx));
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
