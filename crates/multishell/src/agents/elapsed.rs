//! How long a pane or worker has held, as a row's, card's or worker's corner
//! says it.

use std::time::Duration;

use multishell_core::shared::continuous_instant::ContinuousInstant;

use crate::words::t;

/// A card's and a pane row's time moves by ten seconds.
pub(crate) const ELAPSED_TICK: Duration = Duration::from_secs(10);
const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;
/// Below this a command's runtime keeps its tenths, `0.4s` rather than `0s`.
const TENTHS_BELOW_SECONDS: f64 = 10.0;

/// `41s`, `12m`, `1h 05m`: what a glance needs. `None` for a span below zero,
/// not finite or too long to count, which a clock or report can give.
fn short_elapsed(seconds: f64) -> Option<String> {
    let whole = whole_seconds(seconds)?;
    Some(if whole < MINUTE {
        t!("elapsed-seconds", seconds = whole)
    } else if whole < HOUR {
        t!("elapsed-minutes", minutes = whole / MINUTE)
    } else {
        hours_and_minutes(whole)
    })
}

/// A finished command's runtime: `0.4s`, `45s`, `3m 14s`, then as `short_elapsed`.
pub(crate) fn precise_elapsed(seconds: f64) -> Option<String> {
    let whole = whole_seconds(seconds)?;
    Some(if seconds < TENTHS_BELOW_SECONDS {
        t!("elapsed-seconds-precise", seconds = format!("{seconds:.1}"))
    } else if whole < MINUTE {
        t!("elapsed-seconds", seconds = whole)
    } else if whole < HOUR {
        t!(
            "elapsed-minutes-seconds",
            minutes = whole / MINUTE,
            seconds = whole % MINUTE
        )
    } else {
        hours_and_minutes(whole)
    })
}

/// Since `since`, as of `now`. A `since` after `now` reads `0s`: the clock
/// the rows read ticks every ten seconds, so a state can be younger than it.
pub(crate) fn short_elapsed_since(
    since: Option<ContinuousInstant>,
    now: ContinuousInstant,
) -> Option<String> {
    let since = since?;
    short_elapsed(now.saturating_duration_since(since).as_secs_f64())
}

/// The moment a span reported `age` ago began, as of `received`.
pub(crate) fn began(
    age: Option<Duration>,
    received: ContinuousInstant,
) -> Option<ContinuousInstant> {
    received.checked_sub(age?)
}

fn hours_and_minutes(whole: u64) -> String {
    t!(
        "elapsed-hours",
        hours = whole / HOUR,
        minutes = format!("{:02}", whole % HOUR / MINUTE)
    )
}

/// `None` where the span cannot be a count of seconds.
fn whole_seconds(seconds: f64) -> Option<u64> {
    (seconds.is_finite() && seconds >= 0.0 && seconds < u64::MAX as f64)
        .then(|| seconds.floor() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_glance_is_seconds_then_minutes_then_hours() {
        assert_eq!(short_elapsed(0.0).as_deref(), Some("0s"));
        assert_eq!(short_elapsed(41.0).as_deref(), Some("41s"));
        assert_eq!(short_elapsed(59.9).as_deref(), Some("59s"));
        assert_eq!(short_elapsed(60.0).as_deref(), Some("1m"));
        assert_eq!(short_elapsed(750.0).as_deref(), Some("12m"));
        assert_eq!(short_elapsed(3900.0).as_deref(), Some("1h 05m"));
        assert_eq!(short_elapsed(-1.0), None);
        assert_eq!(short_elapsed(f64::INFINITY), None);
    }

    #[test]
    fn a_duration_too_large_to_count_says_nothing() {
        assert_eq!(short_elapsed(1e300), None);
        assert_eq!(precise_elapsed(1e300), None);
        assert_eq!(short_elapsed(f64::NAN), None);
        assert_eq!(short_elapsed(u64::MAX as f64), None);
    }

    #[test]
    fn a_commands_runtime_keeps_its_seconds() {
        assert_eq!(precise_elapsed(0.42).as_deref(), Some("0.4s"));
        assert_eq!(precise_elapsed(9.5).as_deref(), Some("9.5s"));
        assert_eq!(precise_elapsed(45.0).as_deref(), Some("45s"));
        assert_eq!(precise_elapsed(194.0).as_deref(), Some("3m 14s"));
        assert_eq!(precise_elapsed(3900.0).as_deref(), Some("1h 05m"));
    }

    #[test]
    fn a_time_is_measured_from_when_the_state_began() {
        let now = ContinuousInstant::now();
        let since = now.checked_sub(Duration::from_secs(120));
        assert_eq!(short_elapsed_since(since, now).as_deref(), Some("2m"));
        assert_eq!(short_elapsed_since(None, now), None);
    }

    #[test]
    fn a_state_younger_than_the_clock_reads_zero_rather_than_nothing() {
        let now = ContinuousInstant::now();
        let since = now + Duration::from_secs(8);
        assert_eq!(short_elapsed_since(Some(since), now).as_deref(), Some("0s"));
    }

    #[test]
    fn a_state_began_its_reported_age_before_it_was_received() {
        let received = ContinuousInstant::now();
        let age = Duration::from_secs(30);
        assert_eq!(began(Some(age), received), received.checked_sub(age));
        assert_eq!(began(None, received), None);
    }
}
