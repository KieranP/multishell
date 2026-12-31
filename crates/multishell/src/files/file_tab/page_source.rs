//! What a tab's Rendered page is made from: the file's text, how it is read, and the theme's
//! colours and the file font it is drawn in.

use std::sync::Arc;

use gpui::{App, Hsla, Rgba};
use multishell_core::model::review_comment::DiffSide;
use multishell_ui::appearance::Appearance;
use multishell_ui::fonts::{EMBEDDED_FACES, EMBEDDED_FAMILY, MONOSPACED_FAMILY};
use multishell_ui::theme::{FileColorKey, InterfaceColorKey, InterfaceSection, Theme};
#[cfg(any(target_os = "linux", test))]
use multishell_webview::BrowserPage;
#[cfg(target_os = "macos")]
use multishell_webview::window_page;
use multishell_webview::{
    CodeFace, CodeFamily, CodeFont, PageColor, PageColors, PageKind, PageStyle,
};

use super::super::diff::diff_rows::{DiffRow, FileRows};
use super::super::file_font;
use super::super::row_colors::RowColors;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct PageSource {
    pub(super) kind: PageKind,
    pub(super) text: Arc<str>,
    pub(super) style: PageStyle,
}

impl PageSource {
    /// Blocking: a Markdown file is parsed and its code blocks coloured here.
    #[cfg(target_os = "macos")]
    pub(super) fn html(&self) -> String {
        window_page(self.kind, &self.text, &self.style)
    }

    /// The page of the file at `path`, from the worktree's root. Blocking: the same is done here.
    #[cfg(any(target_os = "linux", test))]
    pub(super) fn browser_page(self, path: String) -> BrowserPage {
        BrowserPage::new(self.kind, &self.text, path, self.style)
    }
}

pub(super) fn text_on_disk(rows: &FileRows) -> Arc<str> {
    let lines: Vec<&str> = rows
        .unified
        .iter()
        .filter(|row| row.is_on(DiffSide::OnDisk))
        .map(DiffRow::line)
        .collect();
    lines.join("\n").into()
}

pub(super) fn page_style(cx: &App) -> PageStyle {
    let theme = cx.global::<Appearance>().theme;
    let (font, size) = file_font(cx);
    let rows = RowColors::of(theme);
    PageStyle::new(
        page_colors(theme),
        |role| page_color(rows.role(role)),
        CodeFont {
            family: page_code_family(&font.family),
            joins_signs: font.features.is_calt_enabled() != Some(false),
            size,
        },
    )
}

fn page_colors(theme: &Theme) -> PageColors {
    let file = |key| page_color(theme.file_color(key));
    PageColors {
        background: file(FileColorKey::Background),
        code_background: file(FileColorKey::PaddingBackground),
        divider: file(FileColorKey::Divider),
        faint_text: file(FileColorKey::LineNumber),
        find_match: file(FileColorKey::FindMatch),
        link: page_color(
            theme.interface_color(InterfaceColorKey::Accent, InterfaceSection::Header),
        ),
        selection_background: file(FileColorKey::SelectionBackground),
        text: file(FileColorKey::Text),
    }
}

/// The bundled font goes with the page, as neither a browser nor a web view's own process has it.
fn page_code_family(family: &str) -> CodeFamily<'_> {
    const FACES: [CodeFace; 4] = [
        face(EMBEDDED_FACES[0], false, false),
        face(EMBEDDED_FACES[1], true, false),
        face(EMBEDDED_FACES[2], false, true),
        face(EMBEDDED_FACES[3], true, true),
    ];
    // Linux's own code font is the bundled one, so that is asked first.
    if family == EMBEDDED_FAMILY {
        CodeFamily::Bundled(family, &FACES)
    } else if family == MONOSPACED_FAMILY {
        CodeFamily::System
    } else {
        CodeFamily::Installed(family)
    }
}

const fn face(truetype: &'static [u8], is_bold: bool, is_italic: bool) -> CodeFace {
    CodeFace {
        is_bold,
        is_italic,
        truetype,
    }
}

fn page_color(color: Hsla) -> PageColor {
    let Rgba { r, g, b, a } = color.into();
    let channel = |value: f32| (value * 255.0).round() as u8;
    PageColor {
        red: channel(r),
        green: channel(g),
        blue: channel(b),
        alpha: channel(a),
    }
}

#[cfg(test)]
mod tests {
    use skrifa::attribute::{Style, Weight};
    use skrifa::{FontRef, MetadataProvider};

    use super::*;

    #[test]
    fn a_themes_colour_reaches_the_page_unchanged() {
        for level in 0..=255 {
            let color = multishell_ui::theme::Rgb::with_alpha(level, 255 - level, level / 2, level);
            assert_eq!(
                page_color(color.into()),
                PageColor {
                    red: level,
                    green: 255 - level,
                    blue: level / 2,
                    alpha: level,
                }
            );
        }
    }

    #[test]
    fn a_chosen_font_is_named_to_the_page_and_the_systems_own_is_not() {
        assert_eq!(page_code_family("Menlo"), CodeFamily::Installed("Menlo"));
        if MONOSPACED_FAMILY != EMBEDDED_FAMILY {
            assert_eq!(page_code_family(MONOSPACED_FAMILY), CodeFamily::System);
        }
    }

    #[test]
    fn the_bundled_fonts_faces_go_with_a_page_each_as_what_it_is() {
        let CodeFamily::Bundled(EMBEDDED_FAMILY, faces) = page_code_family(EMBEDDED_FAMILY) else {
            panic!("the bundled font goes in no page");
        };
        for face in faces {
            let read = FontRef::from_index(face.truetype, 0).unwrap().attributes();
            assert_eq!(
                (read.weight == Weight::BOLD, read.style == Style::Italic),
                (face.is_bold, face.is_italic)
            );
        }
        assert_eq!(faces.len(), EMBEDDED_FACES.len());
    }
}
