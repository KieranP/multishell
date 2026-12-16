//! What the chrome is drawn in: the theme in force, the sizes the UI font
//! gives, and the font itself. One global, read by every view as it renders.

use gpui::{App, FontWeight, Global, SharedString};

use crate::metrics::Metrics;
use crate::terminal::EMBEDDED_FAMILY;
use crate::theme::Theme;

/// GPUI's name for the platform's UI font, San Francisco on macOS.
const SYSTEM_UI_FONT: &str = ".SystemUIFont";

/// Linux GPUI reads the system font as IBM Plex Sans, which few systems have.
/// Inter is nearest San Francisco; the rest are desktops' own UI fonts.
const LINUX_UI_FONTS: &[&str] = &[
    "Inter",
    "Adwaita Sans",
    "Cantarell",
    "Noto Sans",
    "Ubuntu",
    "DejaVu Sans",
];

/// The fixed-width face of branches, paths and code: San Francisco Mono by its
/// family name on macOS, the bundled font where there is none.
pub(crate) const MONOSPACED_FAMILY: &str = if cfg!(target_os = "macos") {
    ".AppleSystemUIFontMonospaced"
} else {
    EMBEDDED_FAMILY
};

/// GPUI reads San Francisco's medium face as 530, and gives 500 the regular one.
pub(crate) const MEDIUM_WEIGHT: FontWeight = if cfg!(target_os = "macos") {
    FontWeight(510.0)
} else {
    FontWeight::MEDIUM
};

pub(crate) struct Appearance {
    pub(crate) theme: &'static Theme,
    pub(crate) metrics: Metrics,
    pub(crate) ui_font_family: SharedString,
}

impl Global for Appearance {}

pub(crate) fn ui_font_family(cx: &App) -> SharedString {
    if cfg!(target_os = "macos") {
        return SYSTEM_UI_FONT.into();
    }
    let installed = cx.text_system().all_font_names();
    first_installed(LINUX_UI_FONTS, &installed)
        .unwrap_or(SYSTEM_UI_FONT)
        .into()
}

/// The family Settings > Appearance names, else the platform's.
pub(crate) fn chosen_ui_font_family(name: Option<&str>, cx: &App) -> SharedString {
    name.map_or_else(
        || ui_font_family(cx),
        |name| SharedString::from(name.to_owned()),
    )
}

fn first_installed<'a>(preferred: &[&'a str], installed: &[String]) -> Option<&'a str> {
    preferred
        .iter()
        .find(|family| installed.iter().any(|name| name == *family))
        .copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_preferred_font_installed_is_the_ui_font() {
        let installed = ["DejaVu Sans".to_owned(), "Noto Sans".to_owned()];
        assert_eq!(
            first_installed(LINUX_UI_FONTS, &installed),
            Some("Noto Sans")
        );
    }

    #[test]
    fn a_system_with_none_of_the_preferred_fonts_names_none() {
        assert_eq!(first_installed(LINUX_UI_FONTS, &["Lilex".to_owned()]), None);
    }

    #[cfg(target_os = "macos")]
    mod on_this_mac {
        use gpui::{FontRun, PlatformTextSystem, font, px};
        use gpui_platform_apple::AppleTextSystem;

        use super::*;

        fn width(family: &str, weight: FontWeight) -> f32 {
            let text_system = AppleTextSystem::new();
            let face = gpui::Font {
                weight,
                ..font(SharedString::from(family.to_owned()))
            };
            let font_id = text_system.font_id(&face).unwrap();
            let text = "Agents Dashboard";
            let run = FontRun {
                len: text.len(),
                font_id,
            };
            f32::from(text_system.layout_line(text, px(13.0), &[run]).width)
        }

        #[test]
        fn medium_text_is_drawn_heavier_than_regular_and_lighter_than_semibold() {
            let of = |weight| width(SYSTEM_UI_FONT, weight);
            assert!(of(MEDIUM_WEIGHT) > of(FontWeight::NORMAL));
            assert!(of(MEDIUM_WEIGHT) < of(FontWeight::SEMIBOLD));
        }

        #[test]
        fn code_is_drawn_in_the_systems_own_fixed_width_face() {
            let advance = width(MONOSPACED_FAMILY, FontWeight::NORMAL) / 16.0 / 13.0;
            assert!((advance - 0.618).abs() < 0.001, "{advance}");
        }
    }
}
