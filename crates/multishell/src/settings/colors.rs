//! The Settings window's own colours, light and dark, as the approved mockup
//! drew them: the window follows the system's appearance, not the theme.

use gpui::{Hsla, Rgba, Window, WindowAppearance, hsla, rgb};

use crate::components::context_menu::ContextMenuColors;
use crate::components::popover::PopoverColors;
use crate::components::system_colors::system_blue;
use crate::components::text_field::TextFieldColors;

/// `dark` or `light` draws the window so whatever the system says, which a
/// dark screenshot on a light desktop needs; Docs/develop/rust-helper.md.
const APPEARANCE_VARIABLE: &str = "MULTISHELL_SETTINGS_APPEARANCE";

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SettingsColors {
    /// Behind the pages' cards.
    pub(crate) page: Hsla,
    /// The page header's band.
    pub(crate) bar: Hsla,
    pub(crate) card: Hsla,
    /// A pop-up's or a button's face.
    pub(crate) control: Hsla,
    pub(crate) control_edge: Hsla,
    /// A greyed pop-up's, over the card.
    pub(crate) disabled_control: Hsla,
    /// Inside a text box.
    pub(crate) field: Hsla,
    pub(crate) field_edge: Hsla,
    pub(crate) sidebar: Hsla,
    /// Rules between rows and around cards.
    pub(crate) rule: Hsla,
    /// The Same button's dashes, and a menu's edge.
    pub(crate) outline: Hsla,
    /// The search field's well and a sidebar row under the pointer.
    pub(crate) well: Hsla,
    pub(crate) text: Hsla,
    pub(crate) secondary_text: Hsla,
    pub(crate) faint_text: Hsla,
    /// An empty text box's prompt.
    pub(crate) placeholder: Hsla,
    pub(crate) disabled_text: Hsla,
    pub(crate) accent: Hsla,
    pub(crate) switch_off: Hsla,
    pub(crate) destructive: Hsla,
    /// A note on what a change costs, as AppKit's orange.
    pub(crate) warning: Hsla,
    pub(crate) selection: Hsla,
}

impl SettingsColors {
    pub(crate) fn of(is_dark: bool) -> SettingsColors {
        let pick = |light: u32, dark: u32| Hsla::from(rgb(if is_dark { dark } else { light }));
        let primary = |alpha: f32| {
            let lightness = if is_dark { 1.0 } else { 0.0 };
            hsla(0.0, 0.0, lightness, alpha)
        };
        SettingsColors {
            page: pick(0xEFEFF1, 0x1F1F21),
            bar: pick(0xF7F7F9, 0x2A2A2D),
            card: pick(0xFFFFFF, 0x29292C),
            control: pick(0xFFFFFF, 0x3D3D41),
            control_edge: primary(0.13),
            disabled_control: primary(0.02),
            field: pick(0xFFFFFF, 0x1A1A1C),
            field_edge: primary(0.15),
            sidebar: pick(0xE7E7EB, 0x252528),
            rule: primary(0.08),
            outline: primary(0.16),
            well: primary(0.085),
            text: primary(0.85),
            secondary_text: pick(0x6E6E73, 0x9B9BA1),
            faint_text: pick(0xA4A4AA, 0x616168),
            placeholder: primary(0.54),
            disabled_text: primary(0.2),
            accent: system_blue(is_dark),
            switch_off: primary(if is_dark { 0.22 } else { 0.098 }),
            destructive: pick(0xFF3B30, 0xFF453A),
            warning: pick(0xFF9500, 0xFF9F0A),
            selection: Hsla::from(Rgba {
                a: 0.3,
                ..rgb(0x007AFF)
            }),
        }
    }

    pub(crate) fn menu(&self) -> ContextMenuColors {
        ContextMenuColors {
            background: self.control,
            border: self.outline,
            text: self.text,
            highlight: self.well,
        }
    }

    /// An (i)'s bubble, on a menu's face as both float over the page.
    pub(crate) fn popover(&self) -> PopoverColors {
        PopoverColors {
            background: self.control,
            border: self.outline,
            text: self.text,
        }
    }

    pub(crate) fn search_text(&self) -> TextFieldColors {
        TextFieldColors {
            placeholder: self.text,
            ..self.field_text()
        }
    }

    pub(crate) fn field_text(&self) -> TextFieldColors {
        TextFieldColors {
            text: self.text,
            placeholder: self.placeholder,
            selection: self.selection,
        }
    }
}

/// Whether the window draws dark: the variable's word where it gives one,
/// else the system's appearance.
pub(crate) fn is_dark(window: &Window) -> bool {
    let forced = std::env::var(APPEARANCE_VARIABLE).ok();
    is_dark_with(forced.as_deref(), window.appearance())
}

fn is_dark_with(forced: Option<&str>, appearance: WindowAppearance) -> bool {
    match forced {
        Some("dark") => true,
        Some("light") => false,
        _ => matches!(
            appearance,
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        ),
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

    #[test]
    fn dark_text_reads_on_a_dark_page_and_light_on_a_light_one() {
        let dark = SettingsColors::of(true);
        let light = SettingsColors::of(false);
        assert!(dark.page.l < 0.5 && dark.text.l > 0.5);
        assert!(light.page.l > 0.5 && light.text.l < 0.5);
    }
}
