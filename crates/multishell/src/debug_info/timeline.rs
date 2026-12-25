//! What the charts draw over one range: a slot per point, oldest first, `None`
//! where no sample landed, so a fresh history fills from the right.

use std::ops::Range;

use super::chart_points::ChartPoint;
use super::figure_text;
use super::metric::DebugMetric;
use super::range::DebugRange;
use super::smoothness::{STALL_THRESHOLD, Smoothness};
use super::timeline_slot::TimelineSlot;
use crate::debug_tools::DebugSample;
use crate::words::t;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct DebugTimeline {
    pub(super) range: DebugRange,
    pub(super) slots: Vec<Option<TimelineSlot>>,
    /// The seconds in the range whose longest frame was a stall.
    stalled_second_count: usize,
}

impl DebugTimeline {
    /// `samples` are the newest the range covers, oldest first.
    pub(super) fn new(samples: &[&DebugSample], range: DebugRange) -> DebugTimeline {
        let mut slots = vec![None; range.slot_count()];
        let slot_number = |sample: &DebugSample| sample.sequence / range.seconds_per_slot();
        if let Some(newest) = samples.last() {
            let newest_number = slot_number(newest);
            for seconds in samples.chunk_by(|a, b| slot_number(a) == slot_number(b)) {
                let place = seconds
                    .first()
                    .map(|first| newest_number - slot_number(first))
                    .and_then(|age| slots.len().checked_sub(age + 1))
                    .and_then(|index| slots.get_mut(index));
                if let Some(place) = place {
                    *place = TimelineSlot::of(seconds);
                }
            }
        }
        DebugTimeline {
            range,
            slots,
            stalled_second_count: stalled_seconds(samples).min(range.sample_count()),
        }
    }

    pub(super) fn has_stalls(&self) -> bool {
        self.stalled_second_count > 0
    }

    /// The range's stalls, as the header sums them up.
    pub(super) fn stall_summary(&self) -> String {
        t!(
            "debug-stalled-seconds",
            count = self.stalled_second_count,
            threshold = figure_text::duration(STALL_THRESHOLD)
        )
    }

    /// The slot under the pointer, else the latest, which a tile reads too where
    /// the pointer is over a second with no sample.
    pub(super) fn shown_slot(&self, hovered: Option<usize>) -> Option<&TimelineSlot> {
        self.slot(hovered)
            .or_else(|| self.slots.last().and_then(Option::as_ref))
    }

    pub(super) fn slot(&self, index: Option<usize>) -> Option<&TimelineSlot> {
        self.slots.get(index?)?.as_ref()
    }

    /// The slots a stall fell in, joined where one follows another.
    pub(super) fn stalled_slots(&self) -> Vec<Range<usize>> {
        let mut runs: Vec<Range<usize>> = Vec::new();
        for (index, slot) in self.slots.iter().enumerate() {
            let is_stalled = slot
                .as_ref()
                .is_some_and(|slot| slot.smoothness() == Smoothness::Stalled);
            match runs.last_mut() {
                _ if !is_stalled => {}
                Some(run) if run.end == index => run.end += 1,
                _ => runs.push(index..index + 1),
            }
        }
        runs
    }

    /// Each slot's bands stacked, the scale set by the tallest stack.
    pub(super) fn points(&self, metric: DebugMetric) -> Vec<Option<ChartPoint>> {
        let stacks: Vec<Option<Vec<f64>>> = self
            .slots
            .iter()
            .map(|slot| {
                let mut top = 0.0;
                let values = metric.values(slot.as_ref()?)?.into_iter();
                Some(
                    values
                        .map(|value| {
                            top += value;
                            top
                        })
                        .collect(),
                )
            })
            .collect();
        let peak = stacks
            .iter()
            .flatten()
            .filter_map(|stack| stack.last().copied())
            .fold(0.0, f64::max);
        let scale = metric.scale_for(peak);
        stacks
            .into_iter()
            .map(|stack| {
                Some(ChartPoint {
                    tops: stack?.iter().map(|top| (top / scale).min(1.0)).collect(),
                })
            })
            .collect()
    }
}

/// By each frame's length, not one a sample: a freeze holds the sampler too, so
/// ten seconds frozen land in a single sample.
fn stalled_seconds(samples: &[&DebugSample]) -> usize {
    samples
        .iter()
        .filter_map(|sample| sample.frame_rate.longest_frame)
        .filter(|frame| *frame >= STALL_THRESHOLD)
        .map(|frame| frame.as_secs_f64().ceil() as usize)
        .sum()
}

#[cfg(test)]
pub(super) mod tests {
    use std::time::Duration;

    use super::*;
    use crate::debug_tools::tests::{sample, thread_cpu_of};

    fn timeline(samples: &[DebugSample], range: DebugRange) -> DebugTimeline {
        let skipped = samples.len().saturating_sub(range.sample_count());
        DebugTimeline::new(&samples[skipped..].iter().collect::<Vec<_>>(), range)
    }

    fn with_longest_frame(sequence: usize, milliseconds: u64) -> DebugSample {
        let mut second = sample(sequence);
        second.frame_rate.longest_frame = Some(Duration::from_millis(milliseconds));
        second
    }

    fn starting_runs(sequence: usize, runs_started: u64) -> DebugSample {
        DebugSample {
            runs_started,
            ..sample(sequence)
        }
    }

    fn newest_tops(timeline: &DebugTimeline, metric: DebugMetric) -> Vec<f64> {
        let points = timeline.points(metric);
        points.last().unwrap().as_ref().unwrap().tops.clone()
    }

    fn assert_close(tops: &[f64], expected: &[f64]) {
        assert_eq!(tops.len(), expected.len());
        for (top, wanted) in tops.iter().zip(expected) {
            assert!(
                (top - wanted).abs() < 0.0001,
                "{tops:?} is not {expected:?}"
            );
        }
    }

