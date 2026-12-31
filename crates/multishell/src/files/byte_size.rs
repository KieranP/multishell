//! A file's size in words.

use multishell_platform::decimal_separator;

use crate::words::t;

/// A size as the Finder gives it, in thousands: whole kilobytes, then a place
/// more for megabytes and two for what is larger, no zero ending one.
pub(super) fn byte_size(bytes: u64) -> String {
    byte_size_written(bytes, decimal_separator())
}

fn byte_size_written(bytes: u64, decimal_separator: &str) -> String {
    let written = |size: f64| size.to_string().replacen('.', decimal_separator, 1);
    if bytes == 0 {
        return t!("file-size-zero");
    }
    if bytes < 1000 {
        return t!("file-size-bytes", count = bytes);
    }
    if let Some(size) = rounded_size(bytes, 1_000, 1) {
        return t!("file-size-kilobytes", size = written(size));
    }
    if let Some(size) = rounded_size(bytes, 1_000_000, 10) {
        return t!("file-size-megabytes", size = written(size));
    }
    if let Some(size) = rounded_size(bytes, 1_000_000_000, 100) {
        return t!("file-size-gigabytes", size = written(size));
    }
    let terabytes = (bytes as f64 / 1e10).round() / 100.0;
    t!("file-size-terabytes", size = written(terabytes))
}

/// `bytes` in `unit`s to the nearest of `parts` of one; `None` where that comes
/// to a thousand, the next unit's size.
fn rounded_size(bytes: u64, unit: u64, parts: u64) -> Option<f64> {
    let part = unit / parts;
    let rounded = (bytes + part / 2) / part;
    (rounded < 1000 * parts).then_some(rounded as f64 / parts as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_size_reads_as_the_finder_gives_it() {
        let cases = [
            (0, "Zero KB"),
            (1, "1 byte"),
            (512, "512 bytes"),
            (1_499, "1 KB"),
            (1_500, "2 KB"),
            (12_300, "12 KB"),
            (999_500, "1 MB"),
            (1_050_000, "1.1 MB"),
            (1_400_000, "1.4 MB"),
            (12_300_000, "12.3 MB"),
            (99_950_000, "100 MB"),
            (999_950_000, "1 GB"),
            (1_234_567_890, "1.23 GB"),
            (1_500_000_000_000, "1.5 TB"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(byte_size_written(bytes, "."), expected);
        }
    }

    #[test]
    fn a_size_has_the_regions_decimal_mark() {
        let cases = [
            (12_300, "12 KB"),
            (1_500_000, "1,5 MB"),
            (1_234_567_890, "1,23 GB"),
            (1_500_000_000_000, "1,5 TB"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(byte_size_written(bytes, ","), expected);
        }
    }
}
