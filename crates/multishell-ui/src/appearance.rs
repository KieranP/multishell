//! What the chrome is drawn in: the theme in force, the sizes the UI font
//! gives, and the font itself. One global, read by every view as it renders.

use std::borrow::Cow;
use std::sync::Arc;

use gpui::{
    App, Font, FontFeatures, FontWeight, Global, SharedString, Window, WindowAppearance, WindowId,
    font,
};

use crate::metrics::Metrics;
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

/// Bundled, so branch names have a monospaced face on every machine; the app
/// loads its files as it starts.
pub const EMBEDDED_FAMILY: &str = "JetBrains Mono";

pub static EMBEDDED_REGULAR: &[u8] = include_bytes!("../resources/fonts/JetBrainsMono-Regular.ttf");

/// Regular, bold, italic, then bold italic.
pub static EMBEDDED_FACES: [&[u8]; 4] = [
    EMBEDDED_REGULAR,
    include_bytes!("../resources/fonts/JetBrainsMono-Bold.ttf"),
    include_bytes!("../resources/fonts/JetBrainsMono-Italic.ttf"),
    include_bytes!("../resources/fonts/JetBrainsMono-BoldItalic.ttf"),
];

/// The fixed-width face of branches, paths and code: San Francisco Mono by its
/// family name on macOS, the bundled font where there is none.
pub const MONOSPACED_FAMILY: &str = if cfg!(target_os = "macos") {
    ".AppleSystemUIFontMonospaced"
} else {
    EMBEDDED_FAMILY
};

/// `MONOSPACED_FAMILY` for code. San Francisco Mono joins no signs, so the
/// bundled font draws `->` and `>=` as typed too.
pub fn code_font() -> Font {
    let joins_off = ["calt", "liga"].map(|feature| (feature.to_owned(), 0));
    Font {
        features: FontFeatures(Arc::new(joins_off.to_vec())),
        ..font(MONOSPACED_FAMILY)
    }
}

/// GPUI reads San Francisco's medium face as 530, and gives 500 the regular one.
pub const MEDIUM_WEIGHT: FontWeight = if cfg!(target_os = "macos") {
    FontWeight(510.0)
} else {
    FontWeight::MEDIUM
};

pub struct Appearance {
    pub theme: &'static Theme,
    pub metrics: Metrics,
    pub ui_font_family: SharedString,
}

impl Global for Appearance {}

#[cfg(any(test, feature = "test-support"))]
pub fn set_default_appearance_for_test(cx: &mut App) {
    cx.set_global(Appearance {
        theme: crate::theme::default_theme(),
        metrics: Metrics::new(crate::metrics::DEFAULT_UI_FONT_SIZE),
        ui_font_family: platform_ui_font_family(cx),
    });
}

/// The window the theme draws; any other follows the system.
struct ThemedWindow(WindowId);

impl Global for ThemedWindow {}

pub fn draw_window_in_theme(window: &Window, cx: &mut App) {
    cx.set_global(ThemedWindow(window.window_handle().window_id()));
}

/// Whether the sheets, alerts and system controls in `window` are dark.
pub(crate) fn is_window_dark(window: &Window, cx: &App) -> bool {
    let id = window.window_handle().window_id();
    let is_themed = cx.try_global::<ThemedWindow>().is_some_and(|it| it.0 == id);
    match cx.try_global::<Appearance>() {
        Some(appearance) if is_themed => appearance.theme.is_dark(),
        _ => matches!(
            window.appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        ),
    }
}

pub fn load_embedded_faces(cx: &App) -> gpui::Result<()> {
    let faces = EMBEDDED_FACES.iter().map(|face| Cow::Borrowed(*face));
    cx.text_system().add_fonts(faces.collect())
}

pub fn platform_ui_font_family(cx: &App) -> SharedString {
    if cfg!(target_os = "macos") {
        return SYSTEM_UI_FONT.into();
    }
    let installed = cx.text_system().all_font_names();
    first_installed(LINUX_UI_FONTS, &installed)
        .unwrap_or(SYSTEM_UI_FONT)
        .into()
}

/// The family Settings > Appearance names, else the platform's.
pub fn chosen_ui_font_family(name: Option<&str>, cx: &App) -> SharedString {
    name.map_or_else(
        || platform_ui_font_family(cx),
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

        fn glyphs(text: &str, face: &Font) -> Vec<gpui::GlyphId> {
            let text_system = AppleTextSystem::new();
            let faces = EMBEDDED_FACES.iter().map(|face| Cow::Borrowed(*face));
            text_system.add_fonts(faces.collect()).unwrap();
            let run = FontRun {
                len: text.len(),
                font_id: text_system.font_id(face).unwrap(),
            };
            let line = text_system.layout_line(text, px(13.0), &[run]);
            let glyphs = line.runs.iter().flat_map(|run| run.glyphs.iter());
            glyphs.map(|glyph| glyph.id).collect()
        }

        fn joins_signs(face: &Font) -> bool {
            ["->", ">=", "!=", "=>", "//"].iter().any(|text| {
                let apart = text.chars().flat_map(|it| glyphs(&it.to_string(), face));
                glyphs(text, face) != apart.collect::<Vec<_>>()
            })
        }

        #[test]
        fn code_joins_no_signs_even_in_the_bundled_font_which_does() {
            let bundled = font(EMBEDDED_FAMILY);
            assert!(joins_signs(&bundled));
            let bundled_for_code = Font {
                family: EMBEDDED_FAMILY.into(),
                ..code_font()
            };
            assert!(!joins_signs(&bundled_for_code));
        }

        #[test]
        fn the_systems_face_draws_code_as_it_does_unasked() {
            let code = "a -> b >= c != d => 0x10 // www ffi";
            assert_eq!(
                glyphs(code, &code_font()),
                glyphs(code, &font(MONOSPACED_FAMILY))
            );
        }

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