    #[test]
    fn a_fresh_history_fills_from_the_right_with_empty_slots_before_it() {
        let samples: Vec<_> = (0..3).map(sample).collect();
        let timeline = timeline(&samples, DebugRange::OneMinute);

        assert_eq!(timeline.slots.len(), 60);
        assert!(timeline.slots[..57].iter().all(Option::is_none));
        assert!(timeline.slots[57..].iter().all(Option::is_some));
        assert_eq!(
            DebugTimeline::new(&[], DebugRange::OneMinute).slots.len(),
            60
        );
    }

    #[test]
    fn a_slot_of_several_seconds_holds_the_same_ones_as_the_history_grows() {
        let samples: Vec<_> = (0..12).map(|it| starting_runs(it, it as u64)).collect();
        let early = timeline(&samples[..11], DebugRange::FifteenMinutes);
        let later = timeline(&samples, DebugRange::FifteenMinutes);

        let before_newest =
            |timeline: &DebugTimeline| timeline.slots[timeline.slots.len() - 2].clone().unwrap();
        assert_eq!(before_newest(&later), before_newest(&early));
        assert_eq!(before_newest(&later).runs_started_per_second, 7.0);
    }

    #[test]
    fn a_full_range_fills_every_slot() {
        for &range in DebugRange::ALL {
            let samples: Vec<_> = (3..1_203).map(sample).collect();
            let timeline = timeline(&samples, range);
            assert!(timeline.slots.iter().all(Option::is_some), "{range:?}");
        }
    }

    #[test]
    fn a_freeze_counts_the_seconds_it_held_the_frame_and_no_more_than_the_range() {
        let frozen = |milliseconds| {
            timeline(
                &[with_longest_frame(0, milliseconds)],
                DebugRange::OneMinute,
            )
            .stalled_second_count
        };
        assert_eq!(frozen(10_000), 10);
        assert_eq!(frozen(90_000), 60);
    }

    #[test]
    fn a_stall_is_counted_over_the_range_alone_and_summed_up_in_words() {
        let samples: Vec<_> = (0..120)
            .map(|it| with_longest_frame(it, if it == 10 || it > 115 { 150 } else { 9 }))
            .collect();
        let minute = timeline(&samples, DebugRange::OneMinute);
        assert_eq!(minute.stall_summary(), "4 seconds with a frame over 100 ms");
        assert!(minute.has_stalls());
        let five = timeline(&samples, DebugRange::FiveMinutes);
        assert_eq!(five.stalled_second_count, 5);

        let smooth = timeline(&samples[20..60], DebugRange::OneMinute);
        assert_eq!(smooth.stall_summary(), "0 seconds with a frame over 100 ms");
        assert!(!smooth.has_stalls());
    }

    #[test]
    fn stalled_slots_are_joined_where_one_follows_another() {
        let samples: Vec<_> = [9, 150, 150, 9, 150]
            .into_iter()
            .enumerate()
            .map(|(sequence, frame)| with_longest_frame(sequence, frame))
            .collect();
        let runs = timeline(&samples, DebugRange::OneMinute).stalled_slots();
        assert_eq!(runs, [56..58, 59..60]);
    }

    #[test]
    fn a_chart_is_scaled_to_its_peak_but_never_below_its_floor() {
        let second = |sequence, runs_started, app_memory, children_memory| DebugSample {
            runs_started,
            app_memory: Some(app_memory),
            children_memory,
            ..sample(sequence)
        };
        let samples = [second(0, 2, 100, 300), second(1, 4, 200, 900)];
        let timeline = timeline(&samples, DebugRange::OneMinute);

        assert_close(&newest_tops(&timeline, DebugMetric::CliActivity), &[0.4]);
        let memory = newest_tops(&timeline, DebugMetric::Memory);
        assert_close(&memory, &[200.0 / 1_210.0, 200.0 / 1_210.0, 1.0 / 1.1]);
    }

    #[test]
    fn split_tiles_stack_their_bands_in_the_order_of_their_legends() {
        let mut second = sample(0);
        second.app_cpu_percent = Some(40.0);
        second.children_cpu_percent = 20.0;
        second.thread_cpu = Some(thread_cpu_of(25, 10));
        second.app_memory = Some(400);
        second.terminal_memory = 150;
        second.children_memory = 700;
        second.activity.interrupt_wakeups = Some(30);
        second.activity.package_idle_wakeups = Some(8);
        let timeline = timeline(&[second], DebugRange::OneMinute);

        let tops = |metric| newest_tops(&timeline, metric);
        assert_close(&tops(DebugMetric::Cpu), &[0.25, 0.35, 0.4, 0.6]);
        assert_close(
            &tops(DebugMetric::Memory),
            &[250.0 / 1_210.0, 400.0 / 1_210.0, 1_100.0 / 1_210.0],
        );
        assert_close(&tops(DebugMetric::Wakeups), &[8.0 / 30.0, 1.0]);
    }

    #[test]
    fn a_tile_shows_the_hovered_slot_and_otherwise_the_latest() {
        let samples: Vec<_> = (0..2).map(|it| starting_runs(it, it as u64 * 3)).collect();
        let timeline = timeline(&samples, DebugRange::OneMinute);
        let shown = |hovered| {
            timeline
                .shown_slot(hovered)
                .unwrap()
                .runs_started_per_second
        };

        assert_eq!(shown(Some(58)), 0.0);
        for elsewhere in [None, Some(0), Some(150)] {
            assert_eq!(shown(elsewhere), 3.0, "{elsewhere:?}");
        }
        assert_eq!(timeline.slot(Some(150)), None);
    }
}
