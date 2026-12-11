//! What the system says that GPUI does not ask it: the user's number grouping,
//! whether they turned motion down, and what its file browser is called.

use std::sync::LazyLock;

use gpui::App;

use crate::words::t;

/// Read once a run: a badge asks on every draw.
static GROUPING_SEPARATOR: LazyLock<String> = LazyLock::new(read_grouping_separator);

/// Swift grouped by the locale's own rules; this takes its separator.
pub(crate) fn grouping_separator() -> String {
    GROUPING_SEPARATOR.clone()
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
        let locale = sys_locale::get_locale().unwrap_or_default();
        separator_of_locale(&locale).to_owned()
    }
}

/// CLDR's separator for the languages that do not use a comma. A table,
/// as Linux offers no safe call that returns the locale's own.
#[cfg(any(not(target_os = "macos"), test))]
fn separator_of_locale(locale: &str) -> &'static str {
    let tag = locale
        .split(['.', '@'])
        .next()
        .unwrap_or_default()
        .replace('_', "-");
    let language = tag.split('-').next().unwrap_or_default();
    match (language, tag.as_str()) {
        ("de", "de-CH") => "\u{2019}",
        ("pt", "pt-PT") => "\u{00A0}",
        ("de" | "es" | "it" | "nl" | "da" | "tr" | "pt" | "id" | "el", _) => ".",
        ("fr", _) => "\u{202F}",
        ("ru" | "uk" | "pl" | "cs" | "sk" | "fi" | "sv" | "nb" | "no" | "hu" | "bg", _) => {
            "\u{00A0}"
        }
        _ => ",",
    }
}

/// Reveal's menu label, named for the system's file browser.
pub(crate) fn reveal_in_file_browser_label() -> String {
    if cfg!(target_os = "macos") {
        t!("action-reveal-in-finder")
    } else {
        t!("action-reveal-in-file-manager")
    }
}

/// GPUI holds the flag and stills timed motion by it, but never reads the
/// system's; read at launch and as the window comes forward.
pub(crate) fn follow_reduce_motion(cx: &mut App) {
    cx.set_reduce_motion(reduces_motion());
}

#[cfg(target_os = "macos")]
fn reduces_motion() -> bool {
    objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

/// The desktop portal's `reduced-motion` setting needs a D-Bus client, which
/// this build does not link.
#[cfg(not(target_os = "macos"))]
fn reduces_motion() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_locale_groups_with_its_own_separator_and_english_with_a_comma() {
        assert_eq!(separator_of_locale("de_DE.UTF-8"), ".");
        assert_eq!(separator_of_locale("de_CH.UTF-8"), "\u{2019}");
        assert_eq!(separator_of_locale("fr-FR"), "\u{202F}");
        assert_eq!(separator_of_locale("sv-SE"), "\u{00A0}");
        assert_eq!(separator_of_locale("en-GB"), ",");
        assert_eq!(separator_of_locale(""), ",");
    }
}
