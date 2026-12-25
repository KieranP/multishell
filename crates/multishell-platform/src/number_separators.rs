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
