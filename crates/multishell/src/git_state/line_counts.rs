//! A change's `+N −N`, as a file's row, a bar and a header draw it.

use gpui::{Div, Hsla, SharedString, div, prelude::*, px};
use multishell_ui::appearance::MONOSPACED_FAMILY;
use multishell_ui::text_width::{TextFace, TextWidth};
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};

use super::line_count_words;

const SIDE_GAP: f32 = 5.0;

/// In the git colours; a side at zero is left out unless `shows_zero_sides`.
pub(crate) fn line_counts(
    insertions: usize,
    deletions: usize,
    shows_zero_sides: bool,
    theme: &Theme,
    size: f32,
) -> Div {
    let git = |key| theme.interface_color(key, InterfaceSection::Git);
    let colors = [InterfaceColorKey::Added, InterfaceColorKey::Removed].map(git);
    line_counts_in(colors, insertions, deletions, shows_zero_sides, size)
}

/// `line_counts` in the colours given for its insertions and its deletions.
pub(crate) fn line_counts_in(
    [inserted_color, deleted_color]: [Hsla; 2],
    insertions: usize,
    deletions: usize,
    shows_zero_sides: bool,
    size: f32,
) -> Div {
    let (inserted, deleted) = line_count_words(insertions, deletions);
    div()
        .flex_none()
        .flex()
        .flex_row()
        .gap(px(SIDE_GAP))
        .font_family(MONOSPACED_FAMILY)
        .whitespace_nowrap()
        .text_size(px(size))
        .when(shows_zero_sides || insertions > 0, |counts| {
            counts.child(
                div()
                    .text_color(inserted_color)
                    .child(SharedString::from(inserted)),
            )
        })
        .when(shows_zero_sides || deletions > 0, |counts| {
            counts.child(
                div()
                    .text_color(deleted_color)
                    .child(SharedString::from(deleted)),
            )
        })
}

/// What `line_counts` draws across with its zero sides left out.
pub(crate) fn line_counts_width(
    insertions: usize,
    deletions: usize,
    size: f32,
    width_of: TextWidth,
) -> f32 {
    let (inserted, deleted) = line_count_words(insertions, deletions);
    let sides: Vec<f32> = [(insertions, inserted), (deletions, deleted)]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(_, text)| width_of(&text, TextFace::Monospaced, size))
        .collect();
    sides.iter().sum::<f32>() + SIDE_GAP * sides.len().saturating_sub(1) as f32
}
