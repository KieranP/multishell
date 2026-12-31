//! The list scrolling on while a project or a tab is held near its head or foot, the pointer
//! still or not.

use gpui::{
    Context, DragMoveEvent, MouseButton, MouseMoveEvent, PlatformInput, Task, Window, point, px,
};
use multishell_ui::autoscroll::follow_autoscroll;

use super::Sidebar;

/// About a row, so the next one can be aimed for as it comes into view.
const EDGE_DEPTH: f32 = 30.0;
/// Each `AUTOSCROLL_INTERVAL`: some twenty rows a second at the edge itself and past it.
const FASTEST_STEP: f32 = 8.0;

#[derive(Default)]
pub(super) struct DragScroll {
    steps: Option<Task<()>>,
    /// The blocks have moved under the pointer since the drag was last told where it is.
    has_moved_the_rows: bool,
}

impl Sidebar {
    pub(super) fn scroll_under_drag<Dragged: 'static>(
        &mut self,
        _: &DragMoveEvent<Dragged>,
        window: &mut Window,
        cx: &mut Context<Sidebar>,
    ) {
        let is_near_an_edge = self.drag_scroll_step(window) != 0.0;
        follow_autoscroll(
            &mut self.drag_scroll.steps,
            is_near_an_edge,
            Self::take_drag_scroll_step,
            window,
            cx,
        );
    }

    fn drag_scroll_step(&self, window: &Window) -> f32 {
        let (list, pointer) = (self.list_scroll.bounds(), window.mouse_position());
        if pointer.x < list.left() || pointer.x > list.right() {
            return 0.0;
        }
        step_near_an_edge(
            f32::from(pointer.y - list.top()),
            f32::from(list.size.height),
        )
    }

    fn take_drag_scroll_step(&mut self, window: &mut Window, cx: &mut Context<Sidebar>) {
        if !cx.has_active_drag() {
            self.drag_scroll = DragScroll::default();
            return;
        }
        if std::mem::take(&mut self.drag_scroll.has_moved_the_rows) {
            say_the_pointer_moved(window, cx);
        }
        let before = self.list_scroll.offset();
        let furthest = self.list_scroll.max_offset().y;
        let after = (before.y - px(self.drag_scroll_step(window))).clamp(-furthest, px(0.0));
        if after != before.y {
            self.list_scroll.set_offset(point(before.x, after));
            self.drag_scroll.has_moved_the_rows = true;
            cx.notify();
        }
    }
}

/// GPUI looks for what is under a drag only as the pointer moves, so rows passing under a still
/// one would keep the insertion line on the row it was last over, and the drop with it.
fn say_the_pointer_moved(window: &mut Window, cx: &mut Context<Sidebar>) {
    window.defer(cx, |window, cx| {
        let moved = MouseMoveEvent {
            position: window.mouse_position(),
            pressed_button: Some(MouseButton::Left),
            modifiers: window.modifiers(),
        };
        window.dispatch_event(PlatformInput::MouseMove(moved), cx);
    });
}

/// How far down each step goes for a pointer `at` this far into a list of this `height`: up is
/// negative, and it is faster the nearer the edge.
fn step_near_an_edge(at: f32, height: f32) -> f32 {
    let depth = EDGE_DEPTH.min(height / 3.0);
    if depth <= 0.0 {
        return 0.0;
    }
    let past_foot = at - (height - depth);
    let past_head = depth - at;
    let speed = |into: f32| (into / depth).min(1.0) * FASTEST_STEP;
    if past_foot > 0.0 {
        speed(past_foot)
    } else if past_head > 0.0 {
        -speed(past_head)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_is_longest_at_an_edge_and_past_it_and_none_away_from_both() {
        for (at, step) in [
            (-50.0, -FASTEST_STEP),
            (0.0, -FASTEST_STEP),
            (EDGE_DEPTH / 2.0, -FASTEST_STEP / 2.0),
            (EDGE_DEPTH, 0.0),
            (200.0, 0.0),
            (400.0 - EDGE_DEPTH / 2.0, FASTEST_STEP / 2.0),
            (400.0, FASTEST_STEP),
            (450.0, FASTEST_STEP),
        ] {
            assert_eq!(step_near_an_edge(at, 400.0), step, "{at}");
        }
    }

    #[test]
    fn a_list_too_short_for_both_edges_keeps_a_middle_that_does_not_scroll() {
        assert_eq!(step_near_an_edge(15.0, 30.0), 0.0);
        assert_eq!(step_near_an_edge(0.0, 0.0), 0.0);
    }
}
