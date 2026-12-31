//! Whether the Settings window draws light or dark: as the system is, not the theme.

use gpui::{Window, WindowAppearance};
use multishell_ui::appearance::is_system_dark;

/// `dark` or `light` draws the window so whatever the system says, which a
/// dark screenshot on a light desktop needs; docs/develop/helper.md.
const APPEARANCE_VARIABLE: &str = "MULTISHELL_SETTINGS_APPEARANCE";

/// Whether the window draws dark: the variable's word where it gives one,
/// else the system's appearance.
pub(super) fn is_dark(window: &Window) -> bool {
    let forced = std::env::var(APPEARANCE_VARIABLE).ok();
    is_dark_with(forced.as_deref(), window.appearance())
}

fn is_dark_with(forced: Option<&str>, appearance: WindowAppearance) -> bool {
    match forced {
        Some("dark") => true,
        Some("light") => false,
        _ => is_system_dark(appearance),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_variable_overrides_the_systems_appearance_and_anything_else_follows_it() {
        assert!(is_dark_with(Some("dark"), WindowAppearance::Light));
        assert!(!is_dark_with(Some("light"), WindowAppearance::VibrantDark));
        assert!(is_dark_with(Some("dim"), WindowAppearance::VibrantDark));
        assert!(!is_dark_with(None, WindowAppearance::Light));
    }
}
