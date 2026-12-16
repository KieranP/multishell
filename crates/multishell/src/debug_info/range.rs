//! How far back Debug Info looks: the spans a load average is taken over.

use crate::words::t;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum DebugRange {
    #[default]
    OneMinute,
    FiveMinutes,
    FifteenMinutes,
}

impl DebugRange {
    pub(super) const ALL: [DebugRange; 3] = [
        DebugRange::OneMinute,
        DebugRange::FiveMinutes,
        DebugRange::FifteenMinutes,
    ];

    /// One sample a second.
    pub(super) const fn sample_count(self) -> usize {
        match self {
            DebugRange::OneMinute => 60,
            DebugRange::FiveMinutes => 300,
            DebugRange::FifteenMinutes => 900,
        }
    }

    /// Seconds drawn as one point, so a chart draws at most 180 of them.
    pub(super) fn seconds_per_slot(self) -> usize {
        match self {
            DebugRange::OneMinute => 1,
            DebugRange::FiveMinutes => 2,
            DebugRange::FifteenMinutes => 5,
        }
    }

    pub(super) fn slot_count(self) -> usize {
        self.sample_count() / self.seconds_per_slot()
    }

    pub(super) fn title(self) -> String {
        match self {
            DebugRange::OneMinute => t!("debug-range-one-minute"),
            DebugRange::FiveMinutes => t!("debug-range-five-minutes"),
            DebugRange::FifteenMinutes => t!("debug-range-fifteen-minutes"),
        }
    }

    /// The left end of a chart's axis.
    pub(super) fn ago_title(self) -> String {
        match self {
            DebugRange::OneMinute => t!("debug-range-one-minute-ago"),
            DebugRange::FiveMinutes => t!("debug-range-five-minutes-ago"),
            DebugRange::FifteenMinutes => t!("debug-range-fifteen-minutes-ago"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_range_draws_more_than_180_points_and_each_covers_its_seconds_whole() {
        for range in DebugRange::ALL {
            assert!(range.slot_count() <= 180, "{range:?}");
            assert_eq!(
                range.slot_count() * range.seconds_per_slot(),
                range.sample_count()
            );
        }
    }
}
