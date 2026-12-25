//! The gutter's + on the row under the pointer, and the rows a drag down it
//! has crossed.

use std::ops::RangeInclusive;

use gpui::{AnyElement, Hsla, div, prelude::*, px};

use crate::files::diff::text_selection::{SelectedColumn, column_at};

const PLUS_INSET: f32 = 2.0;
const PLUS_CORNER_RADIUS: f32 = 3.0;
/// Its two bars in from the square's sides, and how thick they are.
const PLUS_BAR_INSET: f32 = 3.0;
const PLUS_BAR_THICKNESS: f32 = 1.5;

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

/// A row's gutter under the pointer, where its lines take a comment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GutterSpot {
    pub(crate) column: SelectedColumn,
    pub(crate) row: usize,
    pub(crate) is_on_plus: bool,
}

/// The column whose gutter is at `x` from the rows' left edge, and whether it
/// is over the +'s place there. `None` over the text.
pub(crate) fn gutter_at(
    x: f32,
    width: f32,
    is_split: bool,
    row_height: f32,
    gutter_width_of: impl Fn(SelectedColumn) -> Option<f32>,
) -> Option<(SelectedColumn, bool)> {
    let count = if is_split { 2 } else { 1 };
    let column = SelectedColumn::at(column_at(x, width, count), is_split);
    let in_column = x - column.index() as f32 * width / count as f32;
    let is_over_gutter = in_column < gutter_width_of(column)?;
    is_over_gutter.then(|| (column, in_column < plus_width(row_height)))
}

impl GutterPointer {
    /// Whether what is drawn changed, as for the other moves here.
    pub(crate) fn hover(&mut self, spot: Option<GutterSpot>) -> bool {
        let hovered = spot.map(|spot| (spot.column, spot.row));
        std::mem::replace(&mut self.hovered, hovered) != hovered
    }

    /// A press on a +, which a click on a line number is not.
    pub(crate) fn press(&mut self, spot: GutterSpot) -> bool {
        if spot.is_on_plus {
            self.drag = Some(GutterDrag {
                column: spot.column,
                start: spot.row,
                end: spot.row,
            });
        }
        spot.is_on_plus
    }

    pub(crate) fn drag_to(&mut self, row: usize) -> bool {
        match &mut self.drag {
            Some(drag) => std::mem::replace(&mut drag.end, row) != row,
            None => false,
        }
    }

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
    let (length, middle) = (
        side - 2.0 * PLUS_BAR_INSET,
        (side - PLUS_BAR_THICKNESS) / 2.0,
    );
    let bar = || div().absolute().bg(colors.plus);
    Some(
        div()
            .absolute()
            .left(px(PLUS_INSET))
            .top(px(PLUS_INSET))
            .size(px(side))
            .rounded(px(PLUS_CORNER_RADIUS))
            .bg(colors.mark)
            .child(
                bar()
                    .debug_selector(|| "gutter-plus-level-bar".to_owned())
                    .left(px(PLUS_BAR_INSET))
                    .top(px(middle))
                    .w(px(length))
                    .h(px(PLUS_BAR_THICKNESS)),
            )
            .child(
                bar()
                    .left(px(middle))
                    .top(px(PLUS_BAR_INSET))
                    .w(px(PLUS_BAR_THICKNESS))
                    .h(px(length)),
            )
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use gpui::{Context, Render, TestAppContext, Window, size};

    use super::*;

    #[test]
    fn the_plus_is_drawn_in_bars_a_point_and_a_half_thick_three_in_from_its_square() {
        struct HoveredRow;
        impl Render for HoveredRow {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let mark = GutterMark {
                    hovered: Some(0),
                    dragged: None,
                };
                let colors = GutterMarkColors {
                    mark: gpui::blue(),
                    plus: gpui::white(),
                    dragged: gpui::black(),
                };
                div()
                    .size_full()
                    .children(gutter_mark(&mark, 0, 17.0, colors))
            }
        }
        let mut cx = TestAppContext::single();
        let (_, cx) = cx.add_window_view(|_, _| HoveredRow);

        let bar = cx.debug_bounds("gutter-plus-level-bar").unwrap();
        assert_eq!(bar.size, size(px(7.0), px(1.5)));
    }

    #[test]
    fn the_gutters_first_column_takes_the_plus_in_either_half_of_a_split() {
        let at = |x, is_split| gutter_at(x, 400.0, is_split, 17.0, |_| Some(50.0));

        assert_eq!(at(10.0, false), Some((SelectedColumn::Unified, true)));
        assert_eq!(at(30.0, false), Some((SelectedColumn::Unified, false)));
        assert_eq!(at(60.0, false), None);
        assert_eq!(at(210.0, true), Some((SelectedColumn::OnDisk, true)));
        assert_eq!(at(230.0, true), Some((SelectedColumn::OnDisk, false)));
        assert_eq!(at(260.0, true), None);
    }
}
