//! The pane's font: the user's Ghostty `font-family` where it is installed,
//! else JetBrains Mono, which Ghostty ships and this app embeds the same way.

use std::borrow::Cow;
use std::sync::Arc;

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

/// Ghostty's limits for the font size keybinds: a step of 0 to 255 points,
/// and a size of 1 to 255.
const FONT_SIZE_STEPS: std::ops::RangeInclusive<f32> = 0.0..=255.0;
const FONT_SIZES: std::ops::RangeInclusive<f32> = 1.0..=255.0;

/// A pane's size after `increase_font_size`, or `decrease_font_size` where
/// `is_increase` is false.
pub(crate) fn stepped_font_size(points: f32, step: f32, is_increase: bool) -> f32 {
    let step = step.clamp(*FONT_SIZE_STEPS.start(), *FONT_SIZE_STEPS.end());
    let stepped = if is_increase {
        points + step
    } else {
        points - step
    };
    stepped.clamp(*FONT_SIZES.start(), *FONT_SIZES.end())
}

pub(crate) fn load_embedded_faces(cx: &App) -> gpui::Result<()> {
    cx.text_system().add_fonts(
        EMBEDDED_FACES
            .iter()
            .map(|face| Cow::Borrowed(*face))
            .collect(),
    )
}

/// The first configured family that is installed draws; the others it has
/// fill in characters it lacks. `features` are the user's `font-feature`s.
pub(crate) fn terminal_font(
    configured: &[String],
    features: &[(String, u32)],
    installed: &[String],
) -> Font {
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
        features: FontFeatures(Arc::new(features.to_vec())),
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
            &[],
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
    fn the_font_size_keys_step_by_their_amount_within_ghosttys_limits() {
        assert_eq!(stepped_font_size(13.0, 1.0, true), 14.0);
        assert_eq!(stepped_font_size(13.0, 2.5, false), 10.5);
        assert_eq!(stepped_font_size(2.0, 5.0, false), 1.0);
        assert_eq!(stepped_font_size(250.0, 10.0, true), 255.0);
        assert_eq!(stepped_font_size(13.0, -4.0, true), 13.0);
    }

    #[test]
    fn the_users_font_features_shape_the_panes_text() {
        let features = [("calt".to_owned(), 0), ("ss01".to_owned(), 1)];
        let font = terminal_font(&names(&["Menlo"]), &features, &names(&["Menlo"]));
        assert_eq!(font.features.tag_value_list(), features);
    }

    #[test]
    fn with_no_family_installed_the_embedded_one_draws() {
        let font = terminal_font(&names(&["Missing Mono"]), &[], &names(&["Menlo"]));
        assert_eq!(font.family.as_ref(), EMBEDDED_FAMILY);
        assert!(font.fallbacks.is_none());
    }
}
