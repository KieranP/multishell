//! A caret moved and placed over a paragraph that wraps, where one offset is both
//! a line's end and the next one's start.

use gpui::{Entity, EntityInputHandler, TestAppContext, VisualTestContext, point, px};

use super::pointer_selection::ClickUnit;
use super::tests::{caret_of, line_height_of, narrow_field, press_at};
use super::*;

const TEXT: &str = "one two three four five six seven eight nine ten";

fn wrapped_field(cx: &mut TestAppContext) -> (Entity<TextField>, &mut VisualTestContext) {
    let (field, cx) = narrow_field(cx, |field| field.multi_line(3..=12));
    field.update(cx, |field, cx| field.set_text(TEXT, cx));
    cx.run_until_parked();
    (field, cx)
}

fn line_of(offset: usize, field: &Entity<TextField>, cx: &mut VisualTestContext) -> usize {
    field.read_with(cx, |field, _| {
        let layout = field.last_layout.as_ref().unwrap();
        (layout.position_of(offset).y / layout.line_height()).round() as usize
    })
}

fn lines_reached(
    key: &str,
    from: usize,
    field: &Entity<TextField>,
    cx: &mut VisualTestContext,
) -> Vec<usize> {
    field.update(cx, |field, cx| {
        field.edit(|edited| edited.place_caret(from), cx)
    });
    cx.run_until_parked();
    let line_count = field.read_with(cx, |field, _| {
        field.last_layout.as_ref().unwrap().visual_line_count()
    });
    let mut reached = vec![line_of(from, field, cx)];
    for _ in 1..line_count {
        cx.simulate_keystrokes(key);
        reached.push(line_of(caret_of(field, cx), field, cx));
    }
    reached
}

fn past_the_end_of_the_second_line(
    field: &Entity<TextField>,
    cx: &mut VisualTestContext,
) -> Point<Pixels> {
    let line_height = line_height_of(field, cx);
    let bounds = field.read_with(cx, |field, _| field.last_bounds.unwrap());
    bounds.origin + point(bounds.size.width - px(1.0), line_height * 1.5)
}

#[test]
fn down_and_up_reach_each_line_whatever_column_they_start_in() {
    let mut cx = TestAppContext::single();
    let (field, cx) = wrapped_field(&mut cx);
    let first_lines_end = field.read_with(cx, |field, _| {
        let layout = field.last_layout.as_ref().unwrap();
        layout.offset_at(point(px(1000.0), px(1.0)))
    });
    for from in [0, 3, first_lines_end] {
        let down = lines_reached("down", from, &field, cx);
        assert!(down.len() > 3, "{down:?}");
        assert_eq!(down, (0..down.len()).collect::<Vec<_>>(), "from {from}");

        let mut up = lines_reached("up", caret_of(&field, cx), &field, cx);
        up.reverse();
        assert_eq!(up, down, "back to {from}");
    }
}

#[test]
fn a_click_past_a_lines_end_puts_the_caret_on_that_line() {
    let mut cx = TestAppContext::single();
    let (field, cx) = wrapped_field(&mut cx);

    let place = past_the_end_of_the_second_line(&field, cx);
    press_at(place, 1, cx);

    let caret = caret_of(&field, cx);
    assert_eq!(line_of(caret, &field, cx), 1);
    assert_eq!(line_of(caret + 1, &field, cx), 2);
}

#[test]
fn a_double_click_past_a_lines_end_selects_on_that_line() {
    let mut cx = TestAppContext::single();
    let (field, cx) = wrapped_field(&mut cx);

    let place = past_the_end_of_the_second_line(&field, cx);
    press_at(place, 2, cx);

    let line_height = line_height_of(&field, cx);
    let selected = field.read_with(cx, |field, _| {
        let layout = field.last_layout.as_ref().unwrap();
        layout.range_boxes(field.edited.selection())
    });
    assert_eq!(selected.len(), 1);
    assert_eq!(selected[0].top(), line_height);
}

#[test]
fn a_point_asked_about_between_an_edit_and_its_draw_answers_a_characters_start() {
    let mut cx = TestAppContext::single();
    let (field, cx) = wrapped_field(&mut cx);
    let bounds = field.read_with(cx, |field, _| field.last_bounds.unwrap());

    cx.update(|window, cx| {
        field.update(cx, |field, cx| {
            field.set_text(&"日本語".repeat(10), cx);
            let length = field.edited.text().chars().count();
            for x in 0..60 {
                let across = point(bounds.size.width * (x as f32 / 60.0), px(1.0));
                let position = bounds.origin + across;
                let index = field.character_index_for_point(position, window, cx);
                assert!(index.unwrap() <= length);
                for unit in [ClickUnit::Character, ClickUnit::Word, ClickUnit::Paragraph] {
                    let reached = field.reached_by(position, unit);
                    assert!(field.edited.text().get(reached).is_some());
                }
            }
        });
    });
}
