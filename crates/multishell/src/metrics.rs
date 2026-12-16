//! Every chrome size, derived from the UI font size so one setting scales the
//! sidebar, tabs and header together and rows never clip their text.

use crate::tabs::TabStripWidths;

/// Settings > Appearance's UI font size where the user has set none.
pub(crate) const DEFAULT_UI_FONT_SIZE: f32 =
    multishell_core::model::settings::DEFAULT_UI_FONT_SIZE as f32;

/// The sidebar and detail headers, the one size that does not scale with the
/// font. Not smaller: a hidden title bar still keeps a 40 pt band.
pub(crate) const HEADER_HEIGHT: f32 = 40.0;
/// Every column's foot, so switching pages never moves the panel's bottom edge.
pub(crate) const PANEL_FOOTER_HEIGHT: f32 = 30.0;
pub(crate) const HAIRLINE_THICKNESS: f32 = 0.5;
/// The square a header's glyph button takes around its glyph, which caps the
/// lit square a strip button draws.
pub(crate) const HEADER_GLYPH_BUTTON_SIDE: f32 = 28.0;
/// A header glyph's box: SF Symbols at the Swift app's 13 pt fill about 12.5
/// pt of it, as the drawn glyphs' paths fill 12.5 of their 16 units.
pub(crate) const HEADER_GLYPH_SIDE: f32 = 16.0;
/// Between a header's glyph buttons.
pub(crate) const HEADER_GLYPH_BUTTON_GAP: f32 = 2.0;
/// A panel's header and footer content in from its sides.
pub(crate) const PANEL_SIDE_INSET: f32 = 14.0;
/// Round a board column, a Debug Info block and a services page's card.
pub(crate) const COLUMN_CORNER_RADIUS: f32 = 8.0;
/// Round the square a chrome glyph button lights under the pointer.
pub(crate) const GLYPH_BUTTON_CORNER_RADIUS: f32 = 6.0;
/// Round the find bar's and the quick switcher's panel, and round the well
/// their field sits in, a step inside it.
pub(crate) const FLOATING_PANEL_CORNER_RADIUS: f32 = 10.0;
pub(crate) const FLOATING_PANEL_WELL_CORNER_RADIUS: f32 = FLOATING_PANEL_CORNER_RADIUS - 3.0;

/// The Projects header, and the quick switcher's section titles.
pub(crate) const SECTION_HEADER_HEIGHT: f32 = 22.0;
/// The list's gap to the sidebar's edges, which every row's selection keeps.
pub(crate) const SIDEBAR_LIST_SIDE_INSET: f32 = 8.0;
/// One inset for every sidebar row's sides, so trailing badges line up.
pub(crate) const SIDEBAR_ROW_SIDE_INSET: f32 = 8.0;
/// Above the sidebar's first row, so the gap holds with or without the filter.
pub(crate) const SIDEBAR_LIST_TOP_GAP: f32 = 10.0;
pub(crate) const SIDEBAR_ROW_SPACING: f32 = 1.0;
/// The + on a project's row, and the sort glyph above it in its column.
pub(crate) const SIDEBAR_ROW_BUTTON_WIDTH: f32 = 24.0;

pub(crate) const TAB_SIDE_INSET: f32 = 10.0;
pub(crate) const TAB_ITEM_GAP: f32 = 7.0;
pub(crate) const MENU_CHEVRON_GAP: f32 = 2.0;
/// The least a strip button's lit square stands in, clear of the strip's hairlines.
const STRIP_BUTTON_HOVER_MINIMUM_INSET: f32 = 2.0;

/// Between a sidebar row's leading glyph and its name.
pub(crate) const SIDEBAR_GLYPH_GAP: f32 = 7.0;
/// Between a detail placeholder's caption and the buttons under it.
pub(crate) const PLACEHOLDER_FOOTER_GAP: f32 = 22.0;
/// A state dot standing alone: a worktree's, a board column's.
pub(crate) const STATE_DOT_DIAMETER: f32 = 7.0;
/// A state dot in a line of text: a pane row's, a worker's, a Failed card's,
/// the Agents Dashboard row's counts.
pub(crate) const INLINE_STATE_DOT_DIAMETER: f32 = 6.0;

/// A line of wrapping text over its font size: SF's own line in SwiftUI, where
/// GPUI's default of 1.618 drew each board card a line taller than Swift's.
pub(crate) const TEXT_LINE_HEIGHT: f32 = 1.2;

/// Whole points, as measured of SwiftUI's lines, for stacks of lines whose
/// rounding would otherwise add up. SF sets its larger sizes tighter.
pub(crate) fn text_line_height(text_size: f32) -> f32 {
    if text_size < 16.0 {
        (text_size * TEXT_LINE_HEIGHT).floor() + 1.0
    } else {
        (text_size * 1.165).ceil()
    }
}

