//! The system's Reduce Motion, which GPUI is told of.

use gpui::App;

use crate::Logger;

/// GPUI holds the flag and stills timed motion by it, but never reads the
/// system's; read at launch and as the window comes forward.
#[cfg(target_os = "macos")]
pub fn refresh_reduce_motion(_: Logger, cx: &mut App) {
    let reduces =
        objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion();
    cx.set_reduce_motion(reduces);
}

/// Asked of the settings portal off the main thread, as a bus call can wait.
#[cfg(target_os = "linux")]
pub fn refresh_reduce_motion(log: Logger, cx: &mut App) {
    use gpui::AppContext as _;

    let read = cx.background_spawn(crate::settings_portal::reduces_motion(log));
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
pub(super) fn reduces_motion_from(
    reduced_motion: Option<u32>,
    enables_animations: Option<bool>,
) -> bool {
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
}
