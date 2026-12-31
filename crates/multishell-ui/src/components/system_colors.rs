//! AppKit's own colours, light and dark, for what takes the system's look
//! and not a theme: the Settings window and the sheets.

use gpui::{Hsla, black, rgb, white};
use multishell_platform::{accent_color, focus_ring_color};

pub(super) fn pick(is_dark: bool, light: u32, dark: u32) -> Hsla {
    Hsla::from(rgb(if is_dark { dark } else { light }))
}

/// Fills a default button and a switch that is on: the Mac's accent colour, and
/// AppKit's blue on Linux.
pub fn system_accent(is_dark: bool) -> Hsla {
    accent_color(is_dark).map_or_else(|| pick(is_dark, 0x007AFF, 0x0A84FF), Hsla::from)
}

/// Around the control with the keyboard: a colour of its own, not the accent faded.
pub(super) fn focus_ring(is_dark: bool) -> Hsla {
    let fallback = || pick(is_dark, 0x0067F4, 0x1AA9FF).opacity(0.5);
    focus_ring_color(is_dark).map_or_else(fallback, Hsla::from)
}

pub(super) fn window_background(is_dark: bool) -> Hsla {
    pick(is_dark, 0xFFFFFF, 0x1E1E1E)
}

/// What dims a window behind its sheet.
pub(super) fn sheet_backdrop(is_dark: bool) -> Hsla {
    pick(is_dark, 0x000000, 0x181818).opacity(if is_dark { 0.61 } else { 0.3 })
}

pub(super) fn text_background(is_dark: bool) -> Hsla {
    pick(is_dark, 0xFFFFFF, 0x171717)
}

pub(super) fn label(is_dark: bool) -> Hsla {
    ink(is_dark).opacity(0.85)
}

pub(super) fn secondary_label(is_dark: bool) -> Hsla {
    ink(is_dark).opacity(if is_dark { 0.55 } else { 0.5 })
}

/// Black or white, whichever shows on the look.
pub(super) fn ink(is_dark: bool) -> Hsla {
    if is_dark { white() } else { black() }
}

pub(super) fn system_red(is_dark: bool) -> Hsla {
    pick(is_dark, 0xFF3B30, 0xFF453A)
}

pub fn system_yellow(is_dark: bool) -> Hsla {
    pick(is_dark, 0xFFCC00, 0xFFD60A)
}
