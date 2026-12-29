//! The sizes a tab strip's tabs and buttons draw at, from the UI font size.

use multishell_ui::metrics::{HEADER_GLYPH_BUTTON_SIDE, Metrics};

pub(super) const TAB_SIDE_INSET: f32 = 10.0;
pub(super) const TAB_ITEM_GAP: f32 = 7.0;
pub(super) const MENU_CHEVRON_GAP: f32 = 2.0;
/// The least a strip button's lit square stands in, clear of the strip's hairlines.
const STRIP_BUTTON_HOVER_MINIMUM_INSET: f32 = 2.0;

/// What a tab is drawn at when the strip has room for it.
pub(super) fn tab_max_width(metrics: Metrics) -> f32 {
    (metrics.body_size() * 14.6).round()
}

/// The square a tab's close button takes around its glyph.
pub(super) fn tab_close_button_side(metrics: Metrics) -> f32 {
    (metrics.body_size() * 1.55).round()
}

/// What every tab draws besides its title: side insets, the mark, the close
/// button's room and a gap either side of the title and its spacer.
pub(super) fn tab_fixed_parts_width(metrics: Metrics) -> f32 {
    TAB_SIDE_INSET * 2.0
        + metrics.pane_glyph_size()
        + TAB_ITEM_GAP * 3.0
        + tab_close_button_side(metrics)
}

/// The least a tab is ever drawn at: below this the mark, title and close
/// button have nowhere to go. See tabs-and-groups/tab-strip.md.
pub(super) fn tab_min_width(metrics: Metrics) -> f32 {
    (metrics.body_size() * 7.8)
        .round()
        .max(tab_fixed_parts_width(metrics) + metrics.body_size() * 2.0)
}

/// A split button at the end of a strip, which never scrolls away.
pub(super) fn split_button_width(metrics: Metrics) -> f32 {
    (metrics.body_size() * 2.6).round()
}

/// The chevron after the New Tab plus, small enough to read as a mark on
/// the plus rather than a second glyph.
pub(super) fn menu_chevron_size(metrics: Metrics) -> f32 {
    (metrics.glyph() * 0.6).round()
}

/// A split's width plus the gap and the chevron, so the plus and chevron
/// sit as far from the lit square's sides as a split's glyph.
pub(super) fn new_tab_button_width(metrics: Metrics) -> f32 {
    split_button_width(metrics) + MENU_CHEVRON_GAP + menu_chevron_size(metrics)
}

/// A split glyph's inset, which the New Tab plus shares.
pub(super) fn strip_glyph_inset(metrics: Metrics) -> f32 {
    (split_button_width(metrics) - metrics.glyph()) / 2.0
}

/// Inside a strip button, so its lit square is a header glyph's size where
/// it fits.
pub(crate) fn strip_button_hover_inset(metrics: Metrics) -> f32 {
    STRIP_BUTTON_HOVER_MINIMUM_INSET.max((metrics.tab_height() - HEADER_GLYPH_BUTTON_SIDE) / 2.0)
}

/// The arrow at either end of a strip with more tabs that way.
pub(super) fn tab_arrow_width(metrics: Metrics) -> f32 {
    (metrics.body_size() * 1.7).round()
}

#[cfg(test)]
mod tests {
    use multishell_ui::metrics::DEFAULT_UI_FONT_SIZE;

    use super::*;

    /// Settings > Appearance's slider, 10 to 18 pt.
    fn every_ui_font_size() -> impl Iterator<Item = Metrics> {
        (10..=18).map(|size| Metrics::new(size as f32))
    }

    #[test]
    fn the_default_font_draws_a_tab_strip_34_points_tall() {
        let metrics = Metrics::new(DEFAULT_UI_FONT_SIZE);
        assert_eq!(metrics.tab_height(), 34.0);
        assert_eq!(tab_max_width(metrics), 190.0);
        assert_eq!(tab_min_width(metrics), 101.0);
        assert_eq!(tab_close_button_side(metrics), 20.0);
        assert_eq!(split_button_width(metrics), 34.0);
        assert_eq!(new_tab_button_width(metrics), 43.0);
        assert_eq!(tab_arrow_width(metrics), 22.0);
        assert_eq!(strip_button_hover_inset(metrics), 3.0);
    }

    #[test]
    fn a_tab_strips_measures_hold_what_they_draw_at_every_size() {
        for metrics in every_ui_font_size() {
            let size = metrics.body_size();
            let furniture = TAB_SIDE_INSET * 2.0
                + metrics.pane_glyph_size()
                + TAB_ITEM_GAP * 3.0
                + tab_close_button_side(metrics);
            assert!(
                tab_min_width(metrics) >= furniture + size * 2.0,
                "no room for a title at {size}"
            );
            assert!(tab_min_width(metrics) < tab_max_width(metrics), "{size}");
            assert!(
                split_button_width(metrics) >= metrics.glyph() * 2.0,
                "a split needs a target at {size}"
            );
            assert!(
                new_tab_button_width(metrics)
                    >= strip_glyph_inset(metrics)
                        + metrics.glyph()
                        + MENU_CHEVRON_GAP
                        + menu_chevron_size(metrics),
                "the plus and its chevron overrun the button at {size}"
            );
            assert!(
                menu_chevron_size(metrics) < metrics.glyph(),
                "the chevron reads as a mark at {size}"
            );
            assert!(
                tab_arrow_width(metrics) >= size,
                "the arrow's glyph does not fit at {size}"
            );
            assert!(
                tab_min_width(metrics) > 2.0 * tab_arrow_width(metrics),
                "two gutters must leave room for a tab at {size}"
            );
        }
    }

    #[test]
    fn a_strip_buttons_lit_square_stays_clear_of_the_hairlines_at_every_size() {
        for metrics in every_ui_font_size() {
            let inset = strip_button_hover_inset(metrics);
            assert!(inset >= STRIP_BUTTON_HOVER_MINIMUM_INSET);
            assert!(
                metrics.tab_height() - 2.0 * inset <= HEADER_GLYPH_BUTTON_SIDE,
                "the lit square outgrows a header glyph's at {}",
                metrics.body_size()
            );
        }
    }
}
