//! The desktop where GPUI does not reach it, each system's way behind one function.

use std::path::Path;
use std::process::Command;
use std::sync::LazyLock;
use std::time::Duration;

use gpui::{App, Task};

use crate::words::t;

mod about_panel;
mod banners;
#[cfg(any(target_os = "linux", test))]
mod browser;
pub(crate) mod command_line_tool;
pub(crate) mod copied_images;
#[cfg(any(target_os = "linux", test))]
mod desktop_entry;
mod dock_badge;
#[cfg(target_os = "macos")]
mod help_menu;
mod modifier_side;
mod native_window;
mod notification_permission;
mod pasteable_types;
mod raised_alert;
#[cfg(target_os = "macos")]
mod secure_event_input;
mod secure_keyboard;
pub(crate) mod selection_clipboard;
#[cfg(target_os = "linux")]
mod settings_portal;
#[cfg(target_os = "macos")]
mod signpost;
#[cfg(target_os = "macos")]
mod standard_about_panel;
#[cfg(target_os = "macos")]
mod system_quit;
mod text_editor;
mod title_bar_double_click;
#[cfg(target_os = "macos")]
mod unheard_input;
#[cfg(target_os = "macos")]
pub(crate) mod web_page;

pub(crate) use about_panel::show_about_panel;
pub(crate) use banners::{Banner, dismiss_banner, init_banners, show_banner};
#[cfg(any(target_os = "linux", test))]
pub(crate) use browser::open_in_browser;
#[cfg(test)]
pub(crate) use browser::{browser_opens_for_test, refuse_browser_for_test};
pub(crate) use dock_badge::show_badge;
#[cfg(target_os = "macos")]
pub(crate) use help_menu::name_help_menu;
pub(crate) use modifier_side::{KeySide, moved_modifier_side};
pub(crate) use native_window::{is_minimized, place_window};
#[cfg(test)]
pub(crate) use native_window::{minimize_for_test, places_asked_for_test};
pub(crate) use notification_permission::{SystemPermissionDesk, notification_settings_location};
pub(crate) use pasteable_types::has_something_to_paste;
pub(crate) use raised_alert::{dismiss_alert, redden_alert};
pub(crate) use secure_keyboard::SecureKeyboard;
#[cfg(target_os = "macos")]
pub(crate) use system_quit::take_system_quits;
pub(crate) use text_editor::open_in_text_editor;
#[cfg(test)]
pub(crate) use text_editor::text_editor_opens_for_test;
#[cfg(test)]
pub(crate) use title_bar_double_click::count_title_bar_double_clicks_for_test;
pub(crate) use title_bar_double_click::title_bar_double_clicked;
#[cfg(target_os = "macos")]
pub(crate) use unheard_input::hear_unheard_input;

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

static DECIMAL_SEPARATOR: LazyLock<String> = LazyLock::new(read_decimal_separator);

pub(crate) fn decimal_separator() -> &'static str {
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
        let locale = sys_locale::get_locale().unwrap_or_default();
        decimal_separator_of_locale(&locale).to_owned()
    }
}

