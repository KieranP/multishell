//! Scrolling a field's text while a selection drag is held past its edge.

use gpui::{Context, Pixels, Point, Window, point, px};

use super::TextField;
use crate::autoscroll::{follow_autoscroll, side_past};

impl TextField {
    pub(super) fn scroll_while_held_past_an_edge(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<TextField>,
    ) {
        let is_past_an_edge = self.side_past_an_edge(position) != 0;
        if let Some(held) = &mut self.pointer_selection {
            held.position = position;
            follow_autoscroll(
                &mut held.autoscroll,
                is_past_an_edge,
                Self::autoscroll_step,
                window,
                cx,
            );
        }
    }

    /// Down on several lines, across on one.
    fn side_past_an_edge(&self, position: Point<Pixels>) -> i32 {
        let Some(bounds) = self.last_bounds else {
            return 0;
        };
        let (at, start, end) = match self.line_limits.is_some() {
            true => (position.y, bounds.top(), bounds.bottom()),
            false => (position.x, bounds.left(), bounds.right()),
        };
        side_past(at.into(), start.into(), end.into())
    }

    fn autoscroll_step(&mut self, _: &mut Window, cx: &mut Context<TextField>) {
        let (Some(held), Some(bounds), Some(layout)) = (
            self.pointer_selection.as_ref().map(|it| it.position),
            self.last_bounds,
            self.last_layout.as_ref(),
        ) else {
            return;
        };
        let distance = layout.line_height() * self.side_past_an_edge(held) as f32;
        let before = self.scroll;
        match self.line_limits.is_some() {
            true => self.scroll_down_by(distance),
            false => self.scroll_across_by(distance),
        }
        if self.scroll == before {
            return;
        }
        let last_shown_y = bounds.bottom() - px(1.0);
        let at_the_edge = point(
            held.x.min(bounds.right()).max(bounds.left()),
            held.y.min(last_shown_y).max(bounds.top()),
        );
        self.select_to_pointer(at_the_edge, cx);
        // Showing the caret would scroll back to a word or paragraph's far end.
        self.reveals_caret = false;
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, point, px};

    use super::super::tests::{line_height_of, narrow_field, place_of, press_at, selected};
    use super::super::*;
    use crate::autoscroll::AUTOSCROLL_INTERVAL;

    fn hold(steps: usize, cx: &mut VisualTestContext) {
        for _ in 0..steps {
            cx.executor().advance_clock(AUTOSCROLL_INTERVAL);
            cx.run_until_parked();
        }
    }

    fn drag_to(position: Point<Pixels>, cx: &mut VisualTestContext) {
        cx.simulate_mouse_move(position, MouseButton::Left, Modifiers::none());
        cx.run_until_parked();
    }

    fn bounds_of(field: &Entity<TextField>, cx: &mut VisualTestContext) -> Bounds<Pixels> {
        field.read_with(cx, |field, _| field.last_bounds.unwrap())
    }

    fn scroll_of(field: &Entity<TextField>, cx: &mut VisualTestContext) -> Point<Pixels> {
        field.read_with(cx, |field, _| field.scroll)
    }

    fn field_at_its_start<'a>(
        text: &'static str,
        is_multi_line: bool,
        cx: &'a mut TestAppContext,
    ) -> (Entity<TextField>, &'a mut VisualTestContext) {
        let (field, cx) = narrow_field(cx, move |field| match is_multi_line {
            true => field.multi_line(3..=3),
            false => field,
        });
        field.update(cx, |field, cx| {
            field.set_text(text, cx);
            field.edit(EditedText::move_to_start, cx);
        });
        cx.run_until_parked();
        (field, cx)
    }

    const LONG_LINE: &str = "a branch name far longer than the field that holds it is wide";
    const LINES: &str = "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine";

    #[test]
    fn a_drag_held_still_past_either_side_of_a_one_line_field_selects_to_that_end() {
        let mut cx = TestAppContext::single();
        let (field, cx) = field_at_its_start(LONG_LINE, false, &mut cx);
        let bounds = bounds_of(&field, cx);
        let start = place_of(2, &field, cx) - point(px(2.0), px(0.0));
        press_at(start, 1, cx);
        drag_to(point(bounds.right() + px(2.0), start.y), cx);
        let after_the_move = scroll_of(&field, cx);
        assert!(selected(&field, cx).len() < LONG_LINE.len() - 2);

        hold(1, cx);
        assert!(scroll_of(&field, cx).x > after_the_move.x);
        hold(100, cx);
        assert_eq!(selected(&field, cx), LONG_LINE[2..]);

        drag_to(point(bounds.left() - px(2.0), start.y), cx);
        hold(100, cx);
        assert_eq!(selected(&field, cx), LONG_LINE[..2]);
        assert_eq!(scroll_of(&field, cx).x, px(0.0));
    }

    #[test]
    fn a_drag_held_below_a_tall_field_scrolls_a_line_a_step_until_it_is_let_go() {
        let mut cx = TestAppContext::single();
        let (field, cx) = field_at_its_start(LINES, true, &mut cx);
        let (bounds, line) = (bounds_of(&field, cx), line_height_of(&field, cx));
        let below = point(bounds.right(), bounds.bottom() + px(2.0));
        press_at(bounds.origin, 1, cx);
        drag_to(below, cx);
        assert_eq!(scroll_of(&field, cx).y, line);

        hold(2, cx);
        assert_eq!(scroll_of(&field, cx).y, line * 3.0);
        assert_eq!(selected(&field, cx), "one\ntwo\nthree\nfour\nfive\nsix");

        cx.simulate_mouse_up(below, MouseButton::Left, Modifiers::none());
        hold(10, cx);
        assert_eq!(scroll_of(&field, cx).y, line * 3.0);
    }

    #[test]
    fn a_drag_brought_back_over_the_field_stops_scrolling() {
        let mut cx = TestAppContext::single();
        let (field, cx) = field_at_its_start(LINES, true, &mut cx);
        let bounds = bounds_of(&field, cx);
        press_at(bounds.origin, 1, cx);
        drag_to(point(bounds.right(), bounds.bottom() + px(2.0)), cx);
        hold(1, cx);

        drag_to(bounds.center(), cx);
        let back_inside = scroll_of(&field, cx);
        hold(10, cx);

        assert_eq!(scroll_of(&field, cx), back_inside);
    }

    #[test]
    fn a_drag_by_paragraphs_held_above_one_taller_than_the_field_goes_on_past_its_start() {
        const TALL: &str = "first\none two three four five six seven eight nine ten eleven twelve";
        let mut cx = TestAppContext::single();
        let (field, cx) = field_at_its_start(TALL, true, &mut cx);
        field.update(cx, |field, cx| field.edit(EditedText::move_to_end, cx));
        cx.run_until_parked();
        let bounds = bounds_of(&field, cx);
        press_at(bounds.center(), 3, cx);
        drag_to(point(bounds.center().x, bounds.top() - px(2.0)), cx);

        hold(100, cx);

        assert_eq!(scroll_of(&field, cx).y, px(0.0));
        assert_eq!(selected(&field, cx), TALL);
    }
}
