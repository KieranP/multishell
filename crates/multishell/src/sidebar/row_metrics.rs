//! The sizes more than one kind of sidebar row draws at.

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

/// How far a worktree's row sits in from its project's.
pub(super) fn worktree_indent(metrics: Metrics) -> f32 {
    (metrics.body_size() * 2.0).round()
}
