//! The pane's fonts: Settings' family, else the Ghostty file's, else JetBrains Mono, which
//! Ghostty ships and this app embeds too.

use std::ops::RangeInclusive;
use std::sync::Arc;

use gpui::{Font, FontFallbacks, FontFeatures, FontStyle, FontWeight, SharedString};
use icu_properties::CodePointSetData;
use icu_properties::props::EmojiPresentation;
use multishell_ui::fonts::{EMBEDDED_FACES, EMBEDDED_FAMILY};
use multishell_ui::installed_faces::FaceKey;
use multishell_ui::installed_families::installed_family;

use super::config::{ByFace, FaceStyle, FontSettings};
use super::named_faces::NamedFace;

/// Ghostty's fallback for icons. GPUI refuses a font with no `m`, so it is never
/// added to its own: `symbols` draws from it.
pub(super) const EMBEDDED_SYMBOLS: &[u8] =
    include_bytes!("../resources/fonts/SymbolsNerdFont-Regular.ttf");

/// The embedded face GPUI draws with when asked for one so heavy and slanted.
pub(super) fn embedded_face(weight: FontWeight, style: FontStyle) -> &'static [u8] {
    let [regular, bold, italic, bold_italic] = EMBEDDED_FACES;
    let is_upright = style == FontStyle::Normal;
    match (weight.0 > FontWeight::MEDIUM.0, is_upright) {
        (false, true) => regular,
        (true, true) => bold,
        (false, false) => italic,
        (true, false) => bold_italic,
    }
}

/// Ghostty's limits for the font size keybinds: a step of 0 to 255 points,
/// and a size of 1 to 255.
const FONT_SIZE_STEPS: RangeInclusive<f32> = 0.0..=255.0;
const FONT_SIZES: RangeInclusive<f32> = 1.0..=255.0;

/// The terminal's font as Settings > Appearance has it saved.
#[derive(Clone, Debug, PartialEq)]
pub struct ChosenFont {
    /// `None` for System monospace, which leaves the family to the Ghostty file.
    pub family: Option<String>,
    pub size: f32,
}

pub fn increased_font_size(points: f32, step: f32) -> f32 {
    font_size_within_limits(points + font_size_step_within_limits(step))
}

pub fn decreased_font_size(points: f32, step: f32) -> f32 {
    font_size_within_limits(points - font_size_step_within_limits(step))
}

fn font_size_step_within_limits(step: f32) -> f32 {
    step.clamp(*FONT_SIZE_STEPS.start(), *FONT_SIZE_STEPS.end())
}

pub fn font_size_within_limits(points: f32) -> f32 {
    points.clamp(*FONT_SIZES.start(), *FONT_SIZES.end())
}

/// A font as GPUI is asked for it, and the weight its file gives itself, which on a Mac GPUI
/// has on another scale.
#[derive(Clone, Debug, PartialEq)]
pub struct TerminalFont {
    pub font: Font,
    pub(super) weight_in_file: FontWeight,
}

#[cfg(test)]
impl TerminalFont {
    pub(super) fn regular_for_test(family: &str) -> TerminalFont {
        TerminalFont {
            font: gpui::font(family.to_owned()),
            weight_in_file: FontWeight::NORMAL,
        }
    }
}

/// What to find the file of `wanted` by.
pub(super) fn face_key(wanted: &TerminalFont) -> FaceKey {
    let Font { family, style, .. } = &wanted.font;
    FaceKey::new(family.clone(), wanted.weight_in_file, *style)
}

pub(super) fn is_emoji_by_default(character: char) -> bool {
    CodePointSetData::new::<EmojiPresentation>().contains(character)
}

/// The fonts a pane draws with, made once so that painting only picks one.
#[derive(Clone, Debug, PartialEq)]
pub struct TerminalFonts {
    pub faces: ByFace<TerminalFont>,
    /// The user named the embedded family, so it draws as any chosen one does.
    is_embedded_family_chosen: bool,
    /// In the user's order, where a later line wins. `None` for characters
    /// given a font that is not installed, which stay with the rest.
    code_point_fonts: Vec<(RangeInclusive<u32>, Option<TerminalFont>)>,
}

impl TerminalFonts {
    /// Whether `text` is a lone emoji and `font` the embedded one standing in
    /// for a chosen font, which Ghostty looks in only after the emoji font.
    pub(crate) fn puts_emoji_before(&self, font: &Font, text: &str) -> bool {
        if text.is_ascii() || self.is_embedded_family_chosen || font.family != EMBEDDED_FAMILY {
            return false;
        }
        let mut characters = text.chars();
        characters.next().is_some_and(is_emoji_by_default) && characters.next().is_none()
    }

