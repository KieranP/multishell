//! What the environment asks of this run: a shot, a window's size, or that it leaves the user's
//! work alone. See docs/develop/helper.md.

use std::path::PathBuf;

use gpui::{Pixels, Size, Window, px, size};
use multishell_platform::SHOWS_WINDOW_FOR_CAPTURE;

use crate::app::log_error;

const SCREENSHOT_PATH_VARIABLE: &str = "MULTISHELL_SCREENSHOT";
const WINDOW_SIZE_VARIABLE: &str = "MULTISHELL_WINDOW_SIZE";
const UNATTENDED_VARIABLE: &str = "MULTISHELL_UNATTENDED";

/// The path `MULTISHELL_SCREENSHOT` names, if a shot was asked for.
pub(crate) fn screenshot_path() -> Option<PathBuf> {
    std::env::var_os(SCREENSHOT_PATH_VARIABLE)
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
}

/// A script drives the helper beside the user's work.
fn is_unattended() -> bool {
    std::env::var_os(UNATTENDED_VARIABLE).is_some_and(|value| !value.is_empty())
}

/// A script's run, or one shot and quit, leaves the keyboard with the user's work.
pub(crate) fn takes_no_focus() -> bool {
    is_unattended() || screenshot_path().is_some()
}

/// Whether a window opened now is shown, which on macOS would be over the user's work.
pub(crate) fn shows_windows() -> bool {
    !takes_no_focus() || SHOWS_WINDOW_FOR_CAPTURE
}

/// An unattended window never comes to the front, and its pictures are to look as if it had.
pub(crate) fn draws_as_front_window(window: &Window) -> bool {
    window.is_window_active() || is_unattended()
}

/// The window size `MULTISHELL_WINDOW_SIZE` asks for, as `1280x800` in points.
pub(crate) fn window_size() -> Option<Size<Pixels>> {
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
