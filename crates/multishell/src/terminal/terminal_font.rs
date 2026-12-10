//! The pane's font: the user's Ghostty `font-family` where it is installed,
//! else JetBrains Mono, which Ghostty ships and this app embeds the same way.

use std::borrow::Cow;

use gpui::{App, Font, FontFallbacks, FontFeatures, FontStyle, FontWeight, SharedString};

/// `Appearance.defaultTerminalFontSize` in the Swift app.
pub(crate) const TERMINAL_FONT_SIZE: f32 = 13.0;

/// Bundled, so the sidebar's branch names have a monospaced face on every machine.
pub(crate) const EMBEDDED_FAMILY: &str = "JetBrains Mono";

const EMBEDDED_FACES: [&[u8]; 4] = [
    include_bytes!("../../resources/fonts/JetBrainsMono-Regular.ttf"),
    include_bytes!("../../resources/fonts/JetBrainsMono-Bold.ttf"),
    include_bytes!("../../resources/fonts/JetBrainsMono-Italic.ttf"),
    include_bytes!("../../resources/fonts/JetBrainsMono-BoldItalic.ttf"),
];

pub(crate) fn load_embedded_faces(cx: &App) -> gpui::Result<()> {
    cx.text_system().add_fonts(
        EMBEDDED_FACES
            .iter()
            .map(|face| Cow::Borrowed(*face))
            .collect(),
    )
}

/// The first configured family that is installed draws; the others it has
/// fill in characters it lacks.
pub(crate) fn terminal_font(configured: &[String], installed: &[String]) -> Font {
    let available: Vec<&String> = configured
        .iter()
        .filter(|family| installed.contains(family))
        .collect();
    let (family, fallbacks) = match available.split_first() {
        Some((first, rest)) => (
            first.as_str(),
            rest.iter().map(|family| family.to_string()).collect(),
        ),
        None => (EMBEDDED_FAMILY, Vec::new()),
    };
    Font {
        family: SharedString::from(family.to_owned()),
        features: FontFeatures::default(),
        fallbacks: (!fallbacks.is_empty()).then(|| FontFallbacks::from_fonts(fallbacks)),
        weight: FontWeight::NORMAL,
        style: FontStyle::Normal,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn the_first_installed_family_draws_and_the_rest_fall_back() {
        let font = terminal_font(
            &names(&["Missing Mono", "Menlo", "Symbols"]),
            &names(&["Menlo", "Symbols", "Arial"]),
        );
        assert_eq!(font.family.as_ref(), "Menlo");
        assert_eq!(
            font.fallbacks
                .map(|fallbacks| fallbacks.fallback_list().to_vec()),
            Some(names(&["Symbols"]))
        );
    }

    #[test]
    fn with_no_family_installed_the_embedded_one_draws() {
        let font = terminal_font(&names(&["Missing Mono"]), &names(&["Menlo"]));
        assert_eq!(font.family.as_ref(), EMBEDDED_FAMILY);
        assert!(font.fallbacks.is_none());
    }
}
