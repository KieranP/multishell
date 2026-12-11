//! The count on the app's Dock icon, or on Linux its launcher entry's, which
//! docks such as Dash to Dock, Plasma's task manager and Plank draw.

use gpui::App;

/// No count clears the badge.
#[cfg(target_os = "macos")]
pub(crate) fn show_badge(count: usize, _cx: &mut App) {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSApplication;
    use objc2_foundation::NSString;

    // GPUI calls back on the main thread; anywhere else there is no badge to set.
    let Some(main_thread) = MainThreadMarker::new() else {
        return;
    };
    let label = (count > 0).then(|| NSString::from_str(&count.to_string()));
    NSApplication::sharedApplication(main_thread)
        .dockTile()
        .setBadgeLabel(label.as_deref());
}

/// A dock forgets an entry once the connection that set it closes, so one
/// connection lives for the run and is sent only the latest count.
#[cfg(target_os = "linux")]
pub(crate) fn show_badge(count: usize, cx: &mut App) {
    use gpui::AppContext as _;
    use tokio::sync::watch;

    struct LauncherEntry(watch::Sender<usize>);
    impl gpui::Global for LauncherEntry {}

    if let Some(entry) = cx.try_global::<LauncherEntry>() {
        entry.0.send_replace(count);
        return;
    }
    let (counts, received) = watch::channel(count);
    cx.set_global(LauncherEntry(counts));
    cx.background_spawn(announce_counts(received)).detach();
}

#[cfg(target_os = "linux")]
async fn announce_counts(mut counts: tokio::sync::watch::Receiver<usize>) {
    use crate::app::log_error;

    let connection = match zbus::Connection::session().await {
        Ok(connection) => connection,
        Err(error) => return log_error("reaching the session bus for the badge", &error),
    };
    let app_uri = launcher_app_uri(crate::app::APP_ID);
    loop {
        let count = *counts.borrow_and_update();
        let (shown, is_visible) = launcher_count(count);
        let properties = std::collections::HashMap::from([
            ("count", zbus::Variant::I64(shown)),
            ("count-visible", zbus::Variant::Bool(is_visible)),
        ]);
        let sent = connection
            .emit_signal(
                None::<&str>,
                LAUNCHER_ENTRY_PATH,
                LAUNCHER_ENTRY_INTERFACE,
                "Update",
                &(app_uri.as_str(), properties),
            )
            .await;
        if let Err(error) = sent {
            log_error("updating the launcher badge", &error);
        }
        if counts.changed().await.is_err() {
            return;
        }
    }
}

#[cfg(target_os = "linux")]
const LAUNCHER_ENTRY_INTERFACE: &str = "com.canonical.Unity.LauncherEntry";
/// Docks match the entry by its URI and read the signal from any path.
#[cfg(target_os = "linux")]
const LAUNCHER_ENTRY_PATH: &str = "/com/canonical/unity/launcherentry/multishell";

/// The desktop entry a dock matches the signal to, named for the window's app id.
#[cfg(any(target_os = "linux", test))]
fn launcher_app_uri(app_id: &str) -> String {
    format!("application://{app_id}.desktop")
}

/// The count sent and whether it shows: no count hides the badge.
#[cfg(any(target_os = "linux", test))]
fn launcher_count(count: usize) -> (i64, bool) {
    (i64::try_from(count).unwrap_or(i64::MAX), count > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_launcher_entry_names_the_desktop_file_and_hides_a_zero_count() {
        assert_eq!(
            launcher_app_uri("multishell"),
            "application://multishell.desktop"
        );
        assert_eq!(launcher_count(3), (3, true));
        assert_eq!(launcher_count(0), (0, false));
    }
}
