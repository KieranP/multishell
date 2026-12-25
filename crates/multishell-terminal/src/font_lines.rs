//! What a font's file says of its underline and strikethrough, which GPUI does
//! not pass on.

use std::collections::HashMap;

use gpui::{App, Global};
use multishell_ui::appearance::{EMBEDDED_FAMILY, EMBEDDED_REGULAR};
use multishell_ui::installed_faces::{FaceKey, installed_faces, read_installed_face};
use skrifa::instance::{LocationRef, Size};
use skrifa::metrics::Decoration;
use skrifa::{FontRef, MetadataProvider};

use super::terminal_font::{TerminalFont, face_key};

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
        let metrics = FontRef::from_index(data, index)
            .ok()?
            .metrics(Size::unscaled(), LocationRef::default());
        if metrics.units_per_em == 0 {
            return None;
        }
        let ems = |units: f32| units / f32::from(metrics.units_per_em);
        let read = |line: Option<Decoration>| match line {
            Some(line) if line.thickness != 0.0 => {
                (Some(ems(line.offset)), Some(ems(line.thickness)))
            }
            Some(line) if line.offset != 0.0 => (Some(ems(line.offset)), None),
            _ => (None, None),
        };
        let (underline_position, underline_thickness) = read(metrics.underline);
        let (strikethrough_position, strikethrough_thickness) = read(metrics.strikeout);
        Some(FontLines {
            underline_position,
            underline_thickness,
            strikethrough_position,
            strikethrough_thickness,
        })
    }
}

/// The default while a face's file is still being looked for.
#[derive(Default)]
struct KnownFontLines(HashMap<FaceKey, FontLines>);

impl Global for KnownFontLines {}

/// A face asked for the first time is looked for off the main thread, as
/// every font file installed is opened, and the windows redraw once it is found.
pub(crate) fn font_lines(font: &TerminalFont, cx: &mut App) -> FontLines {
    let key = face_key(font);
    let known = &mut cx.default_global::<KnownFontLines>().0;
    if let Some(lines) = known.get(&key) {
        return *lines;
    }
    if font.font.family == EMBEDDED_FAMILY {
        let lines = FontLines::of_file(EMBEDDED_REGULAR, 0).unwrap_or_default();
        known.insert(key, lines);
        return lines;
    }
    known.insert(key.clone(), FontLines::default());
    let wanted = key.clone();
    let finding = cx
        .background_executor()
        .spawn(async move { installed_lines(&wanted) });
    cx.spawn(async move |cx| {
        if let Some(lines) = finding.await {
            cx.update(|cx| {
                cx.default_global::<KnownFontLines>().0.insert(key, lines);
                cx.refresh_windows();
            });
        }
    })
    .detach();
    FontLines::default()
}

fn installed_lines(wanted: &FaceKey) -> Option<FontLines> {
    read_installed_face(&installed_faces(), wanted, FontLines::of_file)?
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
        let regular = |family| installed_lines(&face_key(&TerminalFont::regular_for_test(family)));
        assert!(regular("Menlo").is_some_and(|it| it.underline_thickness.is_some()));
        assert_eq!(regular("No Such Family"), None);
    }
}
