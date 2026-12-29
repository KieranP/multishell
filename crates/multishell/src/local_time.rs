//! A moment as the user's clock writes it: its time, and its day where that is
//! not today.

mod age;

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::SystemTime;

use jiff::civil::Date;
use multishell_platform::{local_moment, written_moment};

pub(crate) use age::age_text;

/// A local day, hour and minute, and whether the text names the day.
type WrittenMinute = (Date, i8, i8, bool);

/// Every row with an old answer asks on each draw, and macOS takes 0.1 ms a time.
static WRITTEN: LazyLock<Mutex<HashMap<WrittenMinute, String>>> = LazyLock::new(Mutex::default);
const MOST_KEPT: usize = 64;

/// `10:13 PM`, or `Nov 14, 2023 at 10:13 PM` for another day's, which would
/// otherwise read as hours old.
pub(crate) fn clock_text(moment: SystemTime, now: SystemTime) -> String {
    let Some(at) = local_moment(moment) else {
        return written_moment(moment, true);
    };
    let includes_day = local_moment(now).map(|it| it.date()) != Some(at.date());
    let minute = (at.date(), at.hour(), at.minute(), includes_day);
    let Ok(mut kept) = WRITTEN.lock() else {
        return written_moment(moment, includes_day);
    };
    if kept.len() >= MOST_KEPT && !kept.contains_key(&minute) {
        kept.clear();
    }
    kept.entry(minute)
        .or_insert_with(|| written_moment(moment, includes_day))
        .clone()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn only_another_days_moment_says_its_day() {
        let now = SystemTime::now();
        let long_ago = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);

        assert_eq!(clock_text(now, now), written_moment(now, false));
        assert_eq!(clock_text(long_ago, now), written_moment(long_ago, true));
        assert!(clock_text(long_ago, now).len() > clock_text(now, now).len());
    }
}
