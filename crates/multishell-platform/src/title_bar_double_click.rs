//! What a double click on a title bar does, as the desktop's own setting says:
//! zoom the window, minimize it, or nothing.

use std::rc::Rc;

use gpui::{App, Global, Window};

use crate::Logger;

type WindowAction = Rc<dyn Fn(&mut Window, Logger, &mut App)>;

/// Held as a global so that a test puts its own in place: the desktop's reads
/// the user's setting and moves a real window.
struct TitleBarDoubleClick(WindowAction);

impl Default for TitleBarDoubleClick {
    fn default() -> TitleBarDoubleClick {
        TitleBarDoubleClick(Rc::new(follow_desktop_setting))
    }
}

impl Global for TitleBarDoubleClick {}

pub fn title_bar_double_clicked(window: &mut Window, log: Logger, cx: &mut App) {
    let action = cx.default_global::<TitleBarDoubleClick>().0.clone();
    action(window, log, cx);
}

/// GPUI reads `AppleActionOnDoubleClick` at each call and keeps to what the
/// window allows.
#[cfg(target_os = "macos")]
fn follow_desktop_setting(window: &mut Window, _: Logger, _: &mut App) {
    window.titlebar_double_click();
}

/// GPUI's own call does nothing on Linux. The portal is asked off the main
/// thread, as a bus call can wait.
#[cfg(target_os = "linux")]
fn follow_desktop_setting(window: &mut Window, log: Logger, cx: &mut App) {
    use gpui::AppContext as _;

    let read = cx.background_spawn(super::settings_portal::title_bar_double_click(log));
    window
        .spawn(cx, async move |cx| {
            let action = LinuxAction::from_setting(read.await.as_deref());
            let _closed = cx.update(|window, _| match action {
                LinuxAction::Maximize if window.is_resizable() => window.zoom_window(),
                LinuxAction::Minimize if window.is_minimizable() => window.minimize_window(),
                _ => {}
            });
        })
        .detach();
}

#[cfg(any(target_os = "linux", test))]
#[derive(Clone, Copy, Debug, PartialEq)]
enum LinuxAction {
    Maximize,
    Minimize,
    Nothing,
}

#[cfg(any(target_os = "linux", test))]
impl LinuxAction {
    /// GNOME's `action-double-click-titlebar`. A choice GPUI cannot carry out
    /// does nothing, and a desktop without the key maximizes.
    fn from_setting(setting: Option<&str>) -> LinuxAction {
        match setting {
            Some("minimize") => LinuxAction::Minimize,
            Some("none" | "lower" | "menu" | "toggle-shade") => LinuxAction::Nothing,
            _ => LinuxAction::Maximize,
        }
    }
}

/// Counts the double clicks that reach a title bar, in place of acting on them.
#[cfg(feature = "test-support")]
pub fn count_title_bar_double_clicks_for_test(cx: &mut App) -> Rc<std::cell::Cell<usize>> {
    let count = Rc::new(std::cell::Cell::new(0));
    let counted = count.clone();
    cx.set_global(TitleBarDoubleClick(Rc::new(move |_, _, _| {
        counted.set(counted.get() + 1);
    })));
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gnomes_setting_minimizes_or_does_nothing_and_maximizes_where_it_says_so_or_is_unset() {
        let action = |setting| LinuxAction::from_setting(Some(setting));
        assert_eq!(action("minimize"), LinuxAction::Minimize);
        for none_or_beyond_gpui in ["none", "lower", "menu", "toggle-shade"] {
            assert_eq!(action(none_or_beyond_gpui), LinuxAction::Nothing);
        }
        assert_eq!(action("toggle-maximize"), LinuxAction::Maximize);
        assert_eq!(action("toggle-maximize-vertically"), LinuxAction::Maximize);
        assert_eq!(LinuxAction::from_setting(None), LinuxAction::Maximize);
    }
}
