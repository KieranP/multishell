//! One line's drawn width, for a view that decides what fits before it lays
//! the line out.

use std::sync::Arc;

use gpui::{Font, FontFeatures, FontWeight, Hsla, SharedString, TextRun, Window, font, px};

use crate::appearance::MONOSPACED_FAMILY;

/// The face a measured line is drawn in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextFace {
    Interface(FontWeight),
    /// The interface face with `tabular_digits`.
    InterfaceDigits(FontWeight),
    Monospaced,
}

/// Every digit as wide as any other, so a count that changes moves nothing.
pub fn tabular_digits() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".to_owned(), 1)]))
}

pub(crate) const WORD_JOINER: char = '\u{2060}';

/// `name` kept to one line of wrapping text where `fits` says one holds it;
/// a wider one breaks at its slashes and hyphens, not between two letters.
pub fn wrapping_name(name: &str, fits: impl Fn(&str) -> bool) -> String {
    if !fits(name) {
        return name.to_owned();
    }
    name.chars()
        .flat_map(|it| [Some(it), matches!(it, '/' | '-').then_some(WORD_JOINER)])
        .flatten()
        .collect()
}

/// Measures one line of text: its text, face and size.
pub type TextWidth<'a> = &'a dyn Fn(&str, TextFace, f32) -> f32;

/// The least room a line of `size` text is cut down to; with less it says too
/// little to be worth drawing.
pub fn truncated_line_floor(size: f32) -> f32 {
    size * 3.0
}

/// A measure in `window`'s text system, the interface face being `ui_font_family`.
pub fn line_width_in(
    window: &Window,
    ui_font_family: SharedString,
) -> impl Fn(&str, TextFace, f32) -> f32 + 'static {
    let text_system = window.text_system().clone();
    move |text: &str, face: TextFace, size: f32| {
        let font = match face {
            TextFace::Interface(weight) => Font {
                weight,
                ..font(ui_font_family.clone())
            },
            TextFace::InterfaceDigits(weight) => Font {
                weight,
                features: tabular_digits(),
                ..font(ui_font_family.clone())
            },
            TextFace::Monospaced => font(MONOSPACED_FAMILY),
        };
        let run = TextRun {
            len: text.len(),
            font,
            color: Hsla::default(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line =
            text_system.shape_line(SharedString::from(text.to_owned()), px(size), &[run], None);
        f32::from(line.width)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_that_fits_a_line_is_kept_whole_and_a_wider_one_may_break() {
        assert_eq!(
            wrapping_name("fix/login-v2", |_| true),
            "fix/\u{2060}login-\u{2060}v2"
        );
        assert_eq!(wrapping_name("fix/login-v2", |_| false), "fix/login-v2");
    }
}
