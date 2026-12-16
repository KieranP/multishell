//! The gutter's + on the row under the pointer, and the rows a drag down it
//! has crossed.

use std::ops::RangeInclusive;

use gpui::{AnyElement, Hsla, div, prelude::*, px, svg};

use crate::files::text_selection::SelectedColumn;
use crate::icons::Icon;

const PLUS_INSET: f32 = 2.0;
const PLUS_CORNER_RADIUS: f32 = 3.0;
const PLUS_GLYPH_INSET: f32 = 2.0;

/// The gutter's first column, where a press starts a comment.
pub(crate) fn plus_width(row_height: f32) -> f32 {
    row_height
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GutterDrag {
    pub(crate) column: SelectedColumn,
    pub(crate) start: usize,
    pub(crate) end: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct GutterPointer {
    pub(crate) hovered: Option<(SelectedColumn, usize)>,
    pub(crate) drag: Option<GutterDrag>,
}

impl GutterPointer {
    /// What `column` draws. A drag hides the + it began on.
    pub(crate) fn mark_in(&self, column: SelectedColumn) -> GutterMark {
        GutterMark {
            hovered: self
                .hovered
                .filter(|(hovered, _)| *hovered == column && self.drag.is_none())
                .map(|(_, row)| row),
            dragged: self
                .drag
                .filter(|drag| drag.column == column)
                .map(|drag| drag.start.min(drag.end)..=drag.start.max(drag.end)),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct GutterMark {
    hovered: Option<usize>,
    dragged: Option<RangeInclusive<usize>>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct GutterMarkColors {
    pub(crate) mark: Hsla,
    pub(crate) plus: Hsla,
    pub(crate) dragged: Hsla,
}

/// Drawn over the gutter's ground, under its number.
pub(crate) fn gutter_mark(
    mark: &GutterMark,
    row: usize,
    row_height: f32,
    colors: GutterMarkColors,
) -> Option<AnyElement> {
    if mark
        .dragged
        .as_ref()
        .is_some_and(|rows| rows.contains(&row))
    {
        let wash = div().absolute().size_full().bg(colors.dragged);
        return Some(wash.into_any_element());
    }
    if mark.hovered != Some(row) {
        return None;
    }
    let side = plus_width(row_height) - 2.0 * PLUS_INSET;
    Some(
        div()
            .absolute()
            .left(px(PLUS_INSET))
            .top(px(PLUS_INSET))
            .size(px(side))
            .p(px(PLUS_GLYPH_INSET))
            .rounded(px(PLUS_CORNER_RADIUS))
            .bg(colors.mark)
            .child(
                svg()
                    .path(Icon::Plus.path())
                    .size_full()
                    .text_color(colors.plus),
            )
            .into_any_element(),
    )
}
