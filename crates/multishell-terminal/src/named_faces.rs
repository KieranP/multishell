//! The faces `font-style` and its siblings name, as GPUI finds a face by its
//! weight and slant alone.

use std::collections::HashMap;

use gpui::{App, FontStyle, FontWeight, Global};
use multishell_ui::installed_faces::installed_faces;
use skrifa::attribute::Style;
use skrifa::instance::{LocationRef, Size};
use skrifa::string::StringId;
use skrifa::{FontRef, MetadataProvider, Tag};

/// What to ask GPUI for to be given a face, and the weight to find its file by.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NamedFace {
    pub(super) weight: FontWeight,
    pub(super) weight_in_file: FontWeight,
    pub(super) style: FontStyle,
}

/// By family and name, `None` for one no installed font has or whose file is
/// still being looked for.
#[derive(Default)]
pub struct KnownNamedFaces(HashMap<(String, String), Option<NamedFace>>);

impl Global for KnownNamedFaces {}

/// A face asked for the first time is looked for off the main thread, as every
/// font file installed is opened. Those observing `KnownNamedFaces` hear of it.
pub fn named_face(family: &str, name: &str, cx: &mut App) -> Option<NamedFace> {
    let wanted = (family.to_owned(), name.to_owned());
    if let Some(known) = cx.try_global::<KnownNamedFaces>()
        && let Some(face) = known.0.get(&wanted)
    {
        return *face;
    }
    cx.default_global::<KnownNamedFaces>()
        .0
        .insert(wanted.clone(), None);
    let finding = cx.background_executor().spawn({
        let (family, name) = wanted.clone();
        async move { installed_face(&family, &name) }
    });
    cx.spawn(async move |cx| {
        let found = finding.await;
        if found.is_some() {
            cx.update(|cx| {
                cx.default_global::<KnownNamedFaces>()
                    .0
                    .insert(wanted, found);
            });
        }
    })
    .detach();
    None
}

fn installed_face(family: &str, name: &str) -> Option<NamedFace> {
    let installed = installed_faces();
    installed
        .faces()
        .filter(|face| face.families.iter().any(|(it, _)| it == family))
        .find_map(|face| {
            installed.with_face_data(face.id, |data, index| face_in_file(data, index, name))?
        })
}

/// A file holds one face, and one that varies by weight more under the names
/// its designer gave them.
fn face_in_file(data: &[u8], index: u32, name: &str) -> Option<NamedFace> {
    let font = FontRef::from_index(data, index).ok()?;
    let has_name = |id: StringId| {
        font.localized_strings(id)
            .any(|it| it.to_string().eq_ignore_ascii_case(name))
    };
    if let Some(named) = varied_faces(&font).find(|it| has_name(it.name_id)) {
        return Some(asked_for(named.weight, named.is_slanted));
    }
    let has_typographic_name = font
        .localized_strings(StringId::TYPOGRAPHIC_SUBFAMILY_NAME)
        .next()
        .is_some();
    let own_name = if has_typographic_name {
        StringId::TYPOGRAPHIC_SUBFAMILY_NAME
    } else {
        StringId::SUBFAMILY_NAME
    };
    has_name(own_name).then(|| asked_for(font.attributes().weight.value(), is_slanted(&font)))
}

fn is_slanted(font: &FontRef<'_>) -> bool {
    font.attributes().style != Style::Normal
        || font
            .metrics(Size::unscaled(), LocationRef::default())
            .italic_angle
            != 0.0
}

struct VariedFace {
    name_id: StringId,
    weight: f32,
    is_slanted: bool,
}

fn varied_faces<'a>(font: &FontRef<'a>) -> impl Iterator<Item = VariedFace> + use<'a> {
    let axes = font.axes();
    let [weight, italic, slant] = [b"wght", b"ital", b"slnt"]
        .map(|tag| axes.get_by_tag(Tag::new(tag)).map(|axis| axis.index()));
    let own_weight = font.attributes().weight.value();
    let is_slanted = is_slanted(font);
    font.named_instances().iter().map(move |instance| {
        let place = |axis: Option<usize>| instance.user_coords().nth(axis?);
        let leans = |axis| place(axis).is_some_and(|it| it != 0.0);
        VariedFace {
            name_id: instance.subfamily_name_id(),
            weight: place(weight).unwrap_or(own_weight),
            is_slanted: is_slanted || leans(italic) || leans(slant),
        }
    })
}

fn asked_for(weight: f32, is_slanted: bool) -> NamedFace {
    NamedFace {
        weight: FontWeight(if cfg!(target_os = "macos") {
            weight_on_a_mac(weight)
        } else {
            weight
        }),
        weight_in_file: FontWeight(weight),
        style: if is_slanted {
            FontStyle::Italic
        } else {
            FontStyle::Normal
        },
    }
}