/// A point where the locale groups by a comma or an apostrophe, else a comma.
#[cfg(any(not(target_os = "macos"), test))]
fn decimal_separator_of_locale(locale: &str) -> &'static str {
    match separator_of_locale(locale) {
        "," | "\u{2019}" => ".",
        _ => ",",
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

/// On the profiler's timeline, where the system has one: Instruments on macOS.
pub(crate) fn signpost(name: &str) {
    #[cfg(target_os = "macos")]
    signpost::mark_point_of_interest(name);
    #[cfg(not(target_os = "macos"))]
    let _ = name;
}

/// How long after a click another makes it a double one, which macOS lets the
/// user choose. Linux has no setting every desktop shares.
pub(crate) fn double_click_interval() -> Option<Duration> {
    #[cfg(target_os = "macos")]
    {
        Duration::try_from_secs_f64(objc2_app_kit::NSEvent::doubleClickInterval()).ok()
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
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

/// Opens `target` in the application of `bundle_identifier`, answering with the
/// system's words where it cannot. A test only records it.
pub(crate) fn open_in_application(
    bundle_identifier: &'static str,
    target: &Path,
    cx: &mut App,
) -> Task<Result<(), String>> {
    #[cfg(test)]
    {
        cx.default_global::<ApplicationOpens>()
            .0
            .push((bundle_identifier, target.to_path_buf()));
        Task::ready(Ok(()))
    }
    #[cfg(not(test))]
    {
        let mut command = open_in_application_command(bundle_identifier, target);
        cx.background_executor()
            .spawn(async move { run_opener(&mut command).map(drop) })
    }
}

/// What a command that ends once it has handed a file over printed, else why
/// it failed in its own words. Blocking.
#[cfg(not(test))]
fn run_opener(command: &mut Command) -> Result<String, String> {
    let output = command.output().map_err(|error| error.to_string())?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    let said = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    Err(if said.is_empty() {
        how_it_ended(output.status.code())
    } else {
        said
    })
}

/// `open` hands the file over and ends at once. Linux never finds an editor by
/// its bundle id, so it runs the editor's own command instead.
fn open_in_application_command(bundle_identifier: &str, target: &Path) -> Command {
    let mut open = Command::new("/usr/bin/open");
    open.args(["-b", bundle_identifier]).arg(target);
    open
}

/// `None` is a program a signal ended.
pub(crate) fn how_it_ended(code: Option<i32>) -> String {
    match code {
        Some(code) => t!("error-exit-status", status = code),
        None => t!("error-ended-by-signal"),
    }
}

#[cfg(test)]
#[derive(Default)]
struct ApplicationOpens(Vec<(&'static str, std::path::PathBuf)>);

#[cfg(test)]
impl gpui::Global for ApplicationOpens {}

#[cfg(test)]
pub(crate) fn application_opens_for_test(cx: &App) -> Vec<(&'static str, std::path::PathBuf)> {
    cx.try_global::<ApplicationOpens>()
        .map(|opens| opens.0.clone())
        .unwrap_or_default()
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

/// Ends the app. A test only counts it.
pub(crate) fn quit(cx: &mut App) {
    #[cfg(test)]
    {
        cx.default_global::<Quits>().0 += 1;
    }
    #[cfg(all(target_os = "macos", not(test)))]
    if system_quit::allow() {
        return;
    }
    #[cfg(not(test))]
    cx.quit();
}

/// The answer to a quit the system asked for, such as a log out, which this calls off.
pub(crate) fn keep_running() {
    #[cfg(all(target_os = "macos", not(test)))]
    system_quit::refuse();
}

#[cfg(test)]
#[derive(Default)]
struct Quits(usize);

#[cfg(test)]
impl gpui::Global for Quits {}

#[cfg(test)]
pub(crate) fn quits_for_test(cx: &App) -> usize {
    cx.try_global::<Quits>().map_or(0, |quits| quits.0)
}

/// The system's alert sound. A test only counts it. Deferred, as a click asks
/// for it while its own window is being updated.
pub(crate) fn beep(cx: &mut App) {
    #[cfg(test)]
    {
        cx.default_global::<Beeps>().0 += 1;
    }
    #[cfg(not(test))]
    cx.defer(|cx| {
        if let Some(window) = cx.active_window() {
            let _closed = window.update(cx, |_, window, _| window.play_system_bell());
        }
    });
}

#[cfg(test)]
#[derive(Default)]
struct Beeps(usize);

#[cfg(test)]
impl gpui::Global for Beeps {}

#[cfg(test)]
pub(crate) fn beeps_for_test(cx: &App) -> usize {
    cx.try_global::<Beeps>().map_or(0, |beeps| beeps.0)
}

/// Hands a file or folder to the app the desktop opens it with. A test only
/// records it.
pub(crate) fn open_in_default_application(target: &Path, cx: &mut App) {
    #[cfg(test)]
    cx.default_global::<DefaultApplicationOpens>()
        .0
        .push(target.to_path_buf());
    #[cfg(not(test))]
    cx.open_with_system(target);
}

#[cfg(test)]
#[derive(Default)]
struct DefaultApplicationOpens(Vec<std::path::PathBuf>);

#[cfg(test)]
impl gpui::Global for DefaultApplicationOpens {}

#[cfg(test)]
pub(crate) fn default_application_opens_for_test(cx: &App) -> Vec<std::path::PathBuf> {
    cx.try_global::<DefaultApplicationOpens>()
        .map(|opens| opens.0.clone())
        .unwrap_or_default()
}

/// Hands `url` to the app the desktop opens it with, saying whether one took
/// it. A test only records it.
#[cfg(test)]
pub(crate) fn open_url(url: &str, cx: &mut App) -> bool {
    cx.default_global::<OpenedUrls>().0.push(url.to_owned());
    !url.contains(REFUSED_HOST_FOR_TEST)
}

#[cfg(test)]
pub(crate) const REFUSED_HOST_FOR_TEST: &str = "refused.invalid";

// GPUI's own drops NSWorkspace's answer.
#[cfg(all(target_os = "macos", not(test)))]
pub(crate) fn open_url(url: &str, _: &mut App) -> bool {
    objc2_foundation::NSURL::URLWithString(&objc2_foundation::NSString::from_str(url))
        .is_some_and(|url| objc2_app_kit::NSWorkspace::sharedWorkspace().openURL(&url))
}

/// GPUI logs a portal's refusal and answers nothing, so every link counts as taken.
#[cfg(all(target_os = "linux", not(test)))]
pub(crate) fn open_url(url: &str, cx: &mut App) -> bool {
    cx.open_url(url);
    true
}

#[cfg(test)]
#[derive(Default)]
struct OpenedUrls(Vec<String>);

#[cfg(test)]
impl gpui::Global for OpenedUrls {}

#[cfg(test)]
pub(crate) fn opened_urls_for_test(cx: &App) -> Vec<String> {
    cx.try_global::<OpenedUrls>()
        .map(|opened| opened.0.clone())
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
    fn an_application_is_named_by_its_bundle_id_and_its_target_is_one_argument() {
        let command = open_in_application_command("dev.zed.Zed", Path::new("/a b/$x"));
        let arguments: Vec<_> = command.get_args().collect();
        assert_eq!(command.get_program(), "/usr/bin/open");
        assert_eq!(arguments, ["-b", "dev.zed.Zed", "/a b/$x"]);
    }

    #[test]
    fn only_a_mac_says_how_fast_a_double_click_is() {
        let interval = double_click_interval();
        assert_eq!(interval.is_some(), cfg!(target_os = "macos"));
        assert_ne!(interval, Some(Duration::ZERO));
    }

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

    #[test]
    fn a_fraction_takes_a_comma_where_thousands_do_not() {
        for (locale, separator) in [
            ("en_US.UTF-8", "."),
            ("de_CH.UTF-8", "."),
            ("de_DE.UTF-8", ","),
            ("fr-FR", ","),
        ] {
            assert_eq!(decimal_separator_of_locale(locale), separator, "{locale}");
        }
    }
}
