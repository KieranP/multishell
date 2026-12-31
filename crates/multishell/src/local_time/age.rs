//! How long ago a moment was, in words: `4 minutes ago`, `yesterday`.

use std::time::SystemTime;

use jiff::civil::Date;
use multishell_platform::local_moment;

use crate::words::t;

const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;
const DAYS_IN_FOUR_WEEKS: i32 = 28;

/// Up to a day by the time gone, to the nearest of each unit, then by the
/// calendar. `None` for a moment past the years `jiff` counts.
pub(crate) fn age_text(moment: SystemTime, now: SystemTime) -> Option<String> {
    // Another machine's clock can be a little ahead of this one's.
    let seconds = now.duration_since(moment).unwrap_or_default().as_secs();
    let minutes = (seconds + MINUTE / 2) / MINUTE;
    let hours = (seconds + HOUR / 2) / HOUR;
    if seconds < MINUTE {
        return Some(t!("age-seconds", count = seconds));
    }
    if minutes < 60 {
        return Some(t!("age-minutes", count = minutes));
    }
    let (then, today) = (local_moment(moment)?.date(), local_moment(now)?.date());
    if hours < 24 || then == today {
        return Some(t!("age-hours", count = hours));
    }
    Some(calendar_age(then, today))
}

/// `then` is a day before `today`.
fn calendar_age(then: Date, today: Date) -> String {
    let days = (today - then).get_days();
    let months = 12 * (i32::from(today.year()) - i32::from(then.year())) + i32::from(today.month())
        - i32::from(then.month());
    if days < 7 {
        t!("age-days", count = days)
    } else if months >= 12 {
        t!("age-years", count = today.year() - then.year())
    } else if months > 0 && days >= DAYS_IN_FOUR_WEEKS {
        t!("age-months", count = months)
    } else {
        let into_week = |day: Date| i32::from(day.weekday().to_monday_zero_offset());
        t!(
            "age-weeks",
            count = (days + into_week(then) - into_week(today)) / 7
        )
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn under_a_day_is_the_nearest_second_minute_or_hour() {
        let now = SystemTime::now();
        let age = |seconds| age_text(now - Duration::from_secs(seconds), now).unwrap();

        assert_eq!(age(0), "now");
        assert_eq!(age(1), "1 second ago");
        assert_eq!(age(59), "59 seconds ago");
        assert_eq!(age(89), "1 minute ago");
        assert_eq!(age(90), "2 minutes ago");
        assert_eq!(age(59 * 60 + 29), "59 minutes ago");
        assert_eq!(age(59 * 60 + 30), "1 hour ago");
        assert_eq!(age(90 * 60), "2 hours ago");
    }

    #[test]
    fn a_moment_the_clock_has_not_reached_is_now() {
        let now = SystemTime::now();
        let ahead = now + Duration::from_secs(10);
        assert_eq!(age_text(ahead, now).as_deref(), Some("now"));
    }

    #[test]
    fn from_a_day_on_it_is_by_the_calendar() {
        let today: Date = "2026-12-17".parse().unwrap();
        let age = |then: &str| calendar_age(then.parse().unwrap(), today);

        for (then, expected) in [
            ("2026-12-16", "yesterday"),
            ("2026-12-15", "2 days ago"),
            ("2026-12-11", "6 days ago"),
            ("2026-12-10", "last week"),
            ("2026-12-07", "last week"),
            ("2026-12-06", "2 weeks ago"),
            ("2026-11-29", "3 weeks ago"),
            ("2026-11-19", "last month"),
            ("2026-11-01", "last month"),
            ("2026-10-31", "2 months ago"),
            ("2026-01-01", "11 months ago"),
            ("2025-12-31", "last year"),
            ("2024-12-31", "2 years ago"),
        ] {
            assert_eq!(age(then), expected, "{then}");
        }
    }
}
