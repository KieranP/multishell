//! Telling a window its pointer has gone, where GPUI does not hear it.

use gpui::{App, Modifiers, MouseMoveEvent, PlatformInput, Window, point, px};

/// For as the system opens a window of its own over this one, whose buttons
/// would stay lit under it. The pointer's next move here is heard as any is.
pub fn pointer_left_for_a_system_window(window: &mut Window, cx: &mut App) {
    window.defer(cx, |window, cx| {
        // Nothing is lit then, and a move would hide the ring round what has the keyboard.
        if window.last_input_was_keyboard() {
            return;
        }
        let gone = MouseMoveEvent {
            position: point(px(-1.0), px(-1.0)),
            pressed_button: None,
            modifiers: Modifiers::default(),
        };
        window.dispatch_event(PlatformInput::MouseMove(gone), cx);
    });
}
