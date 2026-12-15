//! The desktop where GPUI does not reach it: number grouping, Reduce Motion, the
//! file browser, the Dock badge, Linux's selection clipboard, the
//! command line tool's link and the applications installed.

use std::path::Path;
use std::sync::LazyLock;

use gpui::App;

use crate::words::t;

pub(crate) mod command_line_tool;
mod dock_badge;
pub(crate) mod selection_clipboard;
#[cfg(target_os = "linux")]
mod settings_portal;

pub(crate) use dock_badge::show_badge;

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

/// Whether Launch Services knows an application of `bundle_identifier`.
/// A lookup only, which starts nothing.
#[cfg(target_os = "macos")]
pub(crate) fn has_application(bundle_identifier: &str) -> bool {
    objc2_app_kit::NSWorkspace::sharedWorkspace()
        .URLForApplicationWithBundleIdentifier(&objc2_foundation::NSString::from_str(
            bundle_identifier,
        ))
        .is_some()
}

/// Linux has no bundle ids, so an editor there is found by its command alone.
#[cfg(not(target_os = "macos"))]
pub(crate) fn has_application(_bundle_identifier: &str) -> bool {
    false
}

/// Reveal's menu label, named for the system's file browser.
pub(crate) fn reveal_in_file_browser_label() -> String {
    if cfg!(target_os = "macos") {
        t!("action-reveal-in-finder")
    } else {
        t!("action-reveal-in-file-manager")
    }
}

/// Shows `path` selected in Finder, or in Linux's file manager. A test only
/// records it, as GPUI's test platform panics on a reveal.
pub(crate) fn reveal_in_file_browser(path: &Path, cx: &mut App) {
    #[cfg(test)]
    cx.default_global::<RevealedPaths>()
        .0
        .push(path.to_path_buf());
    #[cfg(not(test))]
    cx.reveal_path(path);
}

#[cfg(test)]
#[derive(Default)]
struct RevealedPaths(Vec<std::path::PathBuf>);

#[cfg(test)]
impl gpui::Global for RevealedPaths {}

#[cfg(test)]
pub(crate) fn revealed_paths_for_test(cx: &App) -> Vec<std::path::PathBuf> {
    cx.try_global::<RevealedPaths>()
        .map(|revealed| revealed.0.clone())
        .unwrap_or_default()
}

/// GPUI holds the flag and stills timed motion by it, but never reads the
/// system's; read at launch and as the window comes forward.
#[cfg(target_os = "macos")]
pub(crate) fn follow_reduce_motion(cx: &mut App) {
    let reduces =
        objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion();
    cx.set_reduce_motion(reduces);
}

/// Asked of the settings portal off the main thread, as a bus call can wait.
#[cfg(target_os = "linux")]
pub(crate) fn follow_reduce_motion(cx: &mut App) {
    use gpui::AppContext as _;

    let read = cx.background_spawn(settings_portal::reduces_motion());
    cx.spawn(async move |cx| {
        if let Some(reduces) = read.await {
            cx.update(|cx| cx.set_reduce_motion(reduces));
        }
    })
    .detach();
}

/// The portal's `reduced-motion` where the desktop sets it; else GNOME's
/// animations switch, which older portals offer alone.
#[cfg(any(target_os = "linux", test))]
fn reduces_motion_from(reduced_motion: Option<u32>, enables_animations: Option<bool>) -> bool {
    const REDUCED: u32 = 1;
    match reduced_motion {
        Some(preference) => preference == REDUCED,
        None => enables_animations == Some(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_portals_reduced_motion_wins_and_gnomes_switch_answers_without_it() {
        assert!(reduces_motion_from(Some(1), Some(true)));
        assert!(!reduces_motion_from(Some(0), Some(false)));
        assert!(reduces_motion_from(None, Some(false)));
        assert!(!reduces_motion_from(None, Some(true)));
        assert!(!reduces_motion_from(None, None));
    }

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
