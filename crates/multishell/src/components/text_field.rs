//! A one-line text field, themed by its owner: Return commits, Escape
//! cancels, and every edit is reported. GPUI has no text field of its own.

mod edited_text;

use std::ops::Range;

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, Element, ElementId, ElementInputHandler,
    Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable, GlobalElementId, Hsla,
    InspectorElementId, IntoElement, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent,
    PaintQuad, Pixels, Point, Render, ShapedLine, SharedString, Style, Subscription, TextAlign,
    TextRun, UTF16Selection, UnderlineStyle, Window, actions, div, fill, point, prelude::*, px,
    relative, size,
};

use crate::app::Shortcut;
use edited_text::EditedText;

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
        SelectAll,
        Copy,
        Cut,
        Paste,
        FocusNextField,
        FocusPreviousField,
    ]
);

pub(crate) const KEY_CONTEXT: &str = "TextField";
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
        ("tab", Box::new(FocusNextField)),
        ("shift-tab", Box::new(FocusPreviousField)),
    ];
    // Option moves by word on macOS, as Command moves to an end; Ctrl does elsewhere.
    let word_keys = if cfg!(target_os = "macos") {
        shortcuts.push(("cmd-left", Box::new(MoveToStart)));
        shortcuts.push(("cmd-right", Box::new(MoveToEnd)));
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

/// What happened to the field's text, for its owner to act on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TextFieldEvent {
    Changed(String),
    Commit(String),
    Cancel,
}

/// The colours a field takes from the area it is drawn in.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TextFieldColors {
    pub(crate) text: Hsla,
    pub(crate) placeholder: Hsla,
    pub(crate) selection: Hsla,
}

pub(crate) struct TextField {
    focus_handle: FocusHandle,
    edited: EditedText,
    placeholder: SharedString,
    colors: TextFieldColors,
    commits_when_left: bool,
    is_selecting_with_pointer: bool,
    last_line: Option<ShapedLine>,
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
            placeholder: SharedString::default(),
            colors,
            commits_when_left: false,
            is_selecting_with_pointer: false,
            last_line: None,
            last_bounds: None,
            _blur: blur,
        }
    }

    /// Starts with `text`, all of it selected.
    pub(crate) fn with_text(mut self, text: &str) -> TextField {
        self.edited = EditedText::new(text);
        self
    }

    pub(crate) fn with_placeholder(mut self, placeholder: SharedString) -> TextField {
        self.placeholder = placeholder;
        self
    }

    /// Commits when focus or a click goes elsewhere, as an edit made in place
    /// does; a search field keeps its text and says nothing.
    pub(crate) fn commits_when_left(mut self) -> TextField {
        self.commits_when_left = true;
        self
    }

    /// Empties the field, reporting the change as an edit would.
    pub(crate) fn clear(&mut self, cx: &mut Context<TextField>) {
        self.set_text("", cx);
    }

    /// Replaces the text, caret at its end, reporting the change as an edit would.
    pub(crate) fn set_text(&mut self, text: &str, cx: &mut Context<TextField>) {
        self.edit(
            |edited| {
                *edited = EditedText::new(text);
                edited.move_to_end();
            },
            cx,
        );
    }

    fn leave(&mut self, cx: &mut Context<TextField>) {
        if self.commits_when_left {
            cx.emit(TextFieldEvent::Commit(self.edited.text().to_owned()));
        }
    }

    fn edit(&mut self, change: impl FnOnce(&mut EditedText), cx: &mut Context<TextField>) {
        let before = self.edited.text().to_owned();
        change(&mut self.edited);
        if self.edited.text() != before {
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
        self.copy(&Copy, window, cx);
        self.edit(|edited| edited.replace(None, ""), cx);
    }

    fn paste(&mut self, _: &Paste, _: &mut Window, cx: &mut Context<TextField>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.edit(|edited| edited.replace(None, &text), cx);
        }
    }

    fn offset_at(&self, position: Point<Pixels>) -> usize {
        let (Some(bounds), Some(line)) = (self.last_bounds, self.last_line.as_ref()) else {
            return 0;
        };
        line.closest_index_for_x(position.x - bounds.left())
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
}

