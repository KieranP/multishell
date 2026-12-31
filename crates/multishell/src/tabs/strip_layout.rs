//! How wide a tab strip draws its tabs, when it scrolls instead, and where
//! its arrows and a drag along it lead. See docs/design/tabs-and-groups/tab-strip.md.

use multishell_core::shared::layout::TabPlacement as Placement;
use multishell_ui::metrics::Metrics;

use super::strip_metrics::{
    new_tab_button_width, split_button_width, tab_arrow_width, tab_max_width, tab_min_width,
};

/// Half a point, so a strip scrolled to either end reads as having nothing
/// further rather than offering an arrow over a rounding error.
const OVERFLOW_TOLERANCE: f32 = 0.5;

/// The widths a strip is laid out from, and what they decide: whether the
/// splits show and how much room the tabs and arrows get.
#[derive(Clone, Copy, Debug, PartialEq)]
struct TabStripWidths {
    /// The New Tab button and the two splits.
    buttons: f32,
    new_tab_button: f32,
    /// The arrow at either end of a strip with more tabs that way.
    arrow: f32,
    minimum_tab: f32,
}

impl TabStripWidths {
    fn at(metrics: Metrics) -> TabStripWidths {
        let new_tab_button = new_tab_button_width(metrics);
        TabStripWidths {
            buttons: new_tab_button + split_button_width(metrics) * 2.0,
            new_tab_button,
            arrow: tab_arrow_width(metrics),
            minimum_tab: tab_min_width(metrics),
        }
    }

    /// Splits go only where they cost neither a whole tab nor the arrows; a
    /// lower bar buys them by silent scrolling.
    fn shows_splits(self, width: f32) -> bool {
        width.is_finite() && width >= self.buttons + 2.0 * self.arrow + self.minimum_tab
    }

    /// The room a strip of that width leaves its tabs, its buttons taken off.
    fn tabs_available(self, width: f32) -> f32 {
        width
            - if self.shows_splits(width) {
                self.buttons
            } else {
                self.new_tab_button
            }
    }

    /// Each end's gutter in a scrolling strip with that room. None without room
    /// for both and a tab besides, or two arrows draw over the group beside it.
    fn arrow_gutter(self, available: f32) -> f32 {
        if available >= 2.0 * self.arrow + self.minimum_tab {
            self.arrow
        } else {
            0.0
        }
    }

    /// What a scrolling strip shows of its tabs. Both gutters keep their room
    /// whether an arrow is drawn or not, so tabs do not shift as an end runs out.
    fn scrolling_viewport(self, available: f32) -> f32 {
        available - 2.0 * self.arrow_gutter(available)
    }
}

/// One end of the strip, where an arrow is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StripEnd {
    Leading,
    Trailing,
}

/// The width every tab is drawn at and whether the strip scrolls: tabs shrink
/// together between a cap and a floor, and past the floor the strip scrolls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TabStripLayout {
    /// Uniform, so a drag can tell which tab and which half of it the pointer
    /// is over from this alone.
    pub(crate) tab_width: f32,
    pub(crate) scrolls: bool,
}

impl TabStripLayout {
    /// `available` is the room the tabs have, the buttons already taken off.
    pub(crate) fn new(available: f32, count: usize, minimum: f32, maximum: f32) -> TabStripLayout {
        let floor = minimum.max(1.0);
        let ceiling = maximum.max(floor);
        // Nothing to draw, or no room measured: the cap and no scrolling.
        if count == 0 || !available.is_finite() {
            return TabStripLayout {
                tab_width: ceiling,
                scrolls: false,
            };
        }
        // No room at all: floor-width tabs that scroll, as a full-width tab
        // would spill over whatever is beside the strip.
        if available <= 0.0 {
            return TabStripLayout {
                tab_width: floor,
                scrolls: true,
            };
        }
        let share = available / count as f32;
        TabStripLayout {
            tab_width: share.clamp(floor, ceiling),
            // Asked of the share rather than the total, which for room that
            // divides exactly is a floating-point coin toss.
            scrolls: share < floor,
        }
    }

    /// How far `count` tabs run end to end, which a scrolling strip scrolls over.
    pub(super) fn content_width(self, count: usize) -> f32 {
        count as f32 * self.tab_width
    }

