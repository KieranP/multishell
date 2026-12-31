//! How the user's clock writes a moment, by the locale's own pattern.

use std::time::SystemTime;

use jiff::{Timestamp, Zoned, tz::TimeZone};

#[cfg(any(not(target_os = "macos"), test))]
use crate::locale_conventions::counts_twelve_hours;
#[cfg(not(target_os = "macos"))]
use crate::locale_conventions::locale_of_times;

/// `None` for a moment past the years `jiff` counts.
pub fn local_moment(moment: SystemTime) -> Option<Zoned> {
    let timestamp = Timestamp::try_from(moment).ok()?;
    Some(timestamp.to_zoned(TimeZone::system()))
}

/// `10:13 PM`, or `Nov 14, 2023 at 10:13 PM` with the day.
#[cfg(target_os = "macos")]
pub fn written_moment(moment: SystemTime, includes_day: bool) -> String {
    use objc2_foundation::NSDateFormatterStyle;

    let day = match includes_day {
        true => NSDateFormatterStyle::MediumStyle,
        false => NSDateFormatterStyle::NoStyle,
    };
    formatted(moment, day, NSDateFormatterStyle::ShortStyle)
}

/// `10:13 PM`, or `Nov 14, 2023 at 10:13 PM` with the day.
#[cfg(not(target_os = "macos"))]
pub fn written_moment(moment: SystemTime, includes_day: bool) -> String {
    let locale = locale_of_times();
    local_moment(moment)
        .map(|moment| in_locale(&moment, includes_day, &locale))
        .unwrap_or_default()
}

/// `10:13:05 PM`, for telling one second from the next.
pub fn written_moment_to_the_second(moment: SystemTime) -> String {
    #[cfg(target_os = "macos")]
    {
        use objc2_foundation::NSDateFormatterStyle;

        formatted(
            moment,
            NSDateFormatterStyle::NoStyle,
            NSDateFormatterStyle::MediumStyle,
        )
    }
    #[cfg(not(target_os = "macos"))]
    {
        let locale = locale_of_times();
        local_moment(moment)
            .map(|moment| seconds_in_locale(&moment, &locale))
            .unwrap_or_default()
    }
}

#[cfg(target_os = "macos")]
fn formatted(
    moment: SystemTime,
    day: objc2_foundation::NSDateFormatterStyle,
    time: objc2_foundation::NSDateFormatterStyle,
) -> String {
    use objc2_foundation::{NSDate, NSDateFormatter};

    let since_epoch = moment
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    NSDateFormatter::localizedStringFromDate_dateStyle_timeStyle(
        &NSDate::dateWithTimeIntervalSince1970(since_epoch.as_secs_f64()),
        day,
        time,
    )
    .to_string()
}

/// Linux offers no safe call for the locale's own pattern, so this keeps its
/// hours and writes the rest in the app's English.
#[cfg(any(not(target_os = "macos"), test))]
fn in_locale(moment: &Zoned, includes_day: bool, locale: &str) -> String {
    let time = if counts_twelve_hours(locale) {
        "%-I:%M %p"
    } else {
        "%H:%M"
    };
    if includes_day {
        moment
            .strftime(&format!("%b %-d, %Y at {time}"))
            .to_string()
    } else {
        moment.strftime(time).to_string()
    }
}

#[cfg(any(not(target_os = "macos"), test))]
fn seconds_in_locale(moment: &Zoned, locale: &str) -> String {
    let time = if counts_twelve_hours(locale) {
        "%-I:%M:%S %p"
    } else {
        "%H:%M:%S"
    };
    moment.strftime(time).to_string()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_second_later_reads_differently() {
        let now = SystemTime::now();
        assert_ne!(
            written_moment_to_the_second(now),
            written_moment_to_the_second(now + Duration::from_secs(1))
        );
    }

    #[test]
    fn linux_writes_twelve_hours_where_the_locale_counts_them() {
        let moment = "2023-11-14T22:03:00[UTC]".parse::<Zoned>().unwrap();
        let said = |includes_day, locale| in_locale(&moment, includes_day, locale);

        assert_eq!(said(true, "en_US.UTF-8"), "Nov 14, 2023 at 10:03 PM");
        assert_eq!(said(false, "en-NZ"), "10:03 PM");
        assert_eq!(said(false, "en_GB.UTF-8"), "22:03");
        assert_eq!(said(false, "de-DE"), "22:03");
        assert_eq!(said(false, "en-ZA"), "22:03");
        assert_eq!(said(false, "hi-IN"), "10:03 PM");
        assert_eq!(seconds_in_locale(&moment, "en_US"), "10:03:00 PM");
        assert_eq!(seconds_in_locale(&moment, "de-DE"), "22:03:00");
    }
}
