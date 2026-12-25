//! A Mac's Control-click, which GPUI gives as a right click with no Control.

use gpui::MouseButton;

/// Read while GPUI hands on a press or release of `button`, which AppKit still
/// has as its current event.
#[cfg(all(target_os = "macos", not(feature = "test-support")))]
pub fn is_control_click(button: MouseButton) -> bool {
    use objc2_app_kit::NSEventType;

    let of_left_button = [NSEventType::LeftMouseDown, NSEventType::LeftMouseUp];
    button == MouseButton::Right
        && crate::shared_application::current_event_of(&of_left_button).is_some()
}

/// Linux leaves the click as it is.
#[cfg(all(not(target_os = "macos"), not(feature = "test-support")))]
pub fn is_control_click(_: MouseButton) -> bool {
    false
}

#[cfg(feature = "test-support")]
thread_local! {
    static IS_CONTROL_CLICK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(feature = "test-support")]
pub fn is_control_click(button: MouseButton) -> bool {
    button == MouseButton::Right && IS_CONTROL_CLICK.get()
}

#[cfg(feature = "test-support")]
pub fn hold_control_click_for_test(is_held: bool) {
    IS_CONTROL_CLICK.set(is_held);
}
