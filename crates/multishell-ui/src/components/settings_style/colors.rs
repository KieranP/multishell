//! The Settings window's own colours, light and dark, as the approved mockup
//! drew them: the window follows the system's appearance, not the theme.

use gpui::{Hsla, Rgba, rgb};

use crate::components::context_menu::ContextMenuColors;
use crate::components::icon_picker::IconPickerColors;
use crate::components::popover::PopoverColors;
use crate::components::slider::SliderColors;
use crate::components::system_colors::{ink, pick, system_accent, system_red};
use crate::components::text_field::TextFieldColors;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SettingsColors {
    /// Behind the pages' cards.
    pub page: Hsla,
    /// The page header's band.
    pub bar: Hsla,
    pub(super) card: Hsla,
    /// A pop-up's or a button's face.
    pub control: Hsla,
    pub(super) control_edge: Hsla,
    /// A greyed pop-up's, over the card.
    pub(super) disabled_control: Hsla,
    /// Inside a text box.
    pub field: Hsla,
    pub(super) field_edge: Hsla,
    pub sidebar: Hsla,
    /// Rules between rows and around cards.
    pub rule: Hsla,
    /// A dashed button's edge and a menu's.
    pub outline: Hsla,
    pub swatch_outline: Hsla,
    /// The search field's well and a sidebar row under the pointer.
    pub well: Hsla,
    pub text: Hsla,
    pub secondary_text: Hsla,
    pub faint_text: Hsla,
    /// An empty text box's prompt.
    pub(super) placeholder: Hsla,
    pub(super) disabled_text: Hsla,
    pub accent: Hsla,
    pub(super) switch_off: Hsla,
    pub destructive: Hsla,
    /// A note on what a change costs, as AppKit's orange.
    pub warning: Hsla,
    selection: Hsla,
}

impl SettingsColors {
    pub fn of(is_dark: bool) -> SettingsColors {
        let primary = |alpha: f32| ink(is_dark).opacity(alpha);
        SettingsColors {
            page: pick(is_dark, 0xEFEFF1, 0x1F1F21),
            bar: pick(is_dark, 0xF7F7F9, 0x2A2A2D),
            card: pick(is_dark, 0xFFFFFF, 0x29292C),
            control: pick(is_dark, 0xFFFFFF, 0x3D3D41),
            control_edge: primary(0.13),
            disabled_control: primary(0.02),
            field: pick(is_dark, 0xFFFFFF, 0x1A1A1C),
            field_edge: primary(0.15),
            sidebar: pick(is_dark, 0xE7E7EB, 0x252528),
            rule: primary(0.08),
            outline: primary(0.16),
            swatch_outline: primary(0.2),
            well: primary(0.085),
            text: primary(0.85),
            secondary_text: pick(is_dark, 0x6E6E73, 0x9B9BA1),
            faint_text: pick(is_dark, 0xA4A4AA, 0x616168),
            placeholder: primary(0.54),
            disabled_text: primary(0.2),
            accent: system_accent(is_dark),
            switch_off: primary(if is_dark { 0.22 } else { 0.098 }),
            destructive: system_red(is_dark),
            warning: pick(is_dark, 0xFF9500, 0xFF9F0A),
            selection: Hsla::from(Rgba {
                a: 0.3,
                ..rgb(0x007AFF)
            }),
        }
    }

    pub fn menu(&self) -> ContextMenuColors {
        ContextMenuColors {
            background: self.control,
            border: self.outline,
            text: self.text,
            highlight: self.well,
        }
    }

    /// An (i)'s bubble, on a menu's face as both float over the page.
    pub fn popover(&self) -> PopoverColors {
        PopoverColors {
            background: self.control,
            border: self.outline,
            text: self.text,
        }
    }

    pub fn icon_picker(&self) -> IconPickerColors {
        IconPickerColors {
            text: self.text,
            secondary_text: self.secondary_text,
            accent: self.accent,
            rule: self.rule,
            header_background: self.popover().background,
        }
    }

    pub fn slider(&self) -> SliderColors {
        SliderColors {
            track: self.switch_off,
            filled: self.accent,
            knob: gpui::white(),
            tick: self.faint_text.opacity(0.75),
        }
    }

    pub fn search_text(&self) -> TextFieldColors {
        TextFieldColors {
            placeholder: self.text,
            ..self.field_text()
        }
    }

    pub fn field_text(&self) -> TextFieldColors {
        TextFieldColors {
            text: self.text,
            caret: self.accent,
            placeholder: self.placeholder,
            selection: self.selection,
            menu: self.menu(),
        }
    }
}

#[cfg(test)]
mod tests {
    use multishell_platform::choose_accent_color_for_test;

    use super::*;

    #[test]
    fn the_accent_follows_the_macs_each_time_the_window_is_drawn() {
        for chosen in [rgb(0xFF5257), rgb(0x62BA46)] {
            choose_accent_color_for_test(chosen);
            assert_eq!(SettingsColors::of(false).accent, Hsla::from(chosen));
            assert_eq!(SettingsColors::of(true).accent, Hsla::from(chosen));
        }
    }

    #[test]
    fn dark_text_reads_on_a_dark_page_and_light_on_a_light_one() {
        let dark = SettingsColors::of(true);
        let light = SettingsColors::of(false);
        assert!(dark.page.l < 0.5 && dark.text.l > 0.5);
        assert!(light.page.l > 0.5 && light.text.l < 0.5);
    }
}
