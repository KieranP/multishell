//! AppKit's own colours, light and dark, for what follows the system's look
//! and not a theme: the Settings window and the sheets.

use gpui::{Hsla, rgb};

fn pick(is_dark: bool, light: u32, dark: u32) -> Hsla {
    Hsla::from(rgb(if is_dark { dark } else { light }))
}

/// Fills a default button and a switch that is on.
pub(crate) fn system_blue(is_dark: bool) -> Hsla {
    pick(is_dark, 0x007AFF, 0x0A84FF)
}

pub(crate) fn system_yellow(is_dark: bool) -> Hsla {
    pick(is_dark, 0xFFCC00, 0xFFD60A)
}
