//! The count on the app's Dock icon.

/// No count clears the badge.
#[cfg(target_os = "macos")]
pub(super) fn show_badge(count: usize) {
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

/// Linux docks read a count from the launcher entry over D-Bus, which this
/// build does not speak.
#[cfg(not(target_os = "macos"))]
pub(super) fn show_badge(_count: usize) {}
