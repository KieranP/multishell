//! A field's keys as pressed, and what reaching one by them selects.

use std::ops::Range;

use gpui::{Entity, TestAppContext, VisualTestContext, px};

use super::tests::{both, heard_events, narrow_field, selected, text_of, two_fields};
#[cfg(target_os = "macos")]
use super::tests::{caret_of, line_height_of};
use super::*;

const TEXT: &str = "ab\ncdef gh\ni";

fn select(field: &Entity<TextField>, range: Range<usize>, cx: &mut VisualTestContext) {
    field.update(cx, |field, cx| {
        field.edit(|edited| edited.set_selection(range), cx)
    });
    cx.run_until_parked();
}

fn selection_of(field: &Entity<TextField>, cx: &mut VisualTestContext) -> Range<usize> {
    field.read_with(cx, |field, _| field.edited.selection())
}

fn check_keys(cases: &[(&str, Range<usize>, &str, Range<usize>)]) {
    for (keys, from, text, selection) in cases {
        let mut cx = TestAppContext::single();
        let (field, cx) = narrow_field(&mut cx, |field| field.multi_line(3..=8));
        field.update(cx, |field, cx| field.set_text(TEXT, cx));
        cx.run_until_parked();
        select(&field, from.clone(), cx);

        cx.simulate_keystrokes(keys);

        assert_eq!(text_of(&field, cx), *text, "{keys} from {from:?}");
        assert_eq!(selection_of(&field, cx), *selection, "{keys} from {from:?}");
    }
}

#[cfg(target_os = "macos")]
#[test]
fn a_macs_keys_move_and_select_to_the_ends_of_the_line_the_paragraph_and_the_text() {
    check_keys(&[
        ("cmd-left", 5..5, TEXT, 3..3),
        ("cmd-right", 5..5, TEXT, 10..10),
        ("cmd-shift-left", 5..7, TEXT, 3..7),
        ("cmd-shift-right", 5..7, TEXT, 5..10),
        ("cmd-shift-left shift-right", 5..7, TEXT, 4..7),
        ("cmd-up", 5..5, TEXT, 0..0),
        ("cmd-down", 5..5, TEXT, 12..12),
        ("cmd-shift-up", 5..7, TEXT, 0..7),
        ("cmd-shift-down", 5..7, TEXT, 5..12),
        ("alt-up", 5..5, TEXT, 3..3),
        ("alt-up", 3..3, TEXT, 0..0),
        ("alt-up", 4..6, TEXT, 3..3),
        ("alt-down", 5..5, TEXT, 10..10),
        ("alt-down", 2..2, TEXT, 10..10),
        ("alt-down", 3..5, TEXT, 10..10),
        ("alt-shift-up", 5..5, TEXT, 3..5),
        ("alt-shift-up alt-shift-up", 5..5, TEXT, 0..5),
        ("alt-shift-down", 5..5, TEXT, 5..10),
        ("alt-shift-down alt-shift-down", 5..5, TEXT, 5..12),
    ]);
}

#[cfg(target_os = "macos")]
#[test]
fn selecting_to_one_end_and_then_the_other_keeps_both_on_a_mac() {
    check_keys(&[
        ("cmd-shift-right cmd-shift-left", 5..5, TEXT, 3..10),
        ("alt-shift-down alt-shift-up", 5..5, TEXT, 3..10),
        ("shift-end shift-home", 5..5, TEXT, 0..12),
    ]);
}

#[test]
fn shift_with_home_and_end_selects_to_the_texts_ends() {
    check_keys(&[
        ("shift-home", 5..5, TEXT, 0..5),
        ("shift-end", 5..5, TEXT, 5..12),
    ]);
}

#[cfg(target_os = "macos")]
#[test]
fn ctrl_t_swaps_the_characters_round_the_caret_or_the_two_before_a_lines_end() {
    check_keys(&[
        ("ctrl-t", 0..0, TEXT, 0..0),
        ("ctrl-t", 1..1, "ba\ncdef gh\ni", 2..2),
        ("ctrl-t", 2..2, "ba\ncdef gh\ni", 2..2),
        ("ctrl-t", 3..3, "abc\ndef gh\ni", 4..4),
        ("ctrl-t", 12..12, "ab\ncdef ghi\n", 12..12),
        ("ctrl-t", 4..6, TEXT, 4..6),
    ]);
}

#[cfg(target_os = "macos")]
#[test]
fn ctrl_y_puts_back_what_ctrl_k_and_cmd_delete_took() {
    check_keys(&[
        ("ctrl-k ctrl-y ctrl-y", 5..5, "ab\ncdef ghef gh\ni", 15..15),
        ("ctrl-k ctrl-k ctrl-y", 5..5, TEXT, 11..11),
        ("ctrl-k right ctrl-k ctrl-y", 5..5, "ab\ncd\ni", 7..7),
        ("ctrl-k ctrl-y", 3..5, TEXT, 5..5),
        ("cmd-backspace ctrl-y", 5..5, TEXT, 5..5),
        ("ctrl-k alt-backspace ctrl-y", 5..5, "ab\nef gh\ni", 8..8),
        ("ctrl-y", 3..5, TEXT, 3..5),
    ]);
}

