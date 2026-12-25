//! When a field's caret blinks, and that nothing is drawn for one that does not.

use std::cell::Cell;
use std::time::Duration;

use gpui::{Entity, TestAppContext, VisualTestContext};

use super::tests::narrow_field;
use super::*;

fn bring_to_front(cx: &mut VisualTestContext) {
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
}

fn draws_over(time: Duration, field: &Entity<TextField>, cx: &mut VisualTestContext) -> usize {
    let count = Rc::new(Cell::new(0));
    let heard = count.clone();
    let _counting = cx.update(|_, cx| cx.observe(field, move |_, _| heard.set(heard.get() + 1)));
    for _ in 0..time.as_millis() / 100 {
        cx.executor().advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
    }
    count.get()
}

const THREE_SECONDS: Duration = Duration::from_secs(3);

#[test]
fn a_caret_changes_five_times_in_three_seconds_while_its_field_has_the_keyboard() {
    let mut cx = TestAppContext::single();
    let (field, cx) = narrow_field(&mut cx, |field| field);
    bring_to_front(cx);

    assert_eq!(draws_over(THREE_SECONDS, &field, cx), 5);
}

#[test]
fn nothing_is_drawn_for_a_field_behind_a_window_without_the_keyboard_or_with_text_selected() {
    let mut cx = TestAppContext::single();
    let (field, cx) = narrow_field(&mut cx, |field| field.with_text("abc"));
    bring_to_front(cx);
    assert_eq!(draws_over(THREE_SECONDS, &field, cx), 0);
    cx.simulate_keystrokes("right");
    assert!(draws_over(THREE_SECONDS, &field, cx) > 0);

    cx.deactivate_window();
    assert_eq!(draws_over(THREE_SECONDS, &field, cx), 0);
    bring_to_front(cx);
    assert!(draws_over(THREE_SECONDS, &field, cx) > 0);

    cx.update(|window, cx| window.blur(cx));
    cx.run_until_parked();
    assert_eq!(draws_over(THREE_SECONDS, &field, cx), 0);
}

#[test]
fn an_edit_or_a_move_lights_the_caret_and_begins_its_interval_again() {
    let mut cx = TestAppContext::single();
    let (field, cx) = narrow_field(&mut cx, |field| field);
    bring_to_front(cx);
    let is_lit = |cx: &mut VisualTestContext| {
        let now = cx.executor().now();
        field.read_with(cx, |field, _| field.caret_blink.is_drawn_at(now))
    };
    assert!(is_lit(cx));

    for keys in ["a", "left"] {
        cx.executor().advance_clock(Duration::from_millis(700));
        cx.run_until_parked();
        assert!(!is_lit(cx), "{keys}");
        cx.simulate_keystrokes(keys);
        cx.executor().advance_clock(Duration::from_millis(300));
        cx.run_until_parked();
        assert!(is_lit(cx), "{keys}");
    }
}
