//! A moment as a UTC calendar date and time of day, to the second, for the
//! ISO 8601 text Foundation's formatters wrote.

/// Seconds in a day, leap seconds aside as Unix time sets them aside.
const SECONDS_PER_DAY: u64 = 86_400;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UtcTime {
    pub year: u64,
    pub month: u64,
    pub day: u64,
    pub hour: u64,
    pub minute: u64,
    pub second: u64,
}

impl UtcTime {
    pub fn from_unix_seconds(seconds: u64) -> UtcTime {
        let (year, month, day) = civil_date(seconds / SECONDS_PER_DAY);
        let time = seconds % SECONDS_PER_DAY;
        UtcTime {
            year,
            month,
            day,
            hour: time / 3600,
            minute: time % 3600 / 60,
            second: time % 60,
        }
    }

    /// Before 1970 reads as 1970, which no moment the app records is.
    pub fn from_system_time(moment: std::time::SystemTime) -> UtcTime {
        let since_epoch = moment.duration_since(std::time::UNIX_EPOCH);
        UtcTime::from_unix_seconds(since_epoch.unwrap_or_default().as_secs())
    }

    /// `2026-12-11T09:30:05Z`, as `JSONEncoder`'s `.iso8601` wrote a date.
    pub fn iso_8601(self) -> String {
        self.iso_8601_with_time_separator(':')
    }

    pub fn iso_8601_with_time_separator(self, separator: char) -> String {
        format!(
            "{:04}-{:02}-{:02}T{:02}{separator}{:02}{separator}{:02}Z",
            self.year, self.month, self.day, self.hour, self.minute, self.second
        )
    }
}

/// The Gregorian date `days` after 1970-01-01, by Howard Hinnant's
/// `civil_from_days`.
fn civil_date(days: u64) -> (u64, u64, u64) {
    let shifted = days + 719_468;
    let era = shifted / 146_097;
    let day_of_era = shifted % 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_system_time_is_its_whole_seconds_since_1970() {
        let moment = std::time::UNIX_EPOCH + std::time::Duration::from_millis(1_700_000_000_900);
        assert_eq!(
            UtcTime::from_system_time(moment),
            UtcTime::from_unix_seconds(1_700_000_000)
        );
    }

    #[test]
    fn a_moment_is_written_as_its_utc_date_and_time() {
        assert_eq!(
            UtcTime::from_unix_seconds(0).iso_8601(),
            "1970-01-01T00:00:00Z"
        );
        assert_eq!(
            UtcTime::from_unix_seconds(1_700_000_000).iso_8601(),
            "2023-11-14T22:13:20Z"
        );
        assert_eq!(
            UtcTime::from_unix_seconds(951_825_600).iso_8601_with_time_separator('-'),
            "2000-02-29T12-00-00Z"
        );
    }
}
