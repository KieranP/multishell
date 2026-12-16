//! What a font's file says of its underline and strikethrough, which GPUI does
//! not pass on.

use std::collections::HashMap;

use gpui::{App, Global, SharedString};
use ttf_parser::Face;

use super::terminal_font::{EMBEDDED_FAMILY, EMBEDDED_REGULAR};

/// What a font file says of its lines: the top of each up from the baseline,
/// and how thick it is, in ems. `None` is for a file that does not say.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct FontLines {
    pub(super) underline_position: Option<f32>,
    pub(super) underline_thickness: Option<f32>,
    pub(super) strikethrough_position: Option<f32>,
    pub(super) strikethrough_thickness: Option<f32>,
}

impl FontLines {
    fn of_file(data: &[u8], index: u32) -> Option<FontLines> {
        let face = Face::parse(data, index).ok()?;
        let ems = |units: i16| f32::from(units) / f32::from(face.units_per_em());
        let read = |line: Option<ttf_parser::LineMetrics>| match line {
            Some(line) if line.thickness != 0 => {
                (Some(ems(line.position)), Some(ems(line.thickness)))
            }
            Some(line) if line.position != 0 => (Some(ems(line.position)), None),
            _ => (None, None),
        };
        let (underline_position, underline_thickness) = read(face.underline_metrics());
        let (strikethrough_position, strikethrough_thickness) = read(face.strikeout_metrics());
        Some(FontLines {
            underline_position,
            underline_thickness,
            strikethrough_position,
            strikethrough_thickness,
        })
    }
}

/// By family, the default while its file is still being looked for.
#[derive(Default)]
struct KnownFontLines(HashMap<SharedString, FontLines>);

impl Global for KnownFontLines {}

/// A family asked for the first time is looked for off the main thread, as
/// every font file installed is opened, and the windows redraw once it is found.
pub(crate) fn font_lines(family: &SharedString, cx: &mut App) -> FontLines {
    let known = &mut cx.default_global::<KnownFontLines>().0;
    if let Some(lines) = known.get(family) {
        return *lines;
    }
    if family == EMBEDDED_FAMILY {
        let lines = FontLines::of_file(EMBEDDED_REGULAR, 0).unwrap_or_default();
        known.insert(family.clone(), lines);
        return lines;
    }
    known.insert(family.clone(), FontLines::default());
    let wanted = family.clone();
    let finding = cx
        .background_executor()
        .spawn(async move { installed_lines(&wanted) });
    let family = family.clone();
    cx.spawn(async move |cx| {
        if let Some(lines) = finding.await {
            cx.update(|cx| {
                cx.default_global::<KnownFontLines>()
                    .0
                    .insert(family, lines);
                cx.refresh_windows();
            });
        }
    })
    .detach();
    FontLines::default()
}

fn installed_lines(family: &str) -> Option<FontLines> {
    let mut installed = fontdb::Database::new();
    installed.load_system_fonts();
    let regular = installed.query(&fontdb::Query {
        families: &[fontdb::Family::Name(family)],
        ..fontdb::Query::default()
    })?;
    installed.with_face_data(regular, FontLines::of_file)?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_embedded_fonts_file_says_where_its_lines_go() {
        let lines = FontLines::of_file(EMBEDDED_REGULAR, 0).unwrap();

        assert_eq!(lines.underline_position, Some(-0.155));
        assert_eq!(lines.underline_thickness, Some(0.05));
        assert_eq!(lines.strikethrough_thickness, Some(0.05));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn an_installed_familys_lines_are_read_from_its_file_and_a_missing_ones_are_not() {
        assert!(installed_lines("Menlo").is_some_and(|it| it.underline_thickness.is_some()));
        assert_eq!(installed_lines("No Such Family"), None);
    }
}
