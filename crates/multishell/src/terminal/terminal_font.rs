//! The pane's font: the family picked in Settings, else the user's Ghostty
//! `font-family`. Where that is not installed it is JetBrains Mono, which
//! Ghostty ships and this app embeds the same way.

use std::borrow::Cow;
use std::sync::Arc;

use gpui::{App, Font, FontFallbacks, FontFeatures, FontStyle, FontWeight, SharedString};

use super::config::TerminalSettings;
use crate::workspace_state::saved_workspace;

/// Bundled, so the sidebar's branch names have a monospaced face on every machine.
pub(crate) const EMBEDDED_FAMILY: &str = "JetBrains Mono";

pub(super) const EMBEDDED_REGULAR: &[u8] =
    include_bytes!("../../resources/fonts/JetBrainsMono-Regular.ttf");

/// Regular, bold, italic, then bold italic.
pub(crate) const EMBEDDED_FACES: [&[u8]; 4] = [
    EMBEDDED_REGULAR,
    include_bytes!("../../resources/fonts/JetBrainsMono-Bold.ttf"),
    include_bytes!("../../resources/fonts/JetBrainsMono-Italic.ttf"),
    include_bytes!("../../resources/fonts/JetBrainsMono-BoldItalic.ttf"),
];

/// Ghostty's limits for the font size keybinds: a step of 0 to 255 points,
/// and a size of 1 to 255.
const FONT_SIZE_STEPS: std::ops::RangeInclusive<f32> = 0.0..=255.0;
const FONT_SIZES: std::ops::RangeInclusive<f32> = 1.0..=255.0;

/// The terminal's font as Settings > Appearance has it saved.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ChosenFont {
    /// `None` for System monospace, which leaves the family to the Ghostty file.
    pub(crate) family: Option<String>,
    pub(crate) size: f32,
}

impl ChosenFont {
    pub(crate) fn saved(cx: &App) -> ChosenFont {
        let saved = saved_workspace(cx)
            .map(|workspace| workspace.appearance.clone())
            .unwrap_or_default();
        ChosenFont {
            family: saved.terminal_font_name,
            size: saved.terminal_font_size as f32,
        }
    }
}

/// A pane's size after `increase_font_size`, or `decrease_font_size` where
/// `is_increase` is false.
pub(crate) fn stepped_font_size(points: f32, step: f32, is_increase: bool) -> f32 {
    let step = step.clamp(*FONT_SIZE_STEPS.start(), *FONT_SIZE_STEPS.end());
    font_size_within_limits(if is_increase {
        points + step
    } else {
        points - step
    })
}

pub(crate) fn font_size_within_limits(points: f32) -> f32 {
    points.clamp(*FONT_SIZES.start(), *FONT_SIZES.end())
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
/// fill in characters it lacks. A chosen family stands in for all of them.
pub(crate) fn terminal_font(
    chosen: &ChosenFont,
    settings: &TerminalSettings,
    installed: &[String],
) -> Font {
    let families = chosen
        .family
        .as_ref()
        .map_or(settings.font_families.as_slice(), std::slice::from_ref);
    let available: Vec<&String> = families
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
        features: FontFeatures(Arc::new(settings.font_features.clone())),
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

    fn chosen(family: Option<&str>) -> ChosenFont {
        ChosenFont {
            family: family.map(str::to_owned),
            size: 13.0,
        }
    }

    fn configured(families: &[&str]) -> TerminalSettings {
        TerminalSettings {
            font_families: names(families),
            ..TerminalSettings::default()
        }
    }

    #[test]
    fn the_first_installed_family_draws_and_the_rest_fall_back() {
        let font = terminal_font(
            &chosen(None),
            &configured(&["Missing Mono", "Menlo", "Symbols"]),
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
    fn a_family_chosen_in_settings_leaves_none_of_the_files_as_a_fallback() {
        let installed = names(&["Menlo", "Monaco"]);
        let file = configured(&["Menlo"]);

        let picked = terminal_font(&chosen(Some("Monaco")), &file, &installed);
        let picked_and_gone = terminal_font(&chosen(Some("Gone Mono")), &file, &installed);

        assert_eq!(picked.family.as_ref(), "Monaco");
        assert!(picked.fallbacks.is_none());
        assert_eq!(picked_and_gone.family.as_ref(), EMBEDDED_FAMILY);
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
        let features = vec![("calt".to_owned(), 0), ("ss01".to_owned(), 1)];
        let settings = TerminalSettings {
            font_features: features.clone(),
            ..TerminalSettings::default()
        };
        let font = terminal_font(&chosen(Some("Menlo")), &settings, &names(&["Menlo"]));
        assert_eq!(font.features.tag_value_list(), features);
    }

    #[test]
    fn with_no_family_installed_the_embedded_one_draws() {
        let font = terminal_font(
            &chosen(None),
            &configured(&["Missing Mono"]),
            &names(&["Menlo"]),
        );
        assert_eq!(font.family.as_ref(), EMBEDDED_FAMILY);
        assert!(font.fallbacks.is_none());
    }
}