impl Focusable for TextField {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for TextField {
    fn render(&mut self, _: &mut Window, cx: &mut Context<TextField>) -> impl IntoElement {
        div()
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .cursor(CursorStyle::IBeam)
            .w_full()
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
            .on_action(
                cx.listener(|field, _: &SelectAll, _, cx| field.edit(EditedText::select_all, cx)),
            )
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::paste))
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

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let line = self.last_line.as_ref()?;
        let range = self.edited.range_from_utf16(&range);
        Some(Bounds::from_corners(
            point(bounds.left() + line.x_for_index(range.start), bounds.top()),
            point(bounds.left() + line.x_for_index(range.end), bounds.bottom()),
        ))
    }

    fn character_index_for_point(
        &mut self,
        position: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let local = self.last_bounds?.localize(&position)?;
        let offset = self.last_line.as_ref()?.closest_index_for_x(local.x);
        Some(self.edited.offset_to_utf16(offset))
    }
}

/// The field's line, caret and selection, painted from the text it holds,
/// and the place the platform's input system is handed the keyboard.
struct FieldText {
    field: Entity<TextField>,
}

struct FieldPaint {
    line: ShapedLine,
    caret: Option<PaintQuad>,
    selection: Option<PaintQuad>,
}

impl Element for FieldText {
    type RequestLayoutState = ();
    type PrepaintState = FieldPaint;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = window.line_height().into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> FieldPaint {
        let field = self.field.read(cx);
        let edited = &field.edited;
        let style = window.text_style();
        let (shown, color) = if edited.text().is_empty() {
            (field.placeholder.clone(), field.colors.placeholder)
        } else {
            (
                SharedString::from(edited.text().to_owned()),
                field.colors.text,
            )
        };
        let run = TextRun {
            len: shown.len(),
            font: style.font(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let runs = match edited.marked() {
            Some(marked) if !edited.text().is_empty() => [
                TextRun {
                    len: marked.start,
                    ..run.clone()
                },
                TextRun {
                    len: marked.len(),
                    underline: Some(UnderlineStyle {
                        color: Some(color),
                        thickness: px(1.0),
                        wavy: false,
                    }),
                    ..run.clone()
                },
                TextRun {
                    len: shown.len() - marked.end,
                    ..run
                },
            ]
            .into_iter()
            .filter(|run| run.len > 0)
            .collect(),
            _ => vec![run],
        };
        let font_size = style.font_size.to_pixels(window.rem_size());
        let line = window
            .text_system()
            .shape_line(shown, font_size, &runs, None);
        let selection = edited.selection();
        let (caret, selection) = if selection.is_empty() {
            let x = if edited.text().is_empty() {
                px(0.0)
            } else {
                line.x_for_index(edited.caret())
            };
            let caret = fill(
                Bounds::new(
                    point(bounds.left() + x, bounds.top()),
                    size(px(CARET_WIDTH), bounds.size.height),
                ),
                field.colors.text,
            );
            (Some(caret), None)
        } else {
            let highlight = fill(
                Bounds::from_corners(
                    point(
                        bounds.left() + line.x_for_index(selection.start),
                        bounds.top(),
                    ),
                    point(
                        bounds.left() + line.x_for_index(selection.end),
                        bounds.bottom(),
                    ),
                ),
                field.colors.selection,
            );
            (None, Some(highlight))
        };
        FieldPaint {
            line,
            caret,
            selection,
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        paint: &mut FieldPaint,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus_handle = self.field.read(cx).focus_handle.clone();
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.field.clone()),
            cx,
        );
        if let Some(selection) = paint.selection.take() {
            window.paint_quad(selection);
        }
        if let Err(error) = paint.line.paint(
            bounds.origin,
            window.line_height(),
            TextAlign::Left,
            None,
            window,
            cx,
        ) {
            crate::app::log_error("drawing a text field", &error);
        }
        if focus_handle.is_focused(window)
            && let Some(caret) = paint.caret.take()
        {
            window.paint_quad(caret);
        }
        let line = paint.line.clone();
        self.field.update(cx, |field, _| {
            field.last_line = Some(line);
            field.last_bounds = Some(bounds);
        });
    }
}

#[cfg(test)]
mod tests {
    use gpui::{TestAppContext, hsla};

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
