//! The files of the fonts a user chose, read for the shapes of their symbols.

use std::collections::HashMap;

use gpui::{App, Global};
use multishell_ui::appearance::EMBEDDED_FAMILY;
use multishell_ui::installed_faces::{FaceKey, installed_faces, read_installed_face};

use super::glyph_outline::FaceData;
use crate::terminal_font::{TerminalFont, embedded_face, face_key};

/// Files for Chinese and the like run to a hundred megabytes, for few symbols.
const LARGEST_FILE_KEPT: usize = 16 << 20;

struct FontFile {
    data: Vec<u8>,
    index: u32,
}

#[derive(Default)]
pub(crate) struct SymbolFontFiles {
    /// `None` for one being read, not found or too large.
    files: HashMap<FaceKey, Option<FontFile>>,
    reads_done: usize,
}

impl Global for SymbolFontFiles {}

impl SymbolFontFiles {
    /// Goes up as files are read, when what was drawn without it is stale.
    pub(super) fn reads_done(&self) -> usize {
        self.reads_done
    }

    pub(super) fn face(&self, font: &TerminalFont) -> Option<FaceData<'_>> {
        if font.font.family == EMBEDDED_FAMILY {
            let file = embedded_face(font.font.weight, font.font.style);
            return Some(FaceData { file, index: 0 });
        }
        let file = self.files.get(&face_key(font))?.as_ref()?;
        Some(FaceData {
            file: &file.data,
            index: file.index,
        })
    }

    pub(super) fn is_asked_for(&self, font: &TerminalFont) -> bool {
        font.font.family == EMBEDDED_FAMILY || self.files.contains_key(&face_key(font))
    }

    #[cfg(test)]
    pub(super) fn add_for_test(&mut self, font: &TerminalFont, data: &[u8]) {
        let file = FontFile {
            data: data.to_vec(),
            index: 0,
        };
        self.files.insert(face_key(font), Some(file));
        self.reads_done += 1;
    }
}

/// Reads `fonts` off the main thread, as every font file installed is opened,
/// and redraws the windows once any is found.
pub(crate) fn read_symbol_fonts(fonts: Vec<TerminalFont>, cx: &mut App) {
    if fonts.is_empty() {
        return;
    }
    let known = cx.default_global::<SymbolFontFiles>();
    let mut wanted = Vec::new();
    for font in fonts.iter().filter(|it| it.font.family != EMBEDDED_FAMILY) {
        let key = face_key(font);
        if !known.files.contains_key(&key) {
            known.files.insert(key.clone(), None);
            wanted.push(key);
        }
    }
    if wanted.is_empty() {
        return;
    }
    let reading = cx.background_executor().spawn(async move { found(wanted) });
    cx.spawn(async move |cx| {
        let found = reading.await;
        if found.is_empty() {
            return;
        }
        cx.update(|cx| {
            let known = cx.default_global::<SymbolFontFiles>();
            for (key, file) in found {
                known.files.insert(key, Some(file));
            }
            known.reads_done += 1;
            cx.refresh_windows();
        });
    })
    .detach();
}

fn found(wanted: Vec<FaceKey>) -> Vec<(FaceKey, FontFile)> {
    let installed = installed_faces();
    let kept = |data: &[u8], index| {
        (data.len() <= LARGEST_FILE_KEPT).then(|| FontFile {
            data: data.to_vec(),
            index,
        })
    };
    wanted
        .into_iter()
        .filter_map(|key| {
            let file = read_installed_face(&installed, &key, kept).flatten()?;
            Some((key, file))
        })
        .collect()
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn an_installed_fonts_file_is_read_and_one_not_installed_is_passed_over() {
        let wanted =
            ["Menlo", "No Such Family"].map(|it| face_key(&TerminalFont::regular_for_test(it)));

        let read: Vec<FaceKey> = found(wanted.to_vec())
            .into_iter()
            .map(|(key, _)| key)
            .collect();

        assert_eq!(read, wanted[..1]);
    }
}
