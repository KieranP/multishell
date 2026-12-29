//! The window as a PNG, for `debug screenshot` and for `MULTISHELL_SCREENSHOT`, which shoots the
//! first frame. See docs/develop/helper.md.

use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{App, Bounds, Pixels, Window};
use image::ImageFormat;
use multishell_platform::{CaptureError, capture_window, when_capturable};

use crate::app::log_error;

const SHOT_DEADLINE: Duration = Duration::from_secs(30);

#[derive(Debug, thiserror::Error)]
pub(crate) enum ScreenshotError {
    #[error("capturing the window: {0}")]
    Capture(#[from] CaptureError),
    #[error("writing the PNG: {0}")]
    Write(#[from] image::ImageError),
}

/// Writes the window to `path` as a PNG, in device pixels.
fn save_window_png(window: &mut Window, cx: &mut App, path: &Path) -> Result<(), ScreenshotError> {
    let captured = capture_window(window, cx)?;
    captured.image.save_with_format(path, ImageFormat::Png)?;
    Ok(())
}

/// The window's PNG bytes, or the part of it `within` covers, in points.
pub(crate) fn window_png(
    window: &mut Window,
    cx: &mut App,
    within: Option<Bounds<Pixels>>,
) -> Result<Vec<u8>, ScreenshotError> {
    let captured = capture_window(window, cx)?;
    let image = match within {
        Some(within) => captured.cropped_to(within),
        None => captured.image,
    };
    let mut bytes = Vec::new();
    image.write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)?;
    Ok(bytes)
}

/// Saves the window to `path` once it can be read, then quits; exits 1 on failure.
#[expect(
    clippy::exit,
    reason = "a quit ends with 0, and a scripted run has nothing to save"
)]
pub(crate) fn save_when_drawn_and_quit(window: &mut Window, cx: &mut App, path: PathBuf) {
    cx.spawn(async |cx| {
        cx.background_executor().timer(SHOT_DEADLINE).await;
        log_error(
            "taking the screenshot",
            &format!(
                "the window was not ready within {}s",
                SHOT_DEADLINE.as_secs()
            ),
        );
        std::process::exit(1);
    })
    .detach();
    when_capturable(window, log_error, cx, move |window, cx| {
        if let Err(error) = save_window_png(window, cx, &path) {
            log_error(&format!("saving {}", path.display()), &error);
            std::process::exit(1);
        }
        multishell_platform::quit(cx);
    });
}
