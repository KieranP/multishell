//! Saves the window as a PNG, to compare the app with the Swift baseline.
//!
//! Until the helper's `debug screenshot` lands, `MULTISHELL_SCREENSHOT` asks for
//! one shot of the first frame, and `MULTISHELL_WINDOW_SIZE` sizes the window.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;

use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{App, Pixels, Size, Window, px, size};
use image::ImageFormat;

#[cfg(target_os = "linux")]
pub(crate) use linux::SHOWS_WINDOW_FOR_SHOT;
#[cfg(target_os = "linux")]
use linux::{CaptureError, capture_window, when_capturable};
#[cfg(target_os = "macos")]
pub(crate) use macos::SHOWS_WINDOW_FOR_SHOT;
#[cfg(target_os = "macos")]
use macos::{CaptureError, capture_window, when_capturable};

use crate::app::log_error;

const SCREENSHOT_PATH_VARIABLE: &str = "MULTISHELL_SCREENSHOT";
const WINDOW_SIZE_VARIABLE: &str = "MULTISHELL_WINDOW_SIZE";
const SHOT_DEADLINE: Duration = Duration::from_secs(30);

#[derive(Debug, thiserror::Error)]
pub(crate) enum ScreenshotError {
    #[error("capturing the window: {0}")]
    Capture(#[from] CaptureError),
    #[error("writing the PNG: {0}")]
    Write(#[from] image::ImageError),
}

/// Writes the window to `path` as a PNG, in device pixels.
pub(crate) fn save_window_png(
    window: &mut Window,
    cx: &mut App,
    path: &Path,
) -> Result<(), ScreenshotError> {
    capture_window(window, cx)?.save_with_format(path, ImageFormat::Png)?;
    Ok(())
}

/// The path `MULTISHELL_SCREENSHOT` names, if a shot was asked for.
pub(crate) fn requested_path() -> Option<PathBuf> {
    std::env::var_os(SCREENSHOT_PATH_VARIABLE)
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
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
    when_capturable(window, cx, move |window, cx| {
        if let Err(error) = save_window_png(window, cx, &path) {
            log_error(&format!("saving {}", path.display()), &error);
            std::process::exit(1);
        }
        cx.quit();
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