#[cfg(target_os = "macos")]
#[test]
fn text_taken_in_one_field_is_put_back_in_another_and_none_is_from_a_read_only_one() {
    let mut cx = TestAppContext::single();
    let (fields, cx) = two_fields(&mut cx, |second| second);
    let (first, second) = both(&fields, cx);
    cx.simulate_input("one");
    cx.simulate_keystrokes("ctrl-a ctrl-k tab ctrl-y");
    assert_eq!(text_of(&second, cx), "one");

    cx.simulate_input(" two");
    second.update(cx, |field, cx| field.set_read_only(true, cx));
    cx.simulate_keystrokes("ctrl-a ctrl-k tab ctrl-y");
    assert_eq!(text_of(&second, cx), "one two");
    assert_eq!(text_of(&first, cx), "one");
}

#[cfg(target_os = "macos")]
fn scrolled_lines(field: &Entity<TextField>, cx: &mut VisualTestContext) -> f32 {
    let line = line_height_of(field, cx);
    field.read_with(cx, |field, _| field.scroll.y / line)
}

fn field_of_twelve_lines(cx: &mut TestAppContext) -> (Entity<TextField>, &mut VisualTestContext) {
    let (field, cx) = narrow_field(cx, |field| field.multi_line(4..=4));
    let lines: Vec<String> = (10..22).map(|line| line.to_string()).collect();
    field.update(cx, |field, cx| field.set_text(&lines.join("\n"), cx));
    cx.run_until_parked();
    select(&field, 1..1, cx);
    (field, cx)
}

#[test]
fn shift_with_the_page_keys_selects_all_but_a_line_of_what_is_in_view() {
    let mut cx = TestAppContext::single();
    let (field, cx) = field_of_twelve_lines(&mut cx);

    cx.simulate_keystrokes("shift-pagedown");
    assert_eq!(selection_of(&field, cx), 1..10);
    cx.simulate_keystrokes("shift-pagedown shift-pagedown shift-pagedown");
    assert_eq!(selection_of(&field, cx), 1..34);
    cx.simulate_keystrokes("shift-pagedown");
    assert_eq!(selection_of(&field, cx), 1..35);
    cx.simulate_keystrokes("shift-pageup shift-pageup shift-pageup shift-pageup");
    assert_eq!(selection_of(&field, cx), 0..1);
}

#[cfg(target_os = "macos")]
#[test]
fn a_macs_page_keys_scroll_and_leave_the_caret_unless_option_is_held() {
    let mut cx = TestAppContext::single();
    let (field, cx) = field_of_twelve_lines(&mut cx);
    assert_eq!(scrolled_lines(&field, cx), 0.0);

    cx.simulate_keystrokes("pagedown");
    assert_eq!((caret_of(&field, cx), scrolled_lines(&field, cx)), (1, 3.0));
    cx.simulate_keystrokes("pagedown pagedown");
    assert_eq!((caret_of(&field, cx), scrolled_lines(&field, cx)), (1, 8.0));
    cx.simulate_keystrokes("pageup");
    assert_eq!((caret_of(&field, cx), scrolled_lines(&field, cx)), (1, 5.0));

    cx.simulate_keystrokes("alt-pagedown");
    assert_eq!(
        (caret_of(&field, cx), scrolled_lines(&field, cx)),
        (10, 3.0)
    );
    cx.simulate_keystrokes("ctrl-v alt-pageup alt-pageup");
    assert_eq!((caret_of(&field, cx), scrolled_lines(&field, cx)), (1, 0.0));
}

#[cfg(target_os = "macos")]
#[test]
fn cmd_period_cancels_as_escape_does() {
    let mut cx = TestAppContext::single();
    let (field, cx) = narrow_field(&mut cx, |field| field);
    let events = heard_events(&field, cx);

    cx.simulate_keystrokes("cmd-. escape");

    assert_eq!(
        *events.borrow(),
        [TextFieldEvent::Cancel, TextFieldEvent::Cancel]
    );
}

#[test]
fn shift_held_through_backspace_and_return_changes_neither() {
    check_keys(&[("shift-backspace", 5..5, "ab\ncef gh\ni", 4..4)]);

    let mut cx = TestAppContext::single();
    let (field, cx) = narrow_field(&mut cx, |field| field.multi_line(3..=8));
    let events = heard_events(&field, cx);
    cx.simulate_keystrokes("shift-enter");
    assert_eq!(*events.borrow(), [TextFieldEvent::Commit(String::new())]);
}

#[test]
fn shift_return_breaks_the_line_where_return_does() {
    let mut cx = TestAppContext::single();
    let (fields, cx) = two_fields(&mut cx, |second| {
        second.multi_line(3..=3).breaking_lines_on_return()
    });
    let (_, second) = both(&fields, cx);
    cx.simulate_keystrokes("tab shift-enter");
    assert_eq!(text_of(&second, cx), "\n");
}

