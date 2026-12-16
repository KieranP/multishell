//! What a tab's Rendered page is made from: the file's text, how it is read, and the theme's
//! colours and the file font it is drawn in.

use std::sync::Arc;

use gpui::{App, Hsla, Rgba};
use multishell_rendered_page::{PageColor, PageColors, PageStyle, markdown_page, svg_page};

use super::diff_rows::{DiffRow, FileRows, RowKind};
use super::diff_view::RowColors;
use super::file_font;
use crate::appearance::{Appearance, MONOSPACED_FAMILY};
use crate::terminal::EMBEDDED_FAMILY;
use crate::theme::{FileColorKey, InterfaceColorKey, InterfaceSection, Theme};

/// What a file's name says its Rendered side is drawn as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RenderedFileKind {
    Markdown,
    Svg,
}

impl RenderedFileKind {
    pub(super) fn of(path: &str) -> Option<RenderedFileKind> {
        let name = path.rsplit('/').next().unwrap_or(path);
        let (_, extension) = name.rsplit_once('.')?;
        match extension.to_ascii_lowercase().as_str() {
            "markdown" | "md" => Some(RenderedFileKind::Markdown),
            "svg" => Some(RenderedFileKind::Svg),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct PageSource {
    pub(super) kind: RenderedFileKind,
    pub(super) text: Arc<str>,
    pub(super) style: PageStyle,
}

impl PageSource {
    /// Blocking: a Markdown file is parsed and its code blocks coloured here.
    pub(super) fn html(&self) -> String {
        match self.kind {
            RenderedFileKind::Markdown => markdown_page(&self.text, &self.style),
            RenderedFileKind::Svg => svg_page(&self.text, &self.style),
        }
    }
}

pub(super) fn is_on_disk(row: &DiffRow) -> bool {
    row.kind != RowKind::Removed
}

pub(super) fn text_on_disk(rows: &FileRows) -> Arc<str> {
    let lines: Vec<&str> = rows
        .unified
        .iter()
        .filter(|row| is_on_disk(row))
        .map(DiffRow::line)
        .collect();
    lines.join("\n").into()
}

pub(super) fn page_style(cx: &App) -> PageStyle {
    let theme = cx.global::<Appearance>().theme;
    let (family, size) = file_font(cx);
    let rows = RowColors::of(theme);
    PageStyle::new(
        page_colors(theme),
        |role| page_color(rows.role(role)),
        page_code_family(&family),
        size,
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

/// `None` for the system's own, which a stylesheet names otherwise than GPUI does.
fn page_code_family(family: &str) -> Option<&str> {
    (family != MONOSPACED_FAMILY || family == EMBEDDED_FAMILY).then_some(family)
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
    use super::*;

    #[test]
    fn markdown_and_svg_files_are_drawn_whatever_the_case_of_their_names() {
        use RenderedFileKind::{Markdown, Svg};
        for (path, kind) in [
            ("README.md", Some(Markdown)),
            ("docs/Guide.MARKDOWN", Some(Markdown)),
            ("art/logo.SVG", Some(Svg)),
            ("src/main.rs", None),
            ("docs.md/notes.txt", None),
            ("md", None),
        ] {
            assert_eq!(RenderedFileKind::of(path), kind, "{path}");
        }
    }

    #[test]
    fn a_themes_colour_reaches_the_page_unchanged() {
        for level in 0..=255 {
            let color = crate::theme::Rgb::with_alpha(level, 255 - level, level / 2, level);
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
        assert_eq!(page_code_family("Menlo"), Some("Menlo"));
        assert_eq!(page_code_family(EMBEDDED_FAMILY), Some(EMBEDDED_FAMILY));
        if MONOSPACED_FAMILY != EMBEDDED_FAMILY {
            assert_eq!(page_code_family(MONOSPACED_FAMILY), None);
        }
    }
}
