//! System Settings' Keyboard navigation, with which Tab reaches every control.

/// Asked on every draw: AppKit answers from memory and tells of no change.
#[cfg(all(target_os = "macos", not(feature = "test-support")))]
pub fn is_keyboard_navigation_on() -> bool {
    crate::shared_application::shared_application()
        .is_some_and(|app| app.isFullKeyboardAccessEnabled())
}

#[cfg(all(not(target_os = "macos"), not(feature = "test-support")))]
pub fn is_keyboard_navigation_on() -> bool {
    false
}

#[cfg(feature = "test-support")]
thread_local! {
    static IS_ON: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(feature = "test-support")]
pub fn is_keyboard_navigation_on() -> bool {
    IS_ON.get()
}

#[cfg(feature = "test-support")]
pub fn turn_keyboard_navigation_on_for_test() {
    IS_ON.set(true);
}
