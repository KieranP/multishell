//! The bar between two parts of a split, a line down its middle, which the
//! pointer takes hold of to resize them.

use gpui::{CursorStyle, Div, ElementId, Hsla, Stateful, div, prelude::*, px};
use multishell_core::shared::layout::SplitAxis;

#[derive(Clone, Copy)]
pub(crate) struct SplitDividerLook {
    pub(crate) thickness: f32,
    pub(crate) line_thickness: f32,
    pub(crate) fill: Hsla,
    pub(crate) line: Hsla,
}

/// Across `axis`: a horizontal split's divider stands upright.
pub(crate) fn split_divider(
    id: impl Into<ElementId>,
    axis: SplitAxis,
    look: SplitDividerLook,
) -> Stateful<Div> {
    let bar = div()
        .id(id)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .bg(look.fill);
    match axis {
        SplitAxis::Horizontal => bar
            .w(px(look.thickness))
            .h_full()
            .cursor(CursorStyle::ResizeLeftRight)
            .child(div().w(px(look.line_thickness)).h_full().bg(look.line)),
        SplitAxis::Vertical => bar
            .h(px(look.thickness))
            .w_full()
            .cursor(CursorStyle::ResizeUpDown)
            .child(div().h(px(look.line_thickness)).w_full().bg(look.line)),
    }
}
