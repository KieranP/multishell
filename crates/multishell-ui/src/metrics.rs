//! The chrome sizes features share, derived from the UI font size so one setting
//! scales the sidebar, tabs and header together and rows never clip their text.

/// Settings > Appearance's UI font size where the user has set none.
pub const DEFAULT_UI_FONT_SIZE: f32 = multishell_core::model::settings::DEFAULT_UI_FONT_SIZE as f32;

/// The sidebar and detail headers, the one size that does not scale with the
/// font. Not smaller: a hidden title bar still keeps a 40 pt band.
pub const HEADER_HEIGHT: f32 = 40.0;
/// Every column's foot, so switching pages never moves the panel's bottom edge.
pub const PANEL_FOOTER_HEIGHT: f32 = 30.0;
pub const HAIRLINE_THICKNESS: f32 = 0.5;
/// The square a header's glyph button takes around its glyph, which caps the
/// lit square a strip button draws.
pub const HEADER_GLYPH_BUTTON_SIDE: f32 = 28.0;
/// A header glyph's box: SF Symbols at 13 pt fill about 12.5 pt of it, as the
/// drawn glyphs' paths fill 12.5 of their 16 units.
pub(crate) const HEADER_GLYPH_SIDE: f32 = 16.0;
/// A segmented control's, as AppKit has it, and a sheet's rows while they take no input.
pub const DISABLED_OPACITY: f32 = 0.5;
/// Between a header's glyph buttons.
pub const HEADER_GLYPH_BUTTON_GAP: f32 = 2.0;
/// A panel's header and footer content in from its sides.
pub const PANEL_SIDE_INSET: f32 = 14.0;
/// Round a board column, a Debug Info block and a services page's card.
pub const BLOCK_CORNER_RADIUS: f32 = 8.0;
/// Round the square a chrome glyph button lights under the pointer.
pub const GLYPH_BUTTON_CORNER_RADIUS: f32 = 6.0;
/// Between a menu, a popover or a tooltip and the window's edges.
pub(crate) const FLOATING_WINDOW_MARGIN: f32 = 8.0;
/// Round the find bar's and the quick switcher's panel, and round the well
/// their field sits in, a step inside it.
pub const FLOATING_PANEL_CORNER_RADIUS: f32 = 10.0;
pub const FLOATING_PANEL_WELL_CORNER_RADIUS: f32 = FLOATING_PANEL_CORNER_RADIUS - 3.0;

/// The Projects header, and the quick switcher's section titles.
pub const SECTION_HEADER_HEIGHT: f32 = 22.0;
/// The list's gap to the sidebar's edges, which every row's selection keeps.
pub const SIDEBAR_LIST_SIDE_INSET: f32 = 8.0;
/// One inset for every sidebar row's sides, so trailing badges line up.
pub const SIDEBAR_ROW_SIDE_INSET: f32 = 8.0;
pub const SIDEBAR_ROW_SPACING: f32 = 1.0;

/// Between a detail placeholder's caption and the buttons under it.
pub const PLACEHOLDER_FOOTER_GAP: f32 = 22.0;
/// A state dot standing alone: a worktree's, a board column's.
pub const STATE_DOT_DIAMETER: f32 = 7.0;
/// A state dot in a line of text: a pane row's, a worker's, a Failed card's,
/// the Agents Dashboard row's counts.
pub(crate) const INLINE_STATE_DOT_DIAMETER: f32 = 6.0;

/// A line of wrapping text over its font size, as macOS sets SF. GPUI's default
/// of 1.618 would draw each board card a line taller.
pub const TEXT_LINE_HEIGHT: f32 = 1.2;

/// Whole points, as measured of macOS's own lines, for stacks of lines whose
/// rounding would otherwise add up. SF sets its larger sizes tighter.
pub fn text_line_height(text_size: f32) -> f32 {
    if text_size < 16.0 {
        (text_size * TEXT_LINE_HEIGHT).floor() + 1.0
    } else {
        (text_size * 1.165).ceil()
    }
}

/// The lines of an AppKit text view in SF Mono, whose ascent and descent each
/// round to whole points; measured from 8 to 17 pt.
pub(crate) fn native_code_line_height(text_size: f32) -> f32 {
    (text_size * 0.9668).round() + (text_size * 0.2109).round()
}

/// The chrome's sizes at one UI font size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    body_size: f32,
}

impl Metrics {
    pub fn new(ui_font_size: f32) -> Metrics {
        Metrics {
            body_size: ui_font_size,
        }
    }

