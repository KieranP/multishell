//! How the user's locale writes a number's thousands and its fraction.

use std::sync::LazyLock;

#[cfg(not(target_os = "macos"))]
use crate::locale_conventions::{locale_of_numbers, separators_of};

/// Read once a run: a badge asks on every draw.
static GROUPING_SEPARATOR: LazyLock<String> = LazyLock::new(read_grouping_separator);

/// The locale's separator alone, not its rules for where a group ends.
pub fn grouping_separator() -> &'static str {
    &GROUPING_SEPARATOR
}

/// `1,234,567` from a whole number's digits, a `separator` before each three from the end.
pub fn grouped_thousands(digits: &str, separator: &str) -> String {
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push_str(separator);
        }
        grouped.push(digit);
    }
    grouped
}

fn read_grouping_separator() -> String {
    #[cfg(target_os = "macos")]
    {
        objc2_foundation::NSLocale::autoupdatingCurrentLocale()
            .groupingSeparator()
            .to_string()
    }
    #[cfg(not(target_os = "macos"))]
    {
        separators_of(&locale_of_numbers()).0.to_owned()
    }
}

static DECIMAL_SEPARATOR: LazyLock<String> = LazyLock::new(read_decimal_separator);

pub fn decimal_separator() -> &'static str {
    &DECIMAL_SEPARATOR
}

fn read_decimal_separator() -> String {
    #[cfg(target_os = "macos")]
    {
        objc2_foundation::NSLocale::autoupdatingCurrentLocale()
            .decimalSeparator()
            .to_string()
    }
    #[cfg(not(target_os = "macos"))]
    {
        separators_of(&locale_of_numbers()).1.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_three_digits_from_the_end_are_a_group_and_three_or_fewer_stand_alone() {
        for (digits, grouped) in [
            ("7", "7"),
            ("999", "999"),
            ("1000", "1,000"),
            ("16621", "16,621"),
            ("123456", "123,456"),
            ("1234567", "1,234,567"),
        ] {
            assert_eq!(grouped_thousands(digits, ","), grouped);
        }
        let narrow_space = "\u{202F}";
        assert_eq!(
            grouped_thousands("1234567", narrow_space),
            "1\u{202F}234\u{202F}567"
        );
    }
}
