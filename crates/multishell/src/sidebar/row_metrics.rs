//! The sizes more than one kind of sidebar row draws at, and the column its leading glyph has.

use gpui::{Div, div, prelude::*, px};
use multishell_ui::metrics::Metrics;

/// The + on a project's row, and the sort glyph above it in its column.
pub(super) const SIDEBAR_ROW_BUTTON_WIDTH: f32 = 24.0;
/// Between a sidebar row's leading glyph and its name.
pub(super) const SIDEBAR_GLYPH_GAP: f32 = 7.0;

/// The box of a sidebar row's chevron, as tall in it as SF's bold one is at
/// `small`.
pub(super) fn sidebar_chevron_side(metrics: Metrics) -> f32 {
    metrics.glyph()
}

/// Its rows' names start in line, however wide each one's `glyph` is.
pub(super) fn leading_glyph_column(glyph: impl IntoElement, metrics: Metrics) -> Div {
    div()
        .flex_none()
        .flex()
        .justify_center()
        .w(px(metrics.pane_glyph_size()))
        .child(glyph)
}

/// How far a worktree's row sits in from its project's.
pub(super) fn worktree_indent(metrics: Metrics) -> f32 {
    (metrics.body_size() * 2.0).round()
}
