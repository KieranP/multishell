//! A moment as the user's clock writes it: its time, and its day where that is
//! not today.

mod age;

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::SystemTime;

use jiff::{Timestamp, Zoned, civil::Date, tz::TimeZone};

pub(crate) use age::age_text;

/// A local day, hour and minute, and whether the text names the day.
type WrittenMinute = (Date, i8, i8, bool);

/// Every row with an old answer asks on each draw, and macOS takes 0.1 ms a time.
static WRITTEN: LazyLock<Mutex<HashMap<WrittenMinute, String>>> = LazyLock::new(Mutex::default);
const MOST_KEPT: usize = 64;

/// `10:13 PM`, or `Nov 14, 2023 at 10:13 PM` for another day's, which would
/// otherwise read as hours old.
pub(crate) fn clock_text(moment: SystemTime, now: SystemTime) -> String {
    let Some(at) = local(moment) else {
        return written(moment, true);
    };
    let includes_day = local(now).map(|it| it.date()) != Some(at.date());
    let minute = (at.date(), at.hour(), at.minute(), includes_day);
    let Ok(mut kept) = WRITTEN.lock() else {
        return written(moment, includes_day);
    };
    if kept.len() >= MOST_KEPT && !kept.contains_key(&minute) {
        kept.clear();
    }
    kept.entry(minute)
        .or_insert_with(|| written(moment, includes_day))
        .clone()
}

/// `10:13:05 PM`, for telling one second from the next.
pub(crate) fn clock_text_with_seconds(moment: SystemTime) -> String {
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
        let locale = sys_locale::get_locale().unwrap_or_default();
        local(moment)
            .map(|moment| seconds_in_locale(&moment, &locale))
            .unwrap_or_default()
    }
}

/// `None` for a moment past the years `jiff` counts.
fn local(moment: SystemTime) -> Option<Zoned> {
    let timestamp = Timestamp::try_from(moment).ok()?;
    Some(timestamp.to_zoned(TimeZone::system()))
}

#[cfg(target_os = "macos")]
fn written(moment: SystemTime, includes_day: bool) -> String {
    use objc2_foundation::NSDateFormatterStyle;

    let day = match includes_day {
        true => NSDateFormatterStyle::MediumStyle,
        false => NSDateFormatterStyle::NoStyle,
    };
    formatted(moment, day, NSDateFormatterStyle::ShortStyle)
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

#[cfg(not(target_os = "macos"))]
fn written(moment: SystemTime, includes_day: bool) -> String {
    let locale = sys_locale::get_locale().unwrap_or_default();
    local(moment)
        .map(|moment| in_locale(&moment, includes_day, &locale))
        .unwrap_or_default()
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

#[cfg(any(not(target_os = "macos"), test))]
fn counts_twelve_hours(locale: &str) -> bool {
    let tag = locale.replace('_', "-");
    let mut parts = tag.split(['-', '.', '@']);
    let language = parts.next().unwrap_or_default();
    language == "en" && !matches!(parts.next(), Some("GB" | "IE"))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn only_another_days_moment_says_its_day() {
        let now = SystemTime::now();
        let long_ago = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);

        assert_eq!(clock_text(now, now), written(now, false));
        assert_eq!(clock_text(long_ago, now), written(long_ago, true));
        assert!(clock_text(long_ago, now).len() > clock_text(now, now).len());
        assert_ne!(
            clock_text_with_seconds(now),
            clock_text_with_seconds(now + Duration::from_secs(1))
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
        assert_eq!(seconds_in_locale(&moment, "en_US"), "10:03:00 PM");
        assert_eq!(seconds_in_locale(&moment, "de-DE"), "22:03:00");
    }
}
