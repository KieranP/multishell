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

    /// `2026-10-27T01:05:00Z`, or with a fraction or an offset from UTC; `None`
    /// for text of another shape or a date no calendar has.
    pub fn parse_iso_8601(text: &str) -> Option<UtcTime> {
        let (date, time) = text.split_once('T')?;
        let offset_start = time.find(['Z', '+', '-'])?;
        let (clock, offset) = time.split_at(offset_start);
        let clock = match clock.split_once('.') {
            Some((clock, fraction)) if is_digits(fraction) => clock,
            Some(_) => return None,
            None => clock,
        };
        let local = UtcTime::of_date_and_clock(date, clock)?.unix_seconds();
        let utc = match offset.strip_prefix('-') {
            Some(behind) => local.checked_add(offset_seconds(behind)?)?,
            None => match offset.strip_prefix('+') {
                Some(ahead) => local.checked_sub(offset_seconds(ahead)?)?,
                None if offset == "Z" => local,
                None => return None,
            },
        };
        Some(UtcTime::from_unix_seconds(utc))
    }

    /// `2026-10-27` and `01:05:00`, or a clock without its seconds.
    pub fn of_date_and_clock(date: &str, clock: &str) -> Option<UtcTime> {
        let [year, month, day] = numbers_in(date, '-')?;
        let [hour, minute, second] = match clock.matches(':').count() {
            1 => numbers_in(&format!("{clock}:00"), ':')?,
            _ => numbers_in(clock, ':')?,
        };
        let moment = UtcTime {
            year,
            month,
            day,
            hour,
            minute,
            second,
        };
        let is_readable = (1970..10_000).contains(&year)
            && (1..=12).contains(&month)
            && UtcTime::from_unix_seconds(moment.unix_seconds()) == moment;
        is_readable.then_some(moment)
    }

    /// Seconds since 1970 for a date from then on, as the rest of this type reads.
    pub fn unix_seconds(self) -> u64 {
        let days = days_before(self.year, self.month, self.day);
        days * SECONDS_PER_DAY + self.hour * 3600 + self.minute * 60 + self.second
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

fn is_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|it| it.is_ascii_digit())
}

fn numbers_in(text: &str, separator: char) -> Option<[u64; 3]> {
    let mut parts = text
        .split(separator)
        .map(|part| is_digits(part).then(|| part.parse::<u64>().ok()).flatten());
    let numbers = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(numbers)
}

/// `05:30` or `0530`.
fn offset_seconds(offset: &str) -> Option<u64> {
    let (hours, minutes) = offset
        .split_once(':')
        .or_else(|| offset.split_at_checked(2))?;
    let is_written = hours.len() == 2 && minutes.len() == 2;
    if !is_written || !is_digits(hours) || !is_digits(minutes) {
        return None;
    }
    Some(hours.parse::<u64>().ok()? * 3600 + minutes.parse::<u64>().ok()? * 60)
}

/// Days from 1970-01-01 to a Gregorian date, by Howard Hinnant's
/// `days_from_civil`.
fn days_before(year: u64, month: u64, day: u64) -> u64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year / 400;
    let year_of_era = year % 400;
    let month_index = (month + 9) % 12;
    let day_of_year = (153 * month_index + 2) / 5 + day.saturating_sub(1);
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    (era * 146_097 + day_of_era).saturating_sub(719_468)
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
            UtcTime::from_unix_seconds(951_825_600).iso_8601_with_time_separator('-'),
            "2000-02-29T12-00-00Z"
        );
    }
}
