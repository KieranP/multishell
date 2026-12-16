//! The faces `font-style` and its siblings name, as GPUI finds a face by its
//! weight and slant alone.

use std::collections::HashMap;

use gpui::{App, FontStyle, FontWeight, Global};
use ttf_parser::{Face, Tag, name_id};

use super::terminal_font::installed_faces;

/// What to ask GPUI for to be given a face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct NamedFace {
    pub(super) weight: FontWeight,
    pub(super) style: FontStyle,
}

/// By family and name, `None` for one no installed font has or whose file is
/// still being looked for.
#[derive(Default)]
pub(super) struct KnownNamedFaces(HashMap<(String, String), Option<NamedFace>>);

impl Global for KnownNamedFaces {}

/// A face asked for the first time is looked for off the main thread, as every
/// font file installed is opened. Those observing `KnownNamedFaces` hear of it.
pub(super) fn named_face(family: &str, name: &str, cx: &mut App) -> Option<NamedFace> {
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
    let face = Face::parse(data, index).ok()?;
    let has_name = |id: u16| {
        face.names()
            .into_iter()
            .filter(|it| it.name_id == id)
            .filter_map(|it| it.to_string().or_else(|| plain_text(it.name)))
            .any(|it| it.eq_ignore_ascii_case(name))
    };
    if let Some(named) = varied_faces(&face).find(|it| has_name(it.name_id)) {
        return Some(asked_for(named.weight, named.is_slanted));
    }
    let own_name = if face
        .names()
        .into_iter()
        .any(|it| it.name_id == name_id::TYPOGRAPHIC_SUBFAMILY)
    {
        name_id::TYPOGRAPHIC_SUBFAMILY
    } else {
        name_id::SUBFAMILY
    };
    let weight = f32::from(face.weight().to_number());
    has_name(own_name).then(|| asked_for(weight, face.is_italic() || face.is_oblique()))
}

/// Menlo among others names its faces in Mac Roman alone, which the font
/// parser does not read and whose first half is ASCII.
fn plain_text(name: &[u8]) -> Option<String> {
    let text = str::from_utf8(name).ok()?;
    text.is_ascii().then(|| text.to_owned())
}

struct VariedFace {
    name_id: u16,
    weight: f32,
    is_slanted: bool,
}

/// The named instances of the `fvar` table, which the font parser leaves out.
fn varied_faces<'a>(face: &Face<'a>) -> impl Iterator<Item = VariedFace> + use<'a> {
    const AXES_OFFSET: usize = 4;
    const AXIS_COUNT: usize = 8;
    const AXIS_SIZE: usize = 10;
    const FACE_COUNT: usize = 12;
    const FACE_SIZE: usize = 14;
    const BYTES_BEFORE_PLACES: usize = 4;

    let table = face
        .raw_face()
        .table(Tag::from_bytes(b"fvar"))
        .unwrap_or_default();
    let size = move |at: usize| read_u16(table, at).map_or(0, usize::from);
    let first = size(AXES_OFFSET) + size(AXIS_COUNT) * size(AXIS_SIZE);
    let axes: Vec<Tag> = face.variation_axes().into_iter().map(|it| it.tag).collect();
    let own_weight = f32::from(face.weight().to_number());
    let is_italic = face.is_italic() || face.is_oblique();
    (0..size(FACE_COUNT)).filter_map(move |index| {
        let start = first + index * size(FACE_SIZE);
        let place = |tag: &[u8; 4]| {
            let axis = axes.iter().position(|it| *it == Tag::from_bytes(tag))?;
            read_fixed(table, start + BYTES_BEFORE_PLACES + axis * 4)
        };
        let leans = |tag| place(tag).is_some_and(|it| it != 0.0);
        Some(VariedFace {
            name_id: read_u16(table, start)?,
            weight: place(b"wght").unwrap_or(own_weight),
            is_slanted: is_italic || leans(b"ital") || leans(b"slnt"),
        })
    })
}

fn read_u16(table: &[u8], at: usize) -> Option<u16> {
    let bytes = table.get(at..at.checked_add(2)?)?;
    Some(u16::from_be_bytes(bytes.try_into().ok()?))
}

fn read_fixed(table: &[u8], at: usize) -> Option<f32> {
    let bytes = table.get(at..at.checked_add(4)?)?;
    Some(i32::from_be_bytes(bytes.try_into().ok()?) as f32 / 65536.0)
}

fn asked_for(weight: f32, is_slanted: bool) -> NamedFace {
    NamedFace {
        weight: FontWeight(if cfg!(target_os = "macos") {
            weight_on_a_mac(weight)
        } else {
            weight
        }),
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
    let (below, above) = (
        READ_AS[place.floor() as usize],
        READ_AS[place.ceil() as usize],
    );
    let read_as = below + (above - below) * place.fract();
    match read_as {
        ..400.0 => read_as + SLACK,
        400.0 => read_as,
        _ => read_as - SLACK,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
                    let face = Face::parse(data, index).ok()?;
                    Some(['a', 'm', 'W', '8'].map(|character| {
                        let glyph = face.glyph_index(character).unwrap();
                        let advance = f32::from(face.glyph_hor_advance(glyph).unwrap());
                        (advance / f32::from(face.units_per_em()) * 1000.0).round()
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
                let face = Face::parse(data, index).ok()?;
                let named = varied_faces(&face).find(|it| it.weight > 750.0)?;
                let name = face
                    .names()
                    .into_iter()
                    .find(|it| it.name_id == named.name_id)?
                    .to_string()?;
                face_in_file(data, index, &name).map(|found| (found, named.weight))
            })?
        });

        let (found, weight) = varying.expect("macOS ships a font that varies by weight");
        assert_eq!(found.weight, FontWeight(weight_on_a_mac(weight)));
    }

    #[test]
    fn an_embedded_face_is_found_by_name_whatever_its_case_and_an_unknown_one_is_not() {
        let bold = installed_face("JetBrains Mono", "bold").unwrap();

        assert!(bold.weight.0 > 600.0);
        assert_eq!(bold.style, FontStyle::Normal);
        assert_eq!(installed_face("JetBrains Mono", "Wobbly"), None);
        assert_eq!(installed_face("No Such Family", "Bold"), None);
    }
}
