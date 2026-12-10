use gpui::{App, Window};
use image::RgbaImage;

/// The window stays off screen for a shot: Metal draws it offscreen anyway.
pub(crate) const SHOWS_WINDOW_FOR_SHOT: bool = false;

/// Metal's failure to draw the frame offscreen, as GPUI words it.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub(crate) struct CaptureError(String);

/// Draws the window afresh and reads the frame back from an offscreen texture.
pub(super) fn capture_window(window: &mut Window, cx: &mut App) -> Result<RgbaImage, CaptureError> {
    // macOS sends no frames to a hidden or covered window, so draw here instead of waiting.
    window.refresh();
    window.draw(cx).clear(cx);
    window
        .render_to_image()
        .map_err(|error| CaptureError(format!("{error:#}")))
}

/// Runs `capture` once the window is built; it draws its own frame.
pub(super) fn when_capturable(
    window: &Window,
    cx: &mut App,
    capture: impl FnOnce(&mut Window, &mut App) + 'static,
) {
    window.defer(cx, capture);
}
