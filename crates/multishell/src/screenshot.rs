//! The window as a PNG, for `debug screenshot` and for `MULTISHELL_SCREENSHOT`, which shoots the
//! first frame. See docs/develop/helper.md.

use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{App, Bounds, Pixels, Size, Window, px, size};
use image::ImageFormat;
use multishell_platform::{CaptureError, capture_window, when_capturable};

use crate::app::log_error;

const SCREENSHOT_PATH_VARIABLE: &str = "MULTISHELL_SCREENSHOT";
const WINDOW_SIZE_VARIABLE: &str = "MULTISHELL_WINDOW_SIZE";
const UNATTENDED_VARIABLE: &str = "MULTISHELL_UNATTENDED";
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

/// The path `MULTISHELL_SCREENSHOT` names, if a shot was asked for.
pub(crate) fn requested_path() -> Option<PathBuf> {
    std::env::var_os(SCREENSHOT_PATH_VARIABLE)
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
}

pub(crate) fn is_unattended_run() -> bool {
    std::env::var_os(UNATTENDED_VARIABLE).is_some_and(|value| !value.is_empty())
}

/// An unattended window never comes to the front, and its pictures are to look as if it had.
pub(crate) fn draws_as_front_window(window: &Window) -> bool {
    window.is_window_active() || is_unattended_run()
}

/// The window size `MULTISHELL_WINDOW_SIZE` asks for, as `1280x800` in points.
pub(crate) fn requested_window_size() -> Option<Size<Pixels>> {
    let text = std::env::var(WINDOW_SIZE_VARIABLE).ok()?;
    let window_size = parse_window_size(&text);
    if window_size.is_none() {
        log_error(
            &format!("reading {WINDOW_SIZE_VARIABLE}"),
            &format!("{text:?} is not WIDTHxHEIGHT"),
        );
    }
    window_size
}

/// Saves the window to `path` once it can be read, then quits; exits 1 on failure.
pub(crate) fn save_when_drawn_and_quit(window: &Window, cx: &mut App, path: PathBuf) {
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

fn parse_window_size(text: &str) -> Option<Size<Pixels>> {
    let (width, height) = text.trim().split_once('x')?;
    let is_usable = |length: f32| length.is_finite() && length > 0.0;
    let width: f32 = width.parse().ok().filter(|&width| is_usable(width))?;
    let height: f32 = height.parse().ok().filter(|&height| is_usable(height))?;
    Some(size(px(width), px(height)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_size_reads_as_width_by_height_in_points() {
        assert_eq!(
            parse_window_size("1280x800"),
            Some(size(px(1280.0), px(800.0)))
        );
    }

    #[test]
    fn a_window_size_missing_a_length_or_not_positive_is_refused() {
        for text in [
            "",
            "1280",
            "1280x",
            "x800",
            "0x800",
            "1280x-1",
            "widexhigh",
            "NaNx800",
        ] {
            assert_eq!(parse_window_size(text), None, "{text:?}");
        }
    }
}
