//! A moment in UTC to the second, for the ISO 8601 text of answers and file names.

use std::time::{SystemTime, UNIX_EPOCH};

use jiff::Timestamp;

/// Never before 1970, which no moment the app records or reads is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UtcTime(Timestamp);

impl UtcTime {
    /// A moment past the years `jiff` counts reads as the last it does.
    pub fn from_unix_seconds(seconds: u64) -> UtcTime {
        let moment = i64::try_from(seconds).map(Timestamp::from_second);
        UtcTime(moment.ok().and_then(Result::ok).unwrap_or(Timestamp::MAX))
    }

    /// Before 1970 reads as 1970.
    pub fn from_system_time(moment: SystemTime) -> UtcTime {
        let since_epoch = moment.duration_since(UNIX_EPOCH);
        UtcTime::from_unix_seconds(since_epoch.unwrap_or_default().as_secs())
    }

    /// `2026-10-27T01:05:00Z`, or with a fraction, an offset from UTC or no seconds;
    /// `None` for a date before 1970.
    pub fn parse_iso_8601(text: &str) -> Option<UtcTime> {
        let moment: Timestamp = text.parse().ok()?;
        let is_since_1970 = moment >= Timestamp::UNIX_EPOCH;
        is_since_1970.then(|| UtcTime::from_unix_seconds(moment.as_second().unsigned_abs()))
    }

    pub fn unix_seconds(self) -> u64 {
        u64::try_from(self.0.as_second()).unwrap_or_default()
    }

    /// `2026-12-11T09:30:05Z`.
    pub fn iso_8601(self) -> String {
        self.0.strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
    }

    /// `iso_8601` with `-` for `:`, which Finder shows as `/`.
    pub(crate) fn file_name_stamp(self) -> String {
        self.0.strftime("%Y-%m-%dT%H-%M-%SZ").to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_iso_date_reads_with_a_fraction_or_an_offset_and_not_in_another_shape() {
        let seconds = |text| UtcTime::parse_iso_8601(text).map(UtcTime::unix_seconds);
        assert_eq!(seconds("2026-10-22T06:25:49Z"), Some(1_792_650_349));
        assert_eq!(seconds("2026-10-22T06:25:49.123Z"), Some(1_792_650_349));
        assert_eq!(seconds("2026-10-22T07:55:49+01:30"), Some(1_792_650_349));
        assert_eq!(seconds("2026-10-21T22:25:49-0800"), Some(1_792_650_349));
        assert_eq!(seconds("2024-02-29T00:00:00Z"), Some(1_709_164_800));
        for other in [
            "yesterday",
            "2026-02-30T00:00:00Z",
            "2026-13-01T00:00:00Z",
            "2026-10-22T06:25:49",
            "2026-10-22T24:25:49Z",
            "0000-00-00T00:00:00Z",
            "1969-12-31T23:59:59.5Z",
            "1970-01-01T00:59:59+01:00",
        ] {
            assert_eq!(seconds(other), None, "{other}");
        }
    }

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
            UtcTime::from_unix_seconds(951_825_600).file_name_stamp(),
            "2000-02-29T12-00-00Z"
        );
    }

    #[test]
    fn a_moment_past_the_calendars_last_year_reads_as_its_last() {
        for seconds in [400_000_000_000, u64::MAX] {
            let text = UtcTime::from_unix_seconds(seconds).iso_8601();
            assert!(text.starts_with("9999-12-"), "{text}");
        }
    }
}