    /// Which tab an end's arrow brings into view: the one that end clips, else
    /// the one past it; `None` where that end has nothing further.
    pub(super) fn step_target(
        self,
        end: StripEnd,
        offset: f32,
        viewport: f32,
        count: usize,
    ) -> Option<usize> {
        if count == 0 || self.tab_width <= 0.0 || !offset.is_finite() || !viewport.is_finite() {
            return None;
        }
        let travelled = offset.max(0.0);
        // Held inside the strip before it becomes an index; a huge one would wrap.
        let clamped = |boundary: f32| boundary.clamp(-1.0, count as f32 + 1.0) as i64;
        let target = match end {
            StripEnd::Leading => {
                let boundary = (travelled / self.tab_width).floor();
                let clips = travelled - boundary * self.tab_width > OVERFLOW_TOLERANCE;
                clamped(boundary) - i64::from(!clips)
            }
            StripEnd::Trailing => {
                let edge = travelled + viewport.max(0.0);
                let boundary = (edge / self.tab_width).ceil();
                let clips = boundary * self.tab_width - edge > OVERFLOW_TOLERANCE;
                clamped(boundary) - i64::from(clips)
            }
        };
        usize::try_from(target).ok().filter(|&index| index < count)
    }

    /// The offset an arrow scrolls to: `index` whole against the end it
    /// arrives at, held inside the strip's travel.
    pub(super) fn offset_revealing(
        self,
        index: usize,
        end: StripEnd,
        viewport: f32,
        count: usize,
    ) -> f32 {
        let start = index as f32 * self.tab_width;
        let offset = match end {
            StripEnd::Leading => start,
            StripEnd::Trailing => start + self.tab_width - viewport,
        };
        self.held_in_travel(offset, viewport, count)
    }

    /// The offset that brings `index` to the middle, as the strip does for a
    /// tab shown from the keyboard or just opened.
    pub(super) fn offset_centring(self, index: usize, viewport: f32, count: usize) -> f32 {
        let middle = (index as f32 + 0.5) * self.tab_width;
        self.held_in_travel(middle - viewport / 2.0, viewport, count)
    }

    fn held_in_travel(self, offset: f32, viewport: f32, count: usize) -> f32 {
        let furthest = (self.content_width(count) - viewport).max(0.0);
        offset.clamp(0.0, furthest)
    }

    /// The tab a drag's pointer is over, `x` from the first tab's leading
    /// edge, and which half: the side the dragged tab moves to.
    pub(super) fn drop_target(self, x: f32, count: usize) -> Option<(usize, Placement)> {
        if !x.is_finite() || x < 0.0 || self.tab_width <= 0.0 {
            return None;
        }
        let index = (x / self.tab_width).floor() as usize;
        if index >= count {
            return None;
        }
        let into = x - index as f32 * self.tab_width;
        let placement = if into < self.tab_width / 2.0 {
            Placement::Before
        } else {
            Placement::After
        };
        Some((index, placement))
    }
}

/// Which ends of a scrolled strip have tabs past them: one that scrolls
/// without showing it has tabs nobody knows are there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Overflow {
    has_tabs_past_leading: bool,
    has_tabs_past_trailing: bool,
}

impl Overflow {
    /// `offset` is how far the strip is scrolled, `viewport` the room the
    /// tabs are seen through, `content` what they add up to.
    pub(super) fn new(offset: f32, viewport: f32, content: f32) -> Overflow {
        if !(offset.is_finite() && viewport.is_finite() && content.is_finite()) {
            return Overflow {
                has_tabs_past_leading: false,
                has_tabs_past_trailing: false,
            };
        }
        let travelled = offset.max(0.0);
        let furthest = (content - viewport).max(0.0);
        Overflow {
            has_tabs_past_leading: travelled > OVERFLOW_TOLERANCE,
            has_tabs_past_trailing: travelled < furthest - OVERFLOW_TOLERANCE,
        }
    }

    pub(super) fn has_tabs_past(self, end: StripEnd) -> bool {
        match end {
            StripEnd::Leading => self.has_tabs_past_leading,
            StripEnd::Trailing => self.has_tabs_past_trailing,
        }
    }
}

/// One strip's measurements, worked out once a render.
#[derive(Clone, Copy)]
pub(super) struct StripFit {
    pub(super) layout: TabStripLayout,
    pub(super) shows_splits: bool,
    /// Each end's arrow gutter; zero for a strip that fits.
    pub(super) gutter: f32,
    /// What the tabs are seen through.
    pub(super) viewport: f32,
    pub(super) count: usize,
}

