//! When a window gives back the buffers it is not showing: once it has drawn nothing for a
//! while. See docs/develop/memory.md.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{App, Window};
use multishell_platform::release_spare_buffers;

/// Past a redraw a second, as of an agent's state, whose every frame would make them again.
const REST_BEFORE_RELEASE: Duration = Duration::from_secs(2);

/// Held by a window's root, which notes each time it draws.
#[derive(Default)]
pub(crate) struct SpareBuffers {
    /// `None` once they are given back.
    last_draw: Rc<Cell<Option<Instant>>>,
}

impl SpareBuffers {
    /// One timer runs from the first draw to the rest after the last, as one for each draw
    /// would cost more than the draw of a short line.
    pub(crate) fn note_draw(&self, window: &Window, cx: &mut App) {
        let now = cx.background_executor().now();
        let is_timer_running = self.last_draw.replace(Some(now)).is_some();
        if is_timer_running {
            return;
        }
        let last_draw = self.last_draw.clone();
        let window = window.window_handle();
        cx.spawn(async move |cx| {
            while let Some(drawn_at) = last_draw.get() {
                let executor = cx.background_executor();
                let rested = executor.now().saturating_duration_since(drawn_at);
                if rested >= REST_BEFORE_RELEASE {
                    last_draw.set(None);
                } else {
                    executor.timer(REST_BEFORE_RELEASE - rested).await;
                }
            }
            let _window_closed =
                window.update(cx, |_, window, cx| release_spare_buffers(window, cx));
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Context, IntoElement, Render, TestAppContext, VisualTestContext, div};
    use multishell_platform::spare_buffer_releases_for_test;

    use super::*;

    #[derive(Default)]
    struct Root(SpareBuffers);

    impl Render for Root {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.0.note_draw(window, cx);
            div()
        }
    }

    fn wait(length: Duration, cx: &mut VisualTestContext) {
        cx.executor().advance_clock(length);
        cx.run_until_parked();
    }

    fn releases(cx: &mut VisualTestContext) -> usize {
        cx.update(|_, cx| spare_buffer_releases_for_test(cx))
    }

    #[gpui::test]
    fn a_window_that_rests_gives_its_spare_buffers_back_once_each_rest(cx: &mut TestAppContext) {
        let (root, cx) = cx.add_window_view(|_, _| Root::default());

        wait(REST_BEFORE_RELEASE - Duration::from_millis(1), cx);
        assert_eq!(releases(cx), 0);
        wait(Duration::from_millis(1), cx);
        assert_eq!(releases(cx), 1);
        wait(REST_BEFORE_RELEASE * 5, cx);
        assert_eq!(releases(cx), 1);

        root.update(cx, |_, cx| cx.notify());
        wait(REST_BEFORE_RELEASE, cx);
        assert_eq!(releases(cx), 2);
    }

    #[gpui::test]
    fn a_window_drawn_every_second_keeps_its_buffers_until_it_rests(cx: &mut TestAppContext) {
        let (root, cx) = cx.add_window_view(|_, _| Root::default());

        for _ in 0..10 {
            wait(Duration::from_secs(1), cx);
            root.update(cx, |_, cx| cx.notify());
            cx.run_until_parked();
        }
        assert_eq!(releases(cx), 0);

        wait(REST_BEFORE_RELEASE, cx);
        assert_eq!(releases(cx), 1);
    }
}
