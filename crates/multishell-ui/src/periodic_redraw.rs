//! A view's redraw on a clock, for the times it shows.

use std::time::Duration;

use gpui::{Context, Task};

/// Ends when the task is dropped or the view goes.
pub fn redraw_every<V: 'static>(period: Duration, cx: &mut Context<V>) -> Task<()> {
    cx.spawn(async move |view, cx| {
        loop {
            cx.background_executor().timer(period).await;
            if view.update(cx, |_, cx| cx.notify()).is_err() {
                return;
            }
        }
    })
}
