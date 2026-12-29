//! How many frames the window drew in a second, and the longest the main
//! thread kept one waiting. Neither asks for a frame.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{App, AppContext, Global, Task};

use super::sampler::DebugSampler;

/// One frame of a 60 Hz display, which the main thread is asked to answer in.
const FRAME_LENGTH: Duration = Duration::from_micros(16_667);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FrameRate {
    /// `None` where nothing changed on screen, so nothing was drawn.
    pub(crate) frames_per_second: Option<f64>,
    /// A frame's own length and the longest wait past it.
    pub(crate) longest_frame: Option<Duration>,
}

/// Cells, so a draw or an answer wakes nothing that observes the samples.
#[derive(Default)]
pub(super) struct FrameWatch {
    draws: Cell<u32>,
    longest_wait: Cell<Option<Duration>>,
}

impl FrameWatch {
    fn note_draw(&self) {
        self.draws.set(self.draws.get() + 1);
    }

    fn note_answer(&self, wait: Duration) {
        self.longest_wait
            .set(self.longest_wait.get().max(Some(wait)));
    }

    /// What came since the last reading, `elapsed` ago.
    pub(super) fn take_reading(&self, elapsed: Duration) -> FrameRate {
        let draws = self.draws.take();
        FrameRate {
            frames_per_second: (draws > 0 && !elapsed.is_zero())
                .then(|| f64::from(draws) / elapsed.as_secs_f64()),
            longest_frame: self.longest_wait.take().map(|wait| FRAME_LENGTH + wait),
        }
    }
}

/// The window's draws since something first asked to tell one frame from the
/// next, with the tools on or off.
#[derive(Default)]
struct WindowDraws(Cell<u64>);

impl Global for WindowDraws {}

pub(crate) fn count_window_draws(cx: &mut App) {
    cx.default_global::<WindowDraws>();
}

/// Zero until `count_window_draws` is first called.
pub(crate) fn window_draws(cx: &App) -> u64 {
    cx.try_global::<WindowDraws>()
        .map_or(0, |draws| draws.0.get())
}

/// Called by the window's root as it draws.
pub(crate) fn note_window_draw(cx: &App) {
    if let Some(draws) = cx.try_global::<WindowDraws>() {
        draws.0.set(draws.0.get() + 1);
    }
    if let Some(frames) = cx
        .try_global::<DebugSampler>()
        .and_then(DebugSampler::frames)
    {
        frames.note_draw();
    }
}

/// Timed from the timer firing on a thread of its own, so one the system
/// fires late, as for an app out of sight, is no stall.
pub(super) fn time_main_thread(frames: Rc<FrameWatch>, cx: &App) -> Task<()> {
    cx.spawn(async move |cx| {
        loop {
            let timer = cx.background_executor().timer(FRAME_LENGTH);
            let fired_at = cx
                .background_spawn(async move {
                    timer.await;
                    Instant::now()
                })
                .await;
            frames.note_answer(fired_at.elapsed());
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_are_counted_over_the_time_since_the_last_reading() {
        let frames = FrameWatch::default();
        for _ in 0..90 {
            frames.note_draw();
        }

        let rate = frames.take_reading(Duration::from_secs(2));

        assert_eq!(rate.frames_per_second, Some(45.0));
        let quiet = frames.take_reading(Duration::from_secs(1));
        assert_eq!(quiet.frames_per_second, None);
        assert_eq!(quiet.longest_frame, None);
    }

    #[test]
    fn the_longest_wait_is_kept_with_the_frame_it_held_up_and_not_the_last() {
        let frames = FrameWatch::default();
        frames.note_answer(Duration::from_millis(100));
        frames.note_answer(Duration::from_millis(1));

        let rate = frames.take_reading(Duration::from_secs(1));

        assert_eq!(
            rate.longest_frame,
            Some(FRAME_LENGTH + Duration::from_millis(100))
        );
    }
}
