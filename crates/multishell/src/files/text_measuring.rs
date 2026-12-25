//! How wide text is as a file's rows draw it.

use gpui::{Font, Hsla, ShapedLine, SharedString, TextRun, Window, px};

pub(super) fn measured_width(window: &Window, font: &Font, size: f32, text: &str) -> f32 {
    f32::from(shaped_line(window, font, size, text).width)
}

/// `text` laid out in one run of the file font, as a row draws it.
pub(super) fn shaped_line(window: &Window, font: &Font, size: f32, text: &str) -> ShapedLine {
    let run = TextRun {
        len: text.len(),
        font: font.clone(),
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window
        .text_system()
        .shape_line(SharedString::from(text.to_owned()), px(size), &[run], None)
}