    /// The font the user's `font-codepoint-map` gives the character `text`
    /// starts with.
    pub(crate) fn mapped(&self, text: &str) -> Option<&TerminalFont> {
        if self.code_point_fonts.is_empty() {
            return None;
        }
        let code_point = u32::from(text.chars().next()?);
        self.code_point_fonts
            .iter()
            .rev()
            .find(|(code_points, _)| code_points.contains(&code_point))?
            .1
            .as_ref()
    }
}

/// Every family `terminal_fonts` looks for among those installed.
pub fn wanted_families<'a>(chosen: &'a ChosenFont, settings: &'a FontSettings) -> Vec<&'a String> {
    let mapped = settings.code_point_fonts.iter().map(|it| &it.family);
    let ByFace {
        regular,
        bold,
        italic,
        bold_italic,
    } = &settings.families;
    match &chosen.family {
        Some(family) => mapped.chain([family]).collect(),
        None => mapped
            .chain([regular, bold, italic, bold_italic].into_iter().flatten())
            .collect(),
    }
}

/// The first family installed draws and the others fill in what it lacks; a chosen one stands in
/// for them all. `face_named` finds a family's face by the name a style gives.
pub fn terminal_fonts(
    chosen: &ChosenFont,
    settings: &FontSettings,
    installed: &[String],
    mut face_named: impl FnMut(&str, &str) -> Option<NamedFace>,
) -> TerminalFonts {
    let features = FontFeatures(Arc::new(settings.features.clone()));
    let font = |families: &[&String], face: NamedFace| TerminalFont {
        font: Font {
            family: families
                .first()
                .map_or(SharedString::from(EMBEDDED_FAMILY), |family| {
                    SharedString::from((*family).clone())
                }),
            features: features.clone(),
            fallbacks: families
                .get(1..)
                .filter(|rest| !rest.is_empty())
                .map(|rest| {
                    FontFallbacks::from_fonts(rest.iter().map(|it| (*it).clone()).collect())
                }),
            weight: face.weight,
            style: face.style,
        },
        weight_in_file: face.weight_in_file,
    };
    let of_weight = |weight, style| NamedFace {
        weight,
        weight_in_file: weight,
        style,
    };
    let regular_face = of_weight(FontWeight::NORMAL, FontStyle::Normal);
    let available = |families: &'_ [String]| -> Vec<String> {
        families
            .iter()
            .filter_map(|family| installed_family(family, installed))
            .cloned()
            .collect()
    };
    let regular_families = available(
        chosen
            .family
            .as_ref()
            .map_or(settings.families.regular.as_slice(), std::slice::from_ref),
    );
    let mut face = |own: &[String], face_style: &FaceStyle, usual: NamedFace| {
        let own = match chosen.family {
            Some(_) => Vec::new(),
            None => available(own),
        };
        let families: Vec<&String> = own.iter().chain(&regular_families).collect();
        let face = match (face_style, families.first()) {
            (FaceStyle::Named(name), Some(family)) => {
                face_named(family, name).unwrap_or(regular_face)
            }
            _ => usual,
        };
        font(&families, face)
    };
    let (families, styles) = (&settings.families, &settings.styles);
    let regular = face(&[], &styles.regular, regular_face);
    let mut styled = |own: &[String], face_style: &FaceStyle, usual| match face_style {
        FaceStyle::Disabled => regular.clone(),
        _ => face(own, face_style, usual),
    };
    let bold = styled(
        &families.bold,
        &styles.bold,
        of_weight(FontWeight::BOLD, FontStyle::Normal),
    );
    let italic = styled(
        &families.italic,
        &styles.italic,
        of_weight(FontWeight::NORMAL, FontStyle::Italic),
    );
    let bold_italic = styled(
        &families.bold_italic,
        &styles.bold_italic,
        of_weight(FontWeight::BOLD, FontStyle::Italic),
    );
    let code_point_fonts = settings
        .code_point_fonts
        .iter()
        .map(|it| {
            let font =
                installed_family(&it.family, installed).map(|family| font(&[family], regular_face));
            (it.code_points.clone(), font)
        })
        .collect();
    TerminalFonts {
        faces: ByFace {
            regular,
            bold,
            italic,
            bold_italic,
        },
        is_embedded_family_chosen: regular_families.iter().any(|it| it == EMBEDDED_FAMILY),
        code_point_fonts,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::CodePointFont;

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    fn chosen(family: Option<&str>) -> ChosenFont {
        ChosenFont {
            family: family.map(str::to_owned),
            size: 13.0,
        }
    }

    fn configured(families: &[&str]) -> FontSettings {
        FontSettings {
            families: ByFace {
                regular: names(families),
                ..ByFace::default()
            },
            ..FontSettings::default()
        }
    }

    fn no_face(_: &str, _: &str) -> Option<NamedFace> {
        None
    }

    fn regular_font(chosen: &ChosenFont, settings: &FontSettings, installed: &[String]) -> Font {
        terminal_fonts(chosen, settings, installed, no_face)
            .faces
            .regular
            .font
    }

    fn fallbacks(font: &Font) -> Vec<String> {
        font.fallbacks
            .as_ref()
            .map(|fallbacks| fallbacks.fallback_list().to_vec())
            .unwrap_or_default()
    }

    #[test]
    fn a_family_named_in_another_case_draws_under_its_installed_name() {
        let mut settings = configured(&["menlo", "SYMBOLS"]);
        settings.families.bold = names(&["MONACO"]);
        settings.families.italic = names(&["ÉTOILE mono"]);
        settings.code_point_fonts = vec![CodePointFont {
            code_points: 0x2500..=0x257f,
            family: "symbols".to_owned(),
        }];
        let installed = names(&["Menlo", "Monaco", "Symbols", "Étoile Mono"]);

        let fonts = terminal_fonts(&chosen(None), &settings, &installed, no_face);

        let regular = &fonts.faces.regular.font;
        assert_eq!(regular.family.as_ref(), "Menlo");
        assert_eq!(fallbacks(regular), ["Symbols"]);
        assert_eq!(fonts.faces.bold.font.family.as_ref(), "Monaco");
        assert_eq!(fonts.faces.italic.font.family.as_ref(), "Étoile Mono");
        let mapped = fonts.mapped("─").unwrap();
        assert_eq!(mapped.font.family.as_ref(), "Symbols");
    }

    #[test]
    fn a_family_installed_in_two_cases_is_the_one_spelled_as_named() {
        let installed = names(&["MENLO", "Menlo"]);

        let font = regular_font(&chosen(None), &configured(&["Menlo"]), &installed);

        assert_eq!(font.family.as_ref(), "Menlo");
    }

    #[test]
    fn a_styles_own_family_draws_it_with_the_regular_ones_behind_and_one_not_installed_does_not() {
        let mut settings = configured(&["Menlo", "Symbols"]);
        settings.families.bold = names(&["Monaco"]);
        settings.families.italic = names(&["Missing Mono"]);
        let installed = names(&["Menlo", "Monaco", "Symbols"]);

        let faces = terminal_fonts(&chosen(None), &settings, &installed, no_face).faces;

        assert_eq!(faces.bold.font.family.as_ref(), "Monaco");
        assert_eq!(fallbacks(&faces.bold.font), ["Menlo", "Symbols"]);
        assert_eq!(faces.bold.font.weight, FontWeight::BOLD);
        assert_eq!(faces.italic.font.family.as_ref(), "Menlo");
        assert_eq!(faces.italic.font.style, FontStyle::Italic);
        assert_eq!(faces.bold_italic.font.family.as_ref(), "Menlo");
    }

    #[test]
    fn a_family_chosen_in_settings_draws_every_style() {
        let mut settings = configured(&["Menlo"]);
        settings.families.bold = names(&["Monaco"]);
        let installed = names(&["Menlo", "Monaco", "Courier"]);

        let picked = chosen(Some("Courier"));
        let faces = terminal_fonts(&picked, &settings, &installed, no_face).faces;

        assert_eq!(faces.bold.font.family.as_ref(), "Courier");
        assert_eq!(fallbacks(&faces.bold.font), [""; 0]);
    }

    #[test]
    fn a_style_turned_off_is_the_regular_face_and_a_named_one_the_face_of_that_name() {
        let mut settings = configured(&["Menlo"]);
        settings.styles = ByFace {
            regular: FaceStyle::Named("Light".to_owned()),
            bold: FaceStyle::Named("Heavy".to_owned()),
            italic: FaceStyle::Disabled,
            bold_italic: FaceStyle::Named("Wobbly".to_owned()),
        };
        let weigh = |family: &str, name: &str| {
            assert_eq!(family, "Menlo");
            let weight = match name {
                "Light" => FontWeight::LIGHT,
                "Heavy" => FontWeight::BLACK,
                _ => return None,
            };
            Some(NamedFace {
                weight,
                weight_in_file: weight,
                style: FontStyle::Normal,
            })
        };

        let faces = terminal_fonts(&chosen(None), &settings, &names(&["Menlo"]), weigh).faces;

        assert_eq!(faces.regular.font.weight, FontWeight::LIGHT);
        assert_eq!(faces.bold.font.weight, FontWeight::BLACK);
        assert_eq!(faces.italic, faces.regular);
        assert_eq!(faces.bold_italic.font.weight, FontWeight::NORMAL);
    }

    #[test]
    fn a_named_face_is_not_looked_for_in_the_font_this_app_falls_back_to() {
        let mut settings = configured(&["Missing Mono"]);
        settings.styles.bold = FaceStyle::Named("Heavy".to_owned());
        let unasked = |_: &str, _: &str| panic!("looked for a face");

        let faces = terminal_fonts(&chosen(None), &settings, &names(&["Menlo"]), unasked).faces;

        assert_eq!(faces.bold.font.family.as_ref(), EMBEDDED_FAMILY);
        assert_eq!(faces.bold.font.weight, FontWeight::BOLD);
    }

    #[test]
    fn the_last_line_to_map_a_character_wins_even_where_its_font_is_not_installed() {
        let map = |code_points, family: &str| CodePointFont {
            code_points,
            family: family.to_owned(),
        };
        let settings = FontSettings {
            code_point_fonts: vec![
                map(0x30..=0x39, "Monaco"),
                map(0x35..=0x35, "Symbols"),
                map(0x36..=0x36, "Missing Mono"),
            ],
            ..FontSettings::default()
        };
        let installed = names(&["Monaco", "Symbols"]);

        let fonts = terminal_fonts(&chosen(None), &settings, &installed, no_face);

        let family = |text| fonts.mapped(text).map(|it| it.font.family.to_string());
        assert_eq!(family("0\u{301}").as_deref(), Some("Monaco"));
        assert_eq!(family("5").as_deref(), Some("Symbols"));
        assert_eq!((family("6"), family("a")), (None, None));
    }

    #[test]
    fn a_lone_emoji_goes_before_the_embedded_font_unless_the_user_chose_that_font() {
        let installed = names(&[EMBEDDED_FAMILY, "Menlo"]);
        let is_emoji_first = |settings: &FontSettings, text| {
            let fonts = terminal_fonts(&chosen(None), settings, &installed, no_face);
            fonts.puts_emoji_before(&fonts.faces.bold.font, text)
        };

        let unset = configured(&[]);
        assert!(is_emoji_first(&unset, "⚡"));
        for text in ["a", "→", "⚠", "⚡\u{fe0e}", "⚡\u{301}"] {
            assert!(!is_emoji_first(&unset, text), "{text}");
        }
        assert!(!is_emoji_first(&configured(&[EMBEDDED_FAMILY]), "⚡"));
        assert!(!is_emoji_first(&configured(&["Menlo"]), "⚡"));
    }

    #[test]
    fn the_first_installed_family_draws_and_the_rest_fall_back() {
        let font = regular_font(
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

        let picked = regular_font(&chosen(Some("Monaco")), &file, &installed);
        let picked_and_gone = regular_font(&chosen(Some("Gone Mono")), &file, &installed);

        assert_eq!(picked.family.as_ref(), "Monaco");
        assert!(picked.fallbacks.is_none());
        assert_eq!(picked_and_gone.family.as_ref(), EMBEDDED_FAMILY);
    }

    #[test]
    fn the_font_size_keys_step_by_their_amount_within_ghosttys_limits() {
        assert_eq!(increased_font_size(13.0, 1.0), 14.0);
        assert_eq!(decreased_font_size(13.0, 2.5), 10.5);
        assert_eq!(decreased_font_size(2.0, 5.0), 1.0);
        assert_eq!(increased_font_size(250.0, 10.0), 255.0);
        assert_eq!(increased_font_size(13.0, -4.0), 13.0);
    }

    #[test]
    fn the_users_font_features_shape_the_panes_text() {
        let features = vec![("calt".to_owned(), 0), ("ss01".to_owned(), 1)];
        let settings = FontSettings {
            features: features.clone(),
            ..FontSettings::default()
        };
        let font = regular_font(&chosen(Some("Menlo")), &settings, &names(&["Menlo"]));
        assert_eq!(font.features.tag_value_list(), features);
    }

    #[test]
    fn with_no_family_installed_the_embedded_one_draws() {
        let font = regular_font(
            &chosen(None),
            &configured(&["Missing Mono"]),
            &names(&["Menlo"]),
        );
        assert_eq!(font.family.as_ref(), EMBEDDED_FAMILY);
        assert!(font.fallbacks.is_none());
    }
}
