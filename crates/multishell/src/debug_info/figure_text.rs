//! Debug Info's figures in words. Only memory follows the region, as in Swift.

use std::time::Duration;

use crate::platform::{decimal_separator, grouping_separator};
use crate::words::t;

const MEMORY_UNITS: [&str; 5] = ["KB", "MB", "GB", "TB", "PB"];
const BYTES_PER_UNIT_STEP: f64 = 1024.0;

/// What stands where there is nothing to measure, or the system will not say.
pub(super) fn no_value() -> String {
    t!("debug-no-value")
}

/// Two places always, so a figure keeps its width as it changes, and never four
/// whole digits, which overflow the tables' columns.
pub(super) fn memory(bytes: u64) -> String {
    memory_written(bytes, decimal_separator())
}

fn memory_written(bytes: u64, decimal_separator: &str) -> String {
    let mut figure = bytes as f64;
    let mut unit = None;
    for next in MEMORY_UNITS {
        if (figure * 100.0).round() < 100_000.0 {
            break;
        }
        figure /= BYTES_PER_UNIT_STEP;
        unit = Some(next);
    }
    match unit {
        Some(unit) => format!("{figure:.2} {unit}").replacen('.', decimal_separator, 1),
        None if bytes == 0 => t!("debug-no-memory"),
        None => t!("debug-bytes", count = bytes),
    }
}

/// For the sidebar, whose narrowest has no room for a table's two places: none in
/// KB, one in MB and two from there, ending zeros dropped, as macOS writes it.
pub(super) fn compact_memory(bytes: u64) -> String {
    compact_memory_written(bytes, decimal_separator(), &grouping_separator())
}

fn compact_memory_written(bytes: u64, decimal_separator: &str, grouping: &str) -> String {
    if bytes < BYTES_PER_UNIT_STEP as u64 {
        return match bytes {
            0 => t!("debug-no-memory"),
            1_000.. => t!(
                "debug-many-bytes",
                count = grouped_thousands(&bytes.to_string(), grouping)
            ),
            _ => t!("debug-bytes", count = bytes),
        };
    }
    let mut figure = bytes as f64 / BYTES_PER_UNIT_STEP;
    let mut unit = 0;
    while figure >= BYTES_PER_UNIT_STEP && unit + 1 < MEMORY_UNITS.len() {
        figure /= BYTES_PER_UNIT_STEP;
        unit += 1;
    }
    let places = unit.min(2);
    let shift = 10_f64.powi(places as i32);
    let rounded = (figure * shift).round() / shift;
    let written = format!("{rounded:.places$}");
    let (whole, fraction) = written.split_once('.').unwrap_or((&written, ""));
    let whole = grouped_thousands(whole, grouping);
    let name = MEMORY_UNITS[unit];
    match fraction.trim_end_matches('0') {
        "" => format!("{whole} {name}"),
        fraction => format!("{whole}{decimal_separator}{fraction} {name}"),
    }
}

/// At most four digits, as the next unit takes over from there.
fn grouped_thousands(digits: &str, grouping: &str) -> String {
    match digits.len().checked_sub(3) {
        Some(split) if split > 0 => {
            let (thousands, rest) = digits.split_at(split);
            format!("{thousands}{grouping}{rest}")
        }
        _ => digits.to_owned(),
    }
}

pub(super) fn frames_per_second(frames: f64) -> String {
    t!("debug-frames-per-second", frames = whole_number(frames))
}

pub(super) fn percent(percent: f64) -> String {
    t!("debug-percent", figure = whole_number(percent))
}

/// Tenths only where a rate over several seconds comes to a fraction.
pub(super) fn per_second(rate: f64) -> String {
    let figure = if rate == rate.round() {
        whole_number(rate)
    } else {
        format!("{rate:.1}")
    };
    t!("debug-per-second", figure = figure)
}

pub(super) fn bytes_per_second(rate: f64) -> String {
    t!(
        "debug-per-second",
        figure = memory(rate.max(0.0).round() as u64)
    )
}

/// Milliseconds under a second, seconds to one place from one.
pub(super) fn duration(duration: Duration) -> String {
    let seconds = duration.as_secs_f64();
    if seconds < 1.0 {
        t!(
            "debug-milliseconds",
            figure = whole_number(seconds * 1000.0)
        )
    } else {
        t!("debug-seconds", figure = format!("{seconds:.1}"))
    }
}

fn whole_number(figure: f64) -> String {
    format!("{:.0}", figure.round())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn english(bytes: u64) -> String {
        memory_written(bytes, ".")
    }

    #[test]
    fn a_duration_reads_in_milliseconds_under_a_second_and_tenths_of_one_from_there() {
        assert_eq!(duration(Duration::from_millis(148)), "148 ms");
        assert_eq!(duration(Duration::from_millis(3_140)), "3.1 s");
    }

    #[test]
    fn compact_memory_reads_as_macos_writes_it() {
        let gigabytes = |count: f64| (count * 1_073_741_824.0) as u64;
        let megabytes = |count: f64| (count * 1_048_576.0) as u64;
        for (bytes, written) in [
            (0, "Zero KB"),
            (1, "1 byte"),
            (512, "512 bytes"),
            (1_023, "1,023 bytes"),
            (1_400, "1 KB"),
            (1_536, "2 KB"),
            (1_024_000, "1,000 KB"),
            (megabytes(1.0), "1 MB"),
            (megabytes(267.8), "267.8 MB"),
            (megabytes(999.96), "1,000 MB"),
            (gigabytes(1.5), "1.5 GB"),
            (15_919_296_283, "14.83 GB"),
            (1_357_209_665_536, "1.23 TB"),
        ] {
            assert_eq!(compact_memory_written(bytes, ".", ","), written);
        }
        assert_eq!(
            compact_memory_written(megabytes(1_001.5), ",", "."),
            "1.001,5 MB"
        );
    }

    #[test]
    fn a_rate_shows_tenths_only_where_it_comes_to_a_fraction() {
        assert_eq!(per_second(4.0), "4/s");
        assert_eq!(per_second(2.4), "2.4/s");
    }

    #[test]
    fn memory_from_a_thousand_bytes_up_shows_two_decimal_places() {
        assert_eq!(english(1_536), "1.50 KB");
        assert_eq!(english(15 << 20), "15.00 MB");
        assert_eq!(english((267.8 * 1_048_576.0) as u64), "267.80 MB");
        assert_eq!(english((1.9 * 1_073_741_824.0) as u64), "1.90 GB");
        assert_eq!(english(5 << 40), "5.00 TB");
    }

    #[test]
    fn memory_moves_up_a_unit_at_a_thousand_so_no_figure_needs_four_whole_digits() {
        assert_eq!(english(1_000), "0.98 KB");
        assert_eq!(english(999 << 20), "999.00 MB");
        assert_eq!(english(1_000 << 20), "0.98 GB");
        assert_eq!(english((1_000 << 20) - 1), "0.98 GB");
    }

    #[test]
    fn memory_under_a_thousand_bytes_stays_in_whole_bytes() {
        assert_eq!(english(0), "Zero KB");
        assert_eq!(english(1), "1 byte");
        assert_eq!(english(500), "500 bytes");
    }

    #[test]
    fn memory_writes_its_fraction_the_regions_way() {
        assert_eq!(memory_written(1_536, ","), "1,50 KB");
    }

    #[test]
    fn frames_and_percentages_are_whole_numbers() {
        assert_eq!(frames_per_second(59.6), "60 fps");
        assert_eq!(percent(33.4), "33%");
    }
}
