//! A click that brings its window forward does only that, as AppKit's views
//! leave it. GPUI's view takes the click as well.

use gpui::{App, DispatchPhase, IntoElement, MouseDownEvent, Styled, Window, canvas};

/// A window's first child, so it hears a click before anything else in it.
/// `on_click` hears of one kept from the rest.
pub fn keeps_activating_clicks(
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |_, _, window, _| {
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture && is_activating_click(event, window) {
                    cx.stop_propagation();
                    on_click(window, cx);
                }
            });
        },
    )
    .absolute()
}

/// GPUI's mark alone can be left over from a Control-click, its window long in front.
fn is_activating_click(event: &MouseDownEvent, window: &Window) -> bool {
    cfg!(target_os = "macos") && event.first_mouse && !window.is_window_active()
}