/// The chrome's sizes at one UI font size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Metrics {
    body_size: f32,
}

impl Metrics {
    pub(crate) fn new(ui_font_size: f32) -> Metrics {
        Metrics {
            body_size: ui_font_size,
        }
    }

    pub(crate) fn body_size(self) -> f32 {
        self.body_size
    }

    pub(crate) fn secondary(self) -> f32 {
        self.body_size - 1.0
    }

    pub(crate) fn caption(self) -> f32 {
        self.body_size - 2.0
    }

    /// The close button's X.
    pub(crate) fn small(self) -> f32 {
        self.body_size - 4.0
    }

    pub(crate) fn glyph(self) -> f32 {
        self.body_size - 2.0
    }

    /// A count's or the sort glyph's size.
    pub(crate) fn badge(self) -> f32 {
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
    pub(crate) fn service_glyph_size(self) -> f32 {
        self.badge() + 2.0
    }

    /// The status glyph leading a row of a services page, such as a check.
    pub(crate) fn service_page_row_glyph_size(self) -> f32 {
        self.badge() + 1.0
    }

    /// How far a CI job sits inside its workflow's name.
    pub(crate) fn service_page_job_indent(self) -> f32 {
        self.badge() + 8.0
    }

    /// A services page's chevrons, and a check's Required tag.
    pub(crate) fn service_page_mark_size(self) -> f32 {
        self.small() - 1.0
    }

    /// The trailing column of a services page's checkboxes and sent marks.
    pub(crate) fn handoff_slot_width(self) -> f32 {
        self.badge() + 6.0
    }

    /// A sidebar row with one line of text.
    pub(crate) fn row_height(self) -> f32 {
        (self.body_size * 2.15).round()
    }

    /// A renamed worktree's row: its name over its branch.
    pub(crate) fn custom_name_row_height(self) -> f32 {
        (self.body_size * 3.2).round()
    }

    /// How far a worktree's row sits in from its project's.
    pub(crate) fn worktree_indent(self) -> f32 {
        (self.body_size * 2.0).round()
    }

    /// A tab's row under its selected worktree.
    pub(crate) fn pane_row_height(self) -> f32 {
        (self.body_size * 1.75).round()
    }

    /// A branch name, in the monospaced face.
    pub(crate) fn branch_name(self) -> f32 {
        self.body_size - 1.0
    }

    /// The square a project's icon sits in, wider than the glyph so the
    /// missing badge on its corner stays inside the row.
    pub(crate) fn project_icon_slot(self) -> f32 {
        self.glyph() + 6.0
    }

    /// Every tab's glyph, and a pane's on its sidebar row.
    pub(crate) fn pane_glyph_size(self) -> f32 {
        self.glyph() + 2.0
    }

    pub(crate) fn tab_height(self) -> f32 {
        (self.body_size * 2.6).round()
    }

    /// What a tab is drawn at when the strip has room for it.
    pub(crate) fn tab_max_width(self) -> f32 {
        (self.body_size * 14.6).round()
    }

    /// The square a tab's close button takes around its glyph.
    pub(crate) fn tab_close_button_side(self) -> f32 {
        (self.body_size * 1.55).round()
    }

    /// What every tab draws besides its title: side insets, the mark, the close
    /// button's room and a gap either side of the title and its spacer.
    pub(crate) fn tab_fixed_parts_width(self) -> f32 {
        TAB_SIDE_INSET * 2.0
            + self.pane_glyph_size()
            + TAB_ITEM_GAP * 3.0
            + self.tab_close_button_side()
    }

    /// The least a tab is ever drawn at: below this the mark, title and close
    /// button have nowhere to go. See tabs-and-groups/tab-strip.md.
    pub(crate) fn tab_min_width(self) -> f32 {
        (self.body_size * 7.8)
            .round()
            .max(self.tab_fixed_parts_width() + self.body_size * 2.0)
    }

    /// A split button at the end of a strip, which never scrolls away.
    pub(crate) fn split_button_width(self) -> f32 {
        (self.body_size * 2.6).round()
    }

    /// The least a board column is drawn at; past it the board scrolls.
    pub(crate) fn board_column_min_width(self) -> f32 {
        (self.body_size * 16.0).round()
    }

    /// Between two board columns.
    pub(crate) fn board_gap(self) -> f32 {
        (self.body_size * 0.8).round()
    }

    pub(crate) fn board_padding(self) -> f32 {
        (self.body_size * 0.9).round()
    }

    /// A Debug Info tile's name, value and caption column; a longer caption wraps.
    pub(crate) fn debug_tile_label_width(self) -> f32 {
        (self.body_size * 18.0).round()
    }

    /// Narrower than this, a tile's chart goes under its label.
    pub(crate) fn debug_tile_minimum_chart_width(self) -> f32 {
        (self.body_size * 10.0).round()
    }

    pub(crate) fn debug_tile_chart_height(self) -> f32 {
        (self.body_size * 3.4).round()
    }

    /// A step above the body text it is set beside.
    pub(crate) fn debug_tile_value_size(self) -> f32 {
        self.body_size + 1.0
    }

    /// A debug table's counts.
    pub(crate) fn debug_count_column_width(self) -> f32 {
        (self.body_size * 5.5).round()
    }

    pub(crate) fn debug_duration_column_width(self) -> f32 {
        (self.body_size * 4.8).round()
    }

    pub(crate) fn debug_memory_column_width(self) -> f32 {
        (self.body_size * 5.5).round()
    }

    /// Apart from the Total beside it, so the figure's width never moves a bar.
    pub(crate) fn debug_memory_bar_column_width(self) -> f32 {
        (self.body_size * 3.5).round()
    }

    /// A debug table's chevrons and nesting arrows: the square that draws one as
    /// large as the symbol Swift drew at 8 pt.
    pub(crate) fn debug_table_glyph_side(self) -> f32 {
        (self.small() - 1.0) * 1.2
    }

    /// The mark or terminal glyph on a board card's first line.
    pub(crate) fn card_pane_glyph_size(self) -> f32 {
        self.badge() + 4.0
    }

    /// The chevron between a card's project and worktree.
    pub(crate) fn card_breadcrumb_chevron_size(self) -> f32 {
        self.badge() - 3.0
    }

    /// The chevron after the New Tab plus, small enough to read as a mark on
    /// the plus rather than a second glyph.
    pub(crate) fn menu_chevron_size(self) -> f32 {
        (self.glyph() * 0.6).round()
    }

    /// A split's width plus the gap and the chevron, so the plus and chevron
    /// sit as far from the lit square's sides as a split's glyph.
    pub(crate) fn new_tab_button_width(self) -> f32 {
        self.split_button_width() + MENU_CHEVRON_GAP + self.menu_chevron_size()
    }

    /// A split glyph's inset, which the New Tab plus shares.
    pub(crate) fn strip_glyph_inset(self) -> f32 {
        (self.split_button_width() - self.glyph()) / 2.0
    }

    /// Inside a strip button, so its lit square is a header glyph's size where
    /// it fits.
    pub(crate) fn strip_button_hover_inset(self) -> f32 {
        STRIP_BUTTON_HOVER_MINIMUM_INSET.max((self.tab_height() - HEADER_GLYPH_BUTTON_SIDE) / 2.0)
    }

    /// The New Tab button and the two splits.
    fn strip_buttons_width(self) -> f32 {
        self.new_tab_button_width() + self.split_button_width() * 2.0
    }

    /// The arrow at either end of a strip with more tabs that way.
    pub(crate) fn tab_arrow_width(self) -> f32 {
        (self.body_size * 1.7).round()
    }

    /// What the strip's fitting rules are worked from.
    pub(crate) fn tab_strip_widths(self) -> TabStripWidths {
        TabStripWidths {
            buttons: self.strip_buttons_width(),
            new_tab_button: self.new_tab_button_width(),
            arrow: self.tab_arrow_width(),
            minimum_tab: self.tab_min_width(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_as_tall_as_swiftui_makes_it() {
        let heights = (8..=20).map(|size| text_line_height(size as f32));
        assert!(heights.eq([
            10.0, 11.0, 13.0, 14.0, 15.0, 16.0, 17.0, 19.0, 19.0, 20.0, 21.0, 23.0, 24.0
        ]));
    }

    /// Settings > Appearance's slider, 10 to 18 pt.
    fn every_ui_font_size() -> impl Iterator<Item = Metrics> {
        (10..=18).map(|size| Metrics::new(size as f32))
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
            Metrics::tab_close_button_side,
            Metrics::row_height,
            Metrics::project_icon_slot,
        ] {
            assert!(size(small) < size(large));
        }
    }

    #[test]
    fn the_default_font_draws_the_swift_apps_project_rows() {
        let metrics = Metrics::new(DEFAULT_UI_FONT_SIZE);
        assert_eq!(metrics.row_height(), 28.0);
        assert_eq!(metrics.project_icon_slot(), 17.0);
        assert_eq!(metrics.badge(), 10.0);
    }

    #[test]
    fn the_default_font_draws_the_swift_apps_board() {
        let metrics = Metrics::new(DEFAULT_UI_FONT_SIZE);
        assert_eq!(metrics.board_column_min_width(), 208.0);
        assert_eq!(metrics.board_gap(), 10.0);
        assert_eq!(metrics.board_padding(), 12.0);
        assert_eq!(metrics.card_pane_glyph_size(), 14.0);
    }

    #[test]
    fn the_default_font_draws_the_swift_apps_strip() {
        let metrics = Metrics::new(DEFAULT_UI_FONT_SIZE);
        assert_eq!(metrics.tab_height(), 34.0);
        assert_eq!(metrics.tab_max_width(), 190.0);
        assert_eq!(metrics.tab_min_width(), 101.0);
        assert_eq!(metrics.tab_close_button_side(), 20.0);
        assert_eq!(metrics.split_button_width(), 34.0);
        assert_eq!(metrics.new_tab_button_width(), 43.0);
        assert_eq!(metrics.tab_arrow_width(), 22.0);
        assert_eq!(metrics.strip_button_hover_inset(), 3.0);
    }

    /// Written out rather than recomputed from `Metrics`: with the same
    /// expression on both sides the test cannot see the widths change.
    #[test]
    fn the_splits_show_at_the_threshold_and_not_a_point_earlier() {
        for (size, threshold) in [(10.0, 206.0), (13.0, 256.0), (18.0, 355.0)] {
            let widths = Metrics::new(size).tab_strip_widths();
            assert!(widths.shows_splits(threshold), "never at {size}");
            assert!(
                !widths.shows_splits(threshold - 1.0),
                "a point early at {size}"
            );
        }
    }

    #[test]
    fn a_strips_tabs_have_what_its_buttons_leave() {
        let widths = Metrics::new(13.0).tab_strip_widths();
        assert_eq!(
            widths.tabs_available(256.0),
            145.0,
            "the button and both splits come off"
        );
        assert_eq!(
            widths.tabs_available(255.0),
            212.0,
            "only New Tab comes off below it"
        );
    }

    #[test]
    fn a_scrolling_strips_viewport_is_what_its_two_gutters_leave() {
        let widths = Metrics::new(13.0).tab_strip_widths();
        assert_eq!(widths.scrolling_viewport(145.0), 101.0);
        assert_eq!(widths.scrolling_viewport(144.0), 144.0);
    }

    #[test]
    fn a_tab_strips_measures_hold_what_they_draw_at_every_size() {
        for metrics in every_ui_font_size() {
            let size = metrics.body_size();
            let furniture = TAB_SIDE_INSET * 2.0
                + metrics.pane_glyph_size()
                + TAB_ITEM_GAP * 3.0
                + metrics.tab_close_button_side();
            assert!(
                metrics.tab_min_width() >= furniture + size * 2.0,
                "no room for a title at {size}"
            );
            assert!(metrics.tab_min_width() < metrics.tab_max_width(), "{size}");
            assert!(
                metrics.split_button_width() >= metrics.glyph() * 2.0,
                "a split needs a target at {size}"
            );
            assert!(
                metrics.new_tab_button_width()
                    >= metrics.strip_glyph_inset()
                        + metrics.glyph()
                        + MENU_CHEVRON_GAP
                        + metrics.menu_chevron_size(),
                "the plus and its chevron overrun the button at {size}"
            );
            assert!(
                metrics.menu_chevron_size() < metrics.glyph(),
                "the chevron reads as a mark at {size}"
            );
            let widths = metrics.tab_strip_widths();
            let shows_at = metrics.strip_buttons_width()
                + 2.0 * metrics.tab_arrow_width()
                + metrics.tab_min_width();
            assert!(widths.shows_splits(shows_at), "never at {size}");
            assert!(
                !widths.shows_splits(shows_at - 1.0),
                "a point early at {size}"
            );
            assert!(
                widths.arrow_gutter(widths.tabs_available(shows_at)) > 0.0,
                "the splits cost the strip its arrows at {size}"
            );
            assert!(
                metrics.tab_arrow_width() >= size,
                "the arrow's glyph does not fit at {size}"
            );
            assert!(
                metrics.tab_min_width() > 2.0 * metrics.tab_arrow_width(),
                "two gutters must leave room for a tab at {size}"
            );
        }
    }

    #[test]
    fn a_strip_buttons_lit_square_stays_clear_of_the_hairlines_at_every_size() {
        for metrics in every_ui_font_size() {
            let inset = metrics.strip_button_hover_inset();
            assert!(inset >= STRIP_BUTTON_HOVER_MINIMUM_INSET);
            assert!(
                metrics.tab_height() - 2.0 * inset <= HEADER_GLYPH_BUTTON_SIDE,
                "the lit square outgrows a header glyph's at {}",
                metrics.body_size()
            );
        }
    }
}