#[cfg(target_os = "macos")]
#[test]
fn a_macs_deleting_keys_take_the_modifiers_appkits_do() {
    check_keys(&[
        ("shift-delete", 5..5, "ab\ncdf gh\ni", 5..5),
        ("alt-shift-backspace", 7..7, "ab\n gh\ni", 3..3),
        ("ctrl-alt-backspace", 7..7, "ab\n gh\ni", 3..3),
        ("cmd-shift-backspace", 5..5, "ab\nef gh\ni", 3..3),
        ("cmd-shift-backspace ctrl-y", 5..5, TEXT, 5..5),
        ("ctrl-backspace", 5..5, "ab\ncef gh\ni", 4..4),
    ]);
}

#[cfg(target_os = "macos")]
#[test]
fn control_with_a_sideways_arrow_goes_to_the_lines_ends_on_a_mac() {
    check_keys(&[
        ("ctrl-left", 5..5, TEXT, 3..3),
        ("ctrl-right", 5..5, TEXT, 10..10),
        ("ctrl-shift-left", 5..7, TEXT, 3..7),
        ("ctrl-shift-right", 5..7, TEXT, 5..10),
    ]);
}

#[test]
fn tab_and_shift_tab_reach_a_one_line_field_with_its_text_selected() {
    let mut cx = TestAppContext::single();
    let (fields, cx) = two_fields(&mut cx, |second| second);
    let (first, second) = both(&fields, cx);
    cx.simulate_input("one");
    second.update(cx, |field, cx| field.set_text("two", cx));

    cx.simulate_keystrokes("tab");
    assert_eq!(selected(&second, cx), "two");
    cx.simulate_input("three");
    assert_eq!(text_of(&second, cx), "three");

    cx.simulate_keystrokes("shift-tab");
    assert_eq!(selected(&first, cx), "one");
}

#[test]
fn tab_reaches_a_field_of_several_lines_with_its_caret_where_it_was() {
    let mut cx = TestAppContext::single();
    let (fields, cx) = two_fields(&mut cx, |second| second.multi_line(3..=3));
    let (_, second) = both(&fields, cx);
    second.update(cx, |field, cx| field.set_text("a\nb", cx));

    cx.simulate_keystrokes("tab");

    cx.simulate_input("c");
    assert_eq!(text_of(&second, cx), "a\nbc");
}

#[test]
fn a_window_brought_back_leaves_its_fields_caret_where_it_was() {
    let mut cx = TestAppContext::single();
    let (field, cx) = narrow_field(&mut cx, |field| field);
    cx.simulate_input("abc");
    cx.simulate_keystrokes("left");

    cx.deactivate_window();
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();

    assert_eq!(selection_of(&field, cx), 2..2);
}

#[test]
fn tab_types_a_tab_where_return_breaks_the_line_and_shift_tab_still_leaves() {
    let mut cx = TestAppContext::single();
    let (fields, cx) = two_fields(&mut cx, |second| {
        second.multi_line(3..=3).breaking_lines_on_return()
    });
    let (first, second) = both(&fields, cx);
    cx.simulate_keystrokes("tab");

    cx.simulate_keystrokes("tab");
    cx.simulate_input("a");
    assert_eq!(text_of(&second, cx), "\ta");
    let (tab_end, end) = second.read_with(cx, |field, _| {
        let layout = field.last_layout.as_ref().unwrap();
        (layout.position_of(1).x, layout.position_of(2).x)
    });
    assert!(tab_end > px(0.0) && end > tab_end, "{tab_end:?} {end:?}");

    cx.simulate_keystrokes("shift-tab");
    let is_on_first = cx.update(|window, cx| first.focus_handle(cx).is_focused(window));
    assert!(is_on_first);
}

#[test]
fn a_field_that_takes_no_edit_takes_no_undo_or_redo_until_it_takes_edits_again() {
    let mut cx = TestAppContext::single();
    let (fields, cx) = two_fields(&mut cx, |second| second);
    let (field, _) = both(&fields, cx);
    let offers = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            [
                window.is_action_available(&Undo, cx),
                window.is_action_available(&Redo, cx),
            ]
        })
    };
    cx.simulate_input("one");
    cx.simulate_keystrokes("left");
    cx.simulate_input("two");
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(
        (text_of(&field, cx).as_str(), offers(cx)),
        ("one", [true; 2])
    );

    field.update(cx, |field, cx| field.set_read_only(true, cx));
    cx.run_until_parked();
    assert_eq!(offers(cx), [false; 2]);
    cx.simulate_keystrokes("secondary-z secondary-shift-z");
    assert_eq!(text_of(&field, cx), "one");

    field.update(cx, |field, cx| field.set_read_only(false, cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("secondary-shift-z");
    assert_eq!(text_of(&field, cx), "ontwoe");
}
