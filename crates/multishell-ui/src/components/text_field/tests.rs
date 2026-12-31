use std::cell::RefCell;

use gpui::{
    ClipboardItem, Entity, EntityInputHandler, MouseDownEvent, ScrollEvent, TestAppContext, hsla,
    point, px,
};

use super::*;
use crate::key_binding::bind_keys_in;

pub(super) struct TwoFields {
    first: Entity<TextField>,
    second: Entity<TextField>,
}

impl Render for TwoFields {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().child(self.first.clone()).child(self.second.clone())
    }
}

fn bind_field_keys(cx: &mut App) {
    bind_keys_in(KEY_CONTEXT, shortcuts(), cx);
    bind_keys_in(MULTI_LINE_KEY_CONTEXT, multi_line_shortcuts(), cx);
    bind_keys_in(DRAFT_KEY_CONTEXT, draft_shortcuts(), cx);
}

/// What the field tells its owner from now on.
pub(super) fn heard_events(
    field: &Entity<TextField>,
    cx: &mut gpui::VisualTestContext,
) -> Rc<RefCell<Vec<TextFieldEvent>>> {
    let events = Rc::new(RefCell::new(Vec::new()));
    let heard = events.clone();
    cx.update(|_, cx| {
        cx.subscribe(field, move |_, event: &TextFieldEvent, _| {
            heard.borrow_mut().push(event.clone());
        })
        .detach();
    });
    events
}

pub(super) fn two_fields(
    cx: &mut TestAppContext,
    build_second: impl FnOnce(TextField) -> TextField + 'static,
) -> (Entity<TwoFields>, &mut gpui::VisualTestContext) {
    cx.update(bind_field_keys);
    let (fields, cx) = cx.add_window_view(|window, cx| TwoFields {
        first: cx.new(|cx| TextField::new(colors(), window, cx)),
        second: cx.new(|cx| build_second(TextField::new(colors(), window, cx))),
    });
    cx.update(|window, cx| window.focus(&fields.read(cx).first.focus_handle(cx), cx));
    cx.run_until_parked();
    (fields, cx)
}

pub(super) fn both(
    fields: &Entity<TwoFields>,
    cx: &mut gpui::VisualTestContext,
) -> (Entity<TextField>, Entity<TextField>) {
    fields.read_with(cx, |fields, _| {
        (fields.first.clone(), fields.second.clone())
    })
}

fn colors() -> TextFieldColors {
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
    cx.update(bind_field_keys);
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
    let events = heard_events(&field, cx);

    cx.simulate_input("fix");
    cx.simulate_keystrokes("alt-enter");
    cx.simulate_input("it");
    cx.simulate_keystrokes("enter");

    assert_eq!(text_of(&field, cx), "fix\nit");
    assert_eq!(
        events.borrow().last(),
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
    let events = heard_events(&field, cx);
    cx.write_to_clipboard(ClipboardItem::new_string("fix the menu".to_owned()));

    cx.simulate_input("my ");
    cx.simulate_keystrokes("secondary-v");
    assert_eq!(text_of(&field, cx), "my-fix-the-menu");
    events.borrow_mut().clear();
    cx.simulate_keystrokes("secondary-z secondary-z secondary-shift-z");

    let told = ["my-", "", "my-"].map(|text| TextFieldEvent::Changed(text.to_owned()));
    assert_eq!(*events.borrow(), told);
    assert_eq!(text_of(&field, cx), "my-");
}

#[test]
fn each_field_undoes_its_own_edits_alone() {
    let mut cx = TestAppContext::single();
    let (fields, cx) = two_fields(&mut cx, |second| second);
    let texts = |cx: &mut gpui::VisualTestContext| {
        fields.read_with(cx, |fields, cx| {
            [&fields.first, &fields.second].map(|it| it.read(cx).text().to_owned())
        })
    };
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
    let (fields, cx) = two_fields(&mut cx, |second| second);
    let (_, second) = both(&fields, cx);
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
    let (fields, cx) = two_fields(&mut cx, |second| second);
    let focused_field = |cx: &mut gpui::VisualTestContext| {
        cx.update(|window, cx| {
            let fields = fields.read(cx);
            let is_on = |field: &Entity<TextField>| field.focus_handle(cx).is_focused(window);
            (is_on(&fields.first), is_on(&fields.second))
        })
    };

    cx.simulate_keystrokes("tab");
    assert_eq!(focused_field(cx), (false, true));

    cx.simulate_keystrokes("shift-tab");
    assert_eq!(focused_field(cx), (true, false));
}