    pub fn body_size(self) -> f32 {
        self.body_size
    }

    pub fn secondary(self) -> f32 {
        self.body_size - 1.0
    }

    pub fn caption(self) -> f32 {
        self.body_size - 2.0
    }

    pub fn small(self) -> f32 {
        self.body_size - 4.0
    }

    pub fn glyph(self) -> f32 {
        self.body_size - 2.0
    }

    pub fn badge(self) -> f32 {
        self.body_size - 3.0
    }

    /// The find bar's well height, and each of its buttons' side.
    pub(crate) fn find_control_size(self) -> f32 {
        (self.body_size * 2.2).round()
    }

    /// The box of a find bar's glyph, whose path fills 12.7 of its 16 units: SF
    /// Symbols' chevron is 11.2 pt wide at the default 13 pt.
    pub(crate) fn find_glyph_side(self) -> f32 {
        self.body_size + 1.0
    }

    /// A pull request's or CI run's glyph on a worktree's row.
    pub fn service_glyph_size(self) -> f32 {
        self.badge() + 2.0
    }

    /// The status glyph leading a row of a services page, such as a check.
    pub fn service_page_row_glyph_size(self) -> f32 {
        self.badge() + 1.0
    }

    /// A sidebar row with one line of text.
    pub fn row_height(self) -> f32 {
        (self.body_size * 2.15).round()
    }

    /// A tab's row under its selected worktree.
    pub fn pane_row_height(self) -> f32 {
        (self.body_size * 1.75).round()
    }

    /// A branch name, in the monospaced face.
    pub fn branch_name(self) -> f32 {
        self.body_size - 1.0
    }

    /// The square a project's icon sits in, wider than the glyph so the
    /// missing badge on its corner stays inside the row.
    pub fn project_icon_slot(self) -> f32 {
        self.glyph() + 6.0
    }

    /// Every tab's glyph, and a pane's on its sidebar row.
    pub fn pane_glyph_size(self) -> f32 {
        self.glyph() + 2.0
    }

    pub fn tab_height(self) -> f32 {
        (self.body_size * 2.6).round()
    }
}

/// What items of these widths take side by side, with `gap` between each two.
pub fn width_with_gaps(widths: impl IntoIterator<Item = f32>, gap: f32) -> f32 {
    let (sum, count) = widths
        .into_iter()
        .fold((0.0, 0_usize), |(sum, count), width| {
            (sum + width, count + 1)
        });
    sum + count.saturating_sub(1) as f32 * gap
}

/// The rows a page moves by: those in view but one, kept for the eye.
pub fn rows_per_page(view_height: f32, row_height: f32) -> usize {
    ((view_height / row_height).floor() as usize)
        .saturating_sub(1)
        .max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_keeps_one_row_of_the_last_and_is_never_nothing() {
        assert_eq!(rows_per_page(205.0, 20.0), 9);
        assert_eq!(rows_per_page(10.0, 20.0), 1);
    }

    #[test]
    fn a_gap_is_counted_between_each_two_items_and_none_beside_one_alone() {
        assert_eq!(width_with_gaps([10.0, 20.0, 30.0], 4.0), 68.0);
        assert_eq!(width_with_gaps([10.0], 4.0), 10.0);
        assert_eq!(width_with_gaps([], 4.0), 0.0);
    }

    #[test]
    fn a_line_is_as_tall_as_macos_makes_it() {
        let heights = (8..=20).map(|size| text_line_height(size as f32));
        assert!(heights.eq([
            10.0, 11.0, 13.0, 14.0, 15.0, 16.0, 17.0, 19.0, 19.0, 20.0, 21.0, 23.0, 24.0
        ]));
    }

    #[test]
    fn every_size_grows_with_the_base() {
        let small = Metrics::new(11.0);
        let large = Metrics::new(16.0);
        for size in [
            Metrics::body_size,
            Metrics::secondary,
            Metrics::caption,
            Metrics::glyph,
            Metrics::tab_height,
            Metrics::row_height,
            Metrics::project_icon_slot,
        ] {
            assert!(size(small) < size(large));
        }
    }

    #[test]
    fn the_default_font_draws_project_rows_28_points_tall() {
        let metrics = Metrics::new(DEFAULT_UI_FONT_SIZE);
        assert_eq!(metrics.row_height(), 28.0);
        assert_eq!(metrics.project_icon_slot(), 17.0);
        assert_eq!(metrics.badge(), 10.0);
    }
}