/// GPUI reads a face's weight from Core Text, whose scale puts Medium at 530
/// and ExtraBold at 780, and takes a heavier face over a nearer lighter one.
fn weight_on_a_mac(weight: f32) -> f32 {
    const READ_AS: [f32; 9] = [
        100.0, 150.0, 237.0, 400.0, 530.0, 600.0, 700.0, 780.0, 810.0,
    ];
    const SLACK: f32 = 5.0;
    let place = (weight / 100.0 - 1.0).clamp(0.0, 8.0);
    let read_as = |place: f32| READ_AS.get(place as usize).copied().unwrap_or(weight);
    let (below, above) = (read_as(place.floor()), read_as(place.ceil()));
    let read_as = below + (above - below) * place.fract();
    match read_as {
        ..400.0 => read_as + SLACK,
        400.0 => read_as,
        _ => read_as - SLACK,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use multishell_ui::fonts::EMBEDDED_FACES;
    use multishell_ui::installed_faces::read_installed_face;

    use super::*;
    use crate::config::{FaceStyle, FontSettings};
    use crate::terminal_font::{ChosenFont, face_key, terminal_fonts};

    #[cfg(target_os = "macos")]
    #[test]
    fn a_face_found_by_name_is_the_one_gpui_then_draws() {
        use gpui::{Font, PlatformTextSystem};
        use gpui_platform_apple::AppleTextSystem;

        let text_system = AppleTextSystem::new();
        for (family, name) in [
            ("Helvetica Neue", "Light"),
            ("Helvetica Neue", "UltraLight"),
            ("Helvetica Neue", "Medium"),
            ("Helvetica Neue", "bold italic"),
            ("Avenir Next", "Ultra Light"),
            ("Avenir Next", "Medium"),
            ("Avenir Next", "Demi Bold"),
            ("Avenir Next", "Heavy"),
            ("Menlo", "Bold"),
        ] {
            let face = installed_face(family, name).unwrap_or_else(|| panic!("no {name}"));
            let font_id = text_system
                .font_id(&Font {
                    family: family.into(),
                    features: gpui::FontFeatures::default(),
                    fallbacks: None,
                    weight: face.weight,
                    style: face.style,
                })
                .unwrap();
            let units = text_system.font_metrics(font_id).units_per_em as f32;
            let drawn = ['a', 'm', 'W', '8'].map(|character| {
                let glyph = text_system.glyph_for_char(font_id, character).unwrap();
                (text_system.advance(font_id, glyph).unwrap().width / units * 1000.0).round()
            });
            assert_eq!(drawn, advances_in_file(family, name), "{family} {name}");
        }
    }

    #[cfg(target_os = "macos")]
    fn advances_in_file(family: &str, name: &str) -> [f32; 4] {
        let installed = installed_faces();
        installed
            .faces()
            .filter(|face| face.families.iter().any(|(it, _)| it == family))
            .find_map(|info| {
                installed.with_face_data(info.id, |data, index| {
                    face_in_file(data, index, name)?;
                    let font = FontRef::from_index(data, index).ok()?;
                    let of_an_em = font.glyph_metrics(Size::new(1000.0), LocationRef::default());
                    Some(['a', 'm', 'W', '8'].map(|character| {
                        let glyph = font.charmap().map(character).unwrap();
                        of_an_em.advance_width(glyph).unwrap().round()
                    }))
                })?
            })
            .unwrap()
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_face_of_a_font_that_varies_is_found_by_the_name_its_designer_gave_it() {
        let installed = installed_faces();
        let varying = installed.faces().find_map(|info| {
            installed.with_face_data(info.id, |data, index| {
                let font = FontRef::from_index(data, index).ok()?;
                let named = varied_faces(&font).find(|it| it.weight > 750.0)?;
                let name = font.localized_strings(named.name_id).next()?.to_string();
                face_in_file(data, index, &name).map(|found| (found, named.weight))
            })?
        });

        let (found, weight) = varying.expect("macOS ships a font that varies by weight");
        assert_eq!(found.weight, FontWeight(weight_on_a_mac(weight)));
        assert_eq!(found.weight_in_file, FontWeight(weight));
    }

    fn face_of_weight(weight: u16, file: &'static [u8]) -> fontdb::FaceInfo {
        fontdb::FaceInfo {
            id: fontdb::ID::dummy(),
            source: fontdb::Source::Binary(Arc::new(file)),
            index: 0,
            families: vec![(FAMILY.to_owned(), fontdb::Language::English_UnitedStates)],
            post_script_name: String::new(),
            style: fontdb::Style::Normal,
            weight: fontdb::Weight(weight),
            stretch: fontdb::Stretch::Normal,
            monospaced: true,
        }
    }

    const FAMILY: &str = "Of Two Weights";

    #[test]
    fn a_named_faces_file_is_its_own_and_not_the_one_next_to_it_in_weight() {
        let [its_own, beside_it, ..] = EMBEDDED_FACES;
        let mut settings = FontSettings::default();
        settings.styles.regular = FaceStyle::Named("Its Own".to_owned());
        let chosen = ChosenFont {
            family: Some(FAMILY.to_owned()),
            size: 13.0,
        };
        for (weight, weight_beside_it) in [(300, 200), (500, 600)] {
            let mut installed = fontdb::Database::new();
            installed.push_face_info(face_of_weight(weight_beside_it, beside_it));
            installed.push_face_info(face_of_weight(weight, its_own));
            let named = |_: &str, _: &str| Some(asked_for(f32::from(weight), false));

            let fonts = terminal_fonts(&chosen, &settings, &[FAMILY.to_owned()], named);
            let wanted = face_key(&fonts.faces.regular);

            let is_its_own = read_installed_face(&installed, &wanted, |file, _| file == its_own);
            assert_eq!(is_its_own, Some(true), "{weight}");
        }
    }

    #[test]
    fn an_embedded_face_is_found_by_name_whatever_its_case_and_an_unknown_one_is_not() {
        let bold = installed_face("JetBrains Mono", "bold").unwrap();

        assert!(bold.weight.0 > 600.0);
        assert_eq!(bold.weight_in_file, FontWeight::BOLD);
        assert_eq!(bold.style, FontStyle::Normal);
        assert_eq!(installed_face("JetBrains Mono", "Wobbly"), None);
        assert_eq!(installed_face("No Such Family", "Bold"), None);
    }
}