pub(super) fn fit(width: f32, count: usize, metrics: Metrics) -> StripFit {
    let widths = TabStripWidths::at(metrics);
    let available = widths.tabs_available(width);
    let layout = TabStripLayout::new(
        available,
        count,
        tab_min_width(metrics),
        tab_max_width(metrics),
    );
    let (gutter, viewport) = if layout.scrolls {
        (
            widths.arrow_gutter(available),
            widths.scrolling_viewport(available),
        )
    } else {
        (0.0, available)
    };
    StripFit {
        layout,
        shows_splits: widths.shows_splits(width),
        gutter,
        viewport,
        count,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(available: f32, count: usize) -> TabStripLayout {
        TabStripLayout::new(available, count, 100.0, 190.0)
    }

    #[test]
    fn tabs_take_their_full_width_where_there_is_room() {
        assert_eq!(layout(800.0, 2).tab_width, 190.0);
        assert!(!layout(800.0, 2).scrolls);
    }

    #[test]
    fn tabs_shrink_together_as_more_arrive() {
        assert_eq!(layout(600.0, 4).tab_width, 150.0);
        assert_eq!(layout(600.0, 5).tab_width, 120.0);
        assert!(!layout(600.0, 4).scrolls);
    }

    #[test]
    fn the_scrolled_content_is_every_tab_at_its_width() {
        assert_eq!(layout(600.0, 7).content_width(7), 700.0);
    }

    #[test]
    fn past_the_floor_the_strip_scrolls_instead_of_squeezing() {
        let tight = layout(600.0, 7);
        assert_eq!(tight.tab_width, 100.0, "the floor, not 85");
        assert!(tight.scrolls);
    }

    #[test]
    fn a_strip_that_divides_exactly_does_not_scroll() {
        assert_eq!(layout(300.0, 3).tab_width, 100.0);
        assert!(!layout(300.0, 3).scrolls);
    }

    #[test]
    fn a_strip_with_nothing_in_it_or_not_yet_laid_out_is_not_scrolling() {
        assert!(!layout(800.0, 0).scrolls);
        assert!(!layout(f32::NAN, 3).scrolls);
        assert_eq!(layout(f32::NAN, 3).tab_width, 190.0, "the cap");
    }

    #[test]
    fn a_strip_with_no_room_at_all_still_scrolls() {
        assert!(layout(0.0, 3).scrolls);
        assert!(layout(-40.0, 3).scrolls);
        assert_eq!(
            layout(-40.0, 3).tab_width,
            100.0,
            "the floor, and the row clips"
        );
    }

    #[test]
    fn a_floor_above_the_cap_wins() {
        assert_eq!(TabStripLayout::new(600.0, 2, 200.0, 100.0).tab_width, 200.0);
    }

    #[test]
    fn a_strip_not_yet_measured_shows_no_splits() {
        assert!(!TabStripWidths::at(Metrics::new(13.0)).shows_splits(f32::INFINITY));
    }

    fn overflow(offset: f32) -> Overflow {
        Overflow::new(offset, 300.0, 700.0)
    }

    #[test]
    fn the_end_it_is_scrolled_away_from_has_more_past_it() {
        assert!(overflow(200.0).has_tabs_past_leading);
        assert!(overflow(200.0).has_tabs_past_trailing);
    }

    #[test]
    fn either_end_of_the_travel_says_nothing_is_further_that_way() {
        assert!(!overflow(0.0).has_tabs_past_leading);
        assert!(overflow(0.0).has_tabs_past_trailing);
        assert!(overflow(400.0).has_tabs_past_leading);
        assert!(!overflow(400.0).has_tabs_past_trailing);
    }

    #[test]
    fn a_rounding_error_is_not_more_tabs() {
        assert!(!overflow(0.4).has_tabs_past_leading);
        assert!(!overflow(399.7).has_tabs_past_trailing);
    }

    #[test]
    fn a_strip_that_fits_or_has_no_usable_offset_has_nothing_past_an_end() {
        let fits = Overflow::new(0.0, 500.0, 300.0);
        assert!(!fits.has_tabs_past_leading && !fits.has_tabs_past_trailing);
        let odd = Overflow::new(f32::NAN, 300.0, 700.0);
        assert!(!odd.has_tabs_past_leading && !odd.has_tabs_past_trailing);
        assert!(!Overflow::new(-20.0, 300.0, 700.0).has_tabs_past_leading);
    }

    /// 700 points of tabs at 100 each, seen through 300.
    fn stepping() -> TabStripLayout {
        TabStripLayout::new(300.0, 7, 100.0, 190.0)
    }

    fn target(end: StripEnd, offset: f32) -> Option<usize> {
        stepping().step_target(end, offset, 300.0, 7)
    }

    #[test]
    fn an_arrow_moves_on_by_the_first_tab_past_that_end() {
        assert_eq!(target(StripEnd::Trailing, 0.0), Some(3));
        assert_eq!(target(StripEnd::Leading, 0.0), None);
        assert_eq!(target(StripEnd::Trailing, 200.0), Some(5));
        assert_eq!(target(StripEnd::Leading, 200.0), Some(1));
    }

    #[test]
    fn a_half_shown_tab_is_what_its_own_arrow_finishes() {
        assert_eq!(target(StripEnd::Leading, 50.0), Some(0));
        assert_eq!(target(StripEnd::Trailing, 50.0), Some(3));
    }

    #[test]
    fn every_end_that_shows_an_arrow_can_be_stepped_from() {
        let mut offset = 0.0;
        while offset <= 400.0 {
            let overflow = Overflow::new(offset, 300.0, 700.0);
            for end in [StripEnd::Leading, StripEnd::Trailing] {
                assert_eq!(
                    overflow.has_tabs_past(end),
                    target(end, offset).is_some(),
                    "{end:?} at {offset}"
                );
            }
            offset += 7.0;
        }
    }

    #[test]
    fn the_end_of_the_travel_offers_nothing_further() {
        assert_eq!(target(StripEnd::Trailing, 400.0), None);
        assert_eq!(target(StripEnd::Leading, 400.0), Some(3));
    }

    #[test]
    fn a_strip_pulled_past_its_start_steps_as_from_its_start() {
        assert_eq!(target(StripEnd::Trailing, -40.0), Some(3));
    }

    #[test]
    fn a_strip_with_nothing_in_it_or_not_yet_scrolled_is_asked_nothing() {
        let layout = stepping();
        assert_eq!(layout.step_target(StripEnd::Trailing, 0.0, 300.0, 0), None);
        assert_eq!(
            layout.step_target(StripEnd::Trailing, f32::NAN, 300.0, 7),
            None
        );
        assert_eq!(layout.step_target(StripEnd::Leading, -40.0, 300.0, 7), None);
        assert_eq!(layout.step_target(StripEnd::Trailing, 0.0, 4000.0, 7), None);
    }

    #[test]
    fn an_arrow_scrolls_its_target_whole_against_the_end_it_arrives_at() {
        let layout = stepping();
        assert_eq!(
            layout.offset_revealing(3, StripEnd::Trailing, 300.0, 7),
            100.0
        );
        assert_eq!(
            layout.offset_revealing(1, StripEnd::Leading, 300.0, 7),
            100.0
        );
        assert_eq!(
            layout.offset_revealing(6, StripEnd::Leading, 300.0, 7),
            400.0,
            "held to the travel"
        );
    }

    #[test]
    fn a_shown_tab_is_brought_to_the_middle_as_far_as_the_strip_goes() {
        let layout = stepping();
        assert_eq!(layout.offset_centring(3, 300.0, 7), 200.0);
        assert_eq!(layout.offset_centring(0, 300.0, 7), 0.0);
        assert_eq!(layout.offset_centring(6, 300.0, 7), 400.0);
    }

    #[test]
    fn a_drag_over_a_tabs_halves_places_before_or_after_it() {
        let layout = stepping();
        assert_eq!(layout.drop_target(30.0, 7), Some((0, Placement::Before)));
        assert_eq!(layout.drop_target(150.0, 7), Some((1, Placement::After)));
        assert_eq!(layout.drop_target(699.0, 7), Some((6, Placement::After)));
    }

    #[test]
    fn a_drag_past_either_end_of_the_tabs_is_over_none() {
        let layout = stepping();
        assert_eq!(layout.drop_target(-1.0, 7), None);
        assert_eq!(layout.drop_target(700.0, 7), None);
        assert_eq!(layout.drop_target(f32::NAN, 7), None);
    }

    /// Written out rather than recomputed from `TabStripWidths::at`: with the same
    /// expression on both sides the test cannot see the widths change.
    #[test]
    fn the_splits_show_at_the_threshold_and_not_a_point_earlier() {
        for (size, threshold) in [(10.0, 206.0), (13.0, 256.0), (18.0, 355.0)] {
            let widths = TabStripWidths::at(Metrics::new(size));
            assert!(widths.shows_splits(threshold), "never at {size}");
            assert!(
                !widths.shows_splits(threshold - 1.0),
                "a point early at {size}"
            );
        }
    }

    #[test]
    fn a_strips_tabs_have_what_its_buttons_leave() {
        let widths = TabStripWidths::at(Metrics::new(13.0));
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
        let widths = TabStripWidths::at(Metrics::new(13.0));
        assert_eq!(widths.scrolling_viewport(145.0), 101.0);
        assert_eq!(widths.scrolling_viewport(144.0), 144.0);
    }

    #[test]
    fn the_splits_show_where_a_tab_and_both_arrows_fit_and_leave_the_arrows_room_at_every_size() {
        for metrics in (10..=18).map(|size| Metrics::new(size as f32)) {
            let size = metrics.body_size();
            let widths = TabStripWidths::at(metrics);
            let shows_at = widths.buttons + 2.0 * widths.arrow + widths.minimum_tab;
            assert!(widths.shows_splits(shows_at), "never at {size}");
            assert!(
                !widths.shows_splits(shows_at - 1.0),
                "a point early at {size}"
            );
            assert!(
                widths.arrow_gutter(widths.tabs_available(shows_at)) > 0.0,
                "the splits cost the strip its arrows at {size}"
            );
        }
    }
}
