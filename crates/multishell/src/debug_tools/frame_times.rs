//! How evenly frames came while something moved in every one of them, as a scroll does. A window
//! at rest draws none, so a sample's second has no such figures.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use gpui::{App, Window};

use super::frame_watch::{count_window_draws, window_draws};

/// Times each frame the window draws, from the display asking for it to its asking for the next.
pub(crate) struct FrameTimer(Rc<RefCell<TimedFrames>>);

struct TimedFrames {
    last: AskedForFrame,
    has_been_asked: bool,
    times: Vec<Duration>,
}

struct AskedForFrame {
    at: Instant,
    /// The draws before this frame's own.
    draws: u64,
}

impl AskedForFrame {
    fn now(cx: &App) -> AskedForFrame {
        AskedForFrame {
            at: cx.background_executor().now(),
            draws: window_draws(cx),
        }
    }
}

impl FrameTimer {
    pub(crate) fn start(window: &mut Window, cx: &mut App) -> FrameTimer {
        count_window_draws(cx);
        let frames = Rc::new(RefCell::new(TimedFrames {
            last: AskedForFrame::now(cx),
            has_been_asked: false,
            times: Vec::new(),
        }));
        note_next_frame(Rc::downgrade(&frames), window);
        FrameTimer(frames)
    }

    /// How long each frame took, `None` where the display asked for none at all.
    pub(crate) fn stop(self) -> Option<Vec<Duration>> {
        let mut frames = self.0.borrow_mut();
        let times = std::mem::take(&mut frames.times);
        frames.has_been_asked.then_some(times)
    }
}

fn note_next_frame(frames: Weak<RefCell<TimedFrames>>, window: &Window) {
    window.on_next_frame(move |window, cx| {
        let Some(timing) = frames.upgrade() else {
            return;
        };
        timing.borrow_mut().note_asked(AskedForFrame::now(cx));
        note_next_frame(frames, window);
    });
}

impl TimedFrames {
    /// One nothing was drawn for is no frame, so a still view misses none.
    fn note_asked(&mut self, asked: AskedForFrame) {
        if self.has_been_asked && asked.draws != self.last.draws {
            self.times
                .push(asked.at.saturating_duration_since(self.last.at));
        }
        self.has_been_asked = true;
        self.last = asked;
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FrameTimeSummary {
    pub(crate) median: Duration,
    pub(crate) percentile_95: Duration,
    pub(crate) worst: Duration,
    /// Refreshes that came and went over a frame still being drawn, `None`
    /// where the display does not tell its rate.
    pub(crate) missed_refreshes: Option<u64>,
}

impl FrameTimeSummary {
    /// `times` is how long after each frame drawn the window was next asked for one, and
    /// `refresh` the time between two refreshes of its display. `None` for no frames.
    pub(crate) fn of(
        mut times: Vec<Duration>,
        refresh: Option<Duration>,
    ) -> Option<FrameTimeSummary> {
        times.sort_unstable();
        let worst = *times.last()?;
        Some(FrameTimeSummary {
            median: nearest_rank(&times, 50),
            percentile_95: nearest_rank(&times, 95),
            worst,
            missed_refreshes: refresh.and_then(|refresh| missed_refreshes(&times, refresh)),
        })
    }
}

/// Of the whole run at once: a display's ticks wander either side of its rate, and a late
/// frame's next one comes early, so rounding each alone would count wrong.
fn missed_refreshes(times: &[Duration], refresh: Duration) -> Option<u64> {
    let run: Duration = times.iter().sum();
    let refreshes = (run.as_secs_f64() / refresh.as_secs_f64()).round();
    refreshes
        .is_finite()
        .then(|| (refreshes as u64).saturating_sub(times.len() as u64))
}

/// `sorted` holds one at least.
fn nearest_rank(sorted: &[Duration], percent: usize) -> Duration {
    let rank = (sorted.len() * percent).div_ceil(100).max(1);
    sorted.get(rank - 1).copied().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const REFRESH: Duration = Duration::from_millis(10);

    fn times(milliseconds: &[u64]) -> Vec<Duration> {
        milliseconds
            .iter()
            .copied()
            .map(Duration::from_millis)
            .collect()
    }

    fn missed(milliseconds: &[u64]) -> Option<u64> {
        FrameTimeSummary::of(times(milliseconds), Some(REFRESH))?.missed_refreshes
    }

    #[test]
    fn the_middle_the_95th_of_a_hundred_and_the_worst_are_of_the_frames_in_order_of_length() {
        let from_longest: Vec<u64> = (1..=100).rev().collect();

        let read = FrameTimeSummary::of(times(&from_longest), None).unwrap();

        assert_eq!(read.median, Duration::from_millis(50));
        assert_eq!(read.percentile_95, Duration::from_millis(95));
        assert_eq!(read.worst, Duration::from_millis(100));
        assert_eq!(read.missed_refreshes, None);
    }

    #[test]
    fn one_frame_is_its_own_median_and_worst_and_none_has_no_times() {
        let one = FrameTimeSummary::of(times(&[8]), None).unwrap();
        assert_eq!(
            [one.median, one.percentile_95, one.worst],
            [Duration::from_millis(8); 3]
        );
        assert_eq!(FrameTimeSummary::of(Vec::new(), Some(REFRESH)), None);
    }

    #[test]
    fn a_refresh_is_missed_for_each_that_came_while_a_frame_was_drawn() {
        assert_eq!(missed(&[10, 10, 10]), Some(0));
        assert_eq!(missed(&[9, 11, 9, 11]), Some(0));
        assert_eq!(missed(&[10, 30, 10]), Some(2));
        assert_eq!(missed(&[10, 34, 6, 10]), Some(2));
        assert_eq!(missed(&[12; 10]), Some(2));
    }

    #[test]
    fn frames_faster_than_the_display_or_on_one_of_no_length_miss_nothing_they_can_name() {
        assert_eq!(missed(&[2, 2, 2]), Some(0));
        assert_eq!(
            FrameTimeSummary::of(times(&[8]), Some(Duration::ZERO))
                .unwrap()
                .missed_refreshes,
            None
        );
    }
}
