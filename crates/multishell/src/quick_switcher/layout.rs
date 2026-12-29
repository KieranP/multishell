//! The switcher's sizes, and what a row has room to draw.

use gpui::{Hsla, Svg, prelude::*, px};
use multishell_ui::components::icon_glyph::icon_glyph;
use multishell_ui::icons::Icon;
use multishell_ui::metrics::{HEADER_HEIGHT, Metrics, SECTION_HEADER_HEIGHT, SIDEBAR_ROW_SPACING};

/// Wide enough for a title, its place and a state beside it; a narrower
/// window shrinks it.
pub(super) const PANEL_WIDTH: f32 = 600.0;
pub(super) const PANEL_SIDE_GAP: f32 = 24.0;
/// Below the panel, which a short window shrinks the list to keep.
pub(super) const PANEL_BOTTOM_GAP: f32 = 24.0;
pub(super) const PANEL_BORDER_WIDTH: f32 = 1.0;
/// Around the field's well inside the panel.
pub(super) const WELL_MARGIN: f32 = 8.0;
/// A row's text from its edge, which the section titles line up with.
pub(super) const ROW_INSET: f32 = 8.0;
/// The field's text from its well's edge, and the footer's from the panel's.
pub(super) const SIDE_INSET: f32 = 12.0;
/// Around the list's rows and titles.
pub(super) const LIST_PADDING: f32 = 6.0;
/// Between a row's glyph, badge, title, location and trailing part.
pub(super) const ROW_GAP: f32 = 8.0;
/// What stays clear before a row's trailing part, besides the gaps round it.
pub(super) const SHORTEST_SPACER: f32 = 8.0;
/// Between a state's name and its wait, and a command's tick and keys.
pub(super) const TRAILING_GAP: f32 = 6.0;
pub(super) const FOOTER_HINT_GAP: f32 = 14.0;
pub(super) const SCOPE_GAP: f32 = 4.0;
/// How far a glyph passes its place on each side, to be SF Symbols' size.
const GLYPH_OVERHANG: f32 = 1.35;
pub(super) const SCOPE_PADDING: (f32, f32) = (9.0, 3.0);
pub(super) const SCOPE_BAR_PADDING: (f32, f32) = (10.0, 6.0);
pub(super) const EMPTY_TEXT_PADDING: f32 = 14.0;
const VISIBLE_ROWS: f32 = 12.0;
/// Below the header and the tab strip under it, so the panel covers neither.
const TOP_GAP_UNDER_TABS: f32 = 12.0;

pub(super) fn top_inset(metrics: Metrics) -> f32 {
    HEADER_HEIGHT + metrics.tab_height() + TOP_GAP_UNDER_TABS
}

pub(super) fn field_height(metrics: Metrics) -> f32 {
    (metrics.body_size() * 3.0).round()
}

/// The typed text and the prompt laid over it, one size for both.
pub(super) fn field_text_size(metrics: Metrics) -> f32 {
    metrics.body_size() + 2.0
}

pub(super) fn switcher_glyph(icon: Icon, color: Hsla, metrics: Metrics) -> Svg {
    icon_glyph(icon, metrics.glyph() + 2.0 * GLYPH_OVERHANG, color).m(px(-GLYPH_OVERHANG))
}

/// A row's glyph column, room for a pane glyph and the badge on its corner.
pub(super) fn glyph_column(metrics: Metrics) -> f32 {
    metrics.pane_glyph_size() + 4.0
}

/// The list's rows and titles laid out in full, at most twelve rows tall.
pub(super) fn list_height(metrics: Metrics, sections: usize, rows: usize) -> f32 {
    let gaps = (sections + rows).saturating_sub(1) as f32 * SIDEBAR_ROW_SPACING;
    let content = LIST_PADDING * 2.0
        + sections as f32 * SECTION_HEADER_HEIGHT
        + rows as f32 * metrics.row_height()
        + gaps;
    content.min(metrics.row_height() * VISIBLE_ROWS)
}

/// The first of a title's forms, widest first, that fits `room`; else the
/// last, which truncates.
pub(super) fn fitting_form(widths: &[f32], room: f32) -> usize {
    widths
        .iter()
        .position(|width| *width <= room)
        .unwrap_or(widths.len().saturating_sub(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_list_is_as_tall_as_its_rows_and_a_long_one_stops_at_twelve() {
        let metrics = Metrics::new(13.0);
        assert_eq!(
            list_height(metrics, 1, 2),
            6.0 * 2.0 + 22.0 + 28.0 * 2.0 + 2.0
        );
        assert_eq!(list_height(metrics, 3, 40), 28.0 * 12.0);
        assert_eq!(list_height(metrics, 0, 0), 12.0);
    }

    #[test]
    fn a_title_takes_the_widest_form_that_fits_else_its_last() {
        assert_eq!(fitting_form(&[300.0, 200.0, 150.0], 250.0), 1);
        assert_eq!(fitting_form(&[300.0, 200.0, 150.0], 100.0), 2);
        assert_eq!(fitting_form(&[300.0], 400.0), 0);
    }
}
