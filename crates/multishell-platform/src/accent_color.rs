//! The accent colour the user chose for the whole system.

#[cfg(target_os = "macos")]
mod appkit;

/// The accent colour of System Settings > Appearance, asked at each draw, so a
/// change shows as a window next comes forward. `None` off macOS.
#[cfg(not(feature = "test-support"))]
pub fn accent_color(is_dark: bool) -> Option<gpui::Rgba> {
    #[cfg(target_os = "macos")]
    {
        appkit::accent_color_now(is_dark)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = is_dark;
        None
    }
}

/// What AppKit rings the control with the keyboard in, clear in part. `None` off macOS,
/// and in tests, which never read this Mac's own.
pub fn focus_ring_color(is_dark: bool) -> Option<gpui::Rgba> {
    #[cfg(all(target_os = "macos", not(feature = "test-support")))]
    {
        appkit::focus_ring_color_now(is_dark)
    }
    #[cfg(any(not(target_os = "macos"), feature = "test-support"))]
    {
        let _ = is_dark;
        None
    }
}

#[cfg(feature = "test-support")]
thread_local! {
    static CHOSEN_ACCENT: std::cell::Cell<Option<gpui::Rgba>> = const { std::cell::Cell::new(None) };
}

/// What a test chose, never this Mac's own.
#[cfg(feature = "test-support")]
pub fn accent_color(_: bool) -> Option<gpui::Rgba> {
    CHOSEN_ACCENT.get()
}

#[cfg(feature = "test-support")]
pub fn choose_accent_color_for_test(color: gpui::Rgba) {
    CHOSEN_ACCENT.set(Some(color));
}
