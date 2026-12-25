//! Scrolling on while a drag that selects is held past an edge, in a pane, a file
//! tab and a text field alike.

use std::time::Duration;

use gpui::{Context, Task, Window};

/// Ghostty's `selection_scroll_ms`: how often it scrolls a row.
pub const AUTOSCROLL_INTERVAL: Duration = Duration::from_millis(15);

/// Begins, goes on with or ends `autoscroll`, by whether the drag is past an
/// edge now.
pub fn follow_autoscroll<V: 'static>(
    autoscroll: &mut Option<Task<()>>,
    is_past_an_edge: bool,
    step: fn(&mut V, &mut Window, &mut Context<V>),
    window: &mut Window,
    cx: &mut Context<V>,
) {
    if !is_past_an_edge {
        *autoscroll = None;
        return;
    }
    autoscroll.get_or_insert_with(|| {
        cx.spawn_in(window, async move |view, cx| {
            loop {
                cx.background_executor().timer(AUTOSCROLL_INTERVAL).await;
                if view.update_in(cx, step).is_err() {
                    return;
                }
            }
        })
    });
}

/// The way a drag held at `at` scrolls at each step: back (−1) before `start`,
/// on (+1) past `end`, and not at all between them.
pub fn side_past(at: f32, start: f32, end: f32) -> i32 {
    if at < start {
        -1
    } else if at > end {
        1
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drag_held_above_the_rows_scrolls_up_below_them_down_and_over_them_not_at_all() {
        assert_eq!(side_past(40.0, 50.0, 400.0), -1);
        assert_eq!(side_past(410.0, 50.0, 400.0), 1);
        assert_eq!(side_past(200.0, 50.0, 400.0), 0);
    }
}
