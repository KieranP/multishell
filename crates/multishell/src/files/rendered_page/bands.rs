//! A page cut across into bands, as a tall page outgrows a texture: which of them a view
//! shows and which are kept painted beside those. All in device pixels.

use std::ops::Range;

use multishell_rendered_page::{PageArea, PageSize};

pub(super) const BAND_HEIGHT: u32 = 512;
/// Painted ahead above and below what the view shows.
const BANDS_AHEAD: u32 = 1;

fn band_count(page: PageSize) -> u32 {
    page.height.div_ceil(BAND_HEIGHT)
}

/// The bands a view `view_height` tall shows once scrolled `top` down, held to the page's end.
pub(super) fn bands_in_view(page: PageSize, top: u32, view_height: u32) -> Range<u32> {
    let top = top.min(page.height.saturating_sub(view_height));
    let end = (top + view_height).div_ceil(BAND_HEIGHT);
    top / BAND_HEIGHT..end.min(band_count(page))
}

pub(super) fn bands_kept(page: PageSize, in_view: &Range<u32>) -> Range<u32> {
    in_view.start.saturating_sub(BANDS_AHEAD)..(in_view.end + BANDS_AHEAD).min(band_count(page))
}

/// The bands to paint next: a run missing from those in view, else one beside them.
pub(super) fn missing_bands(
    page: PageSize,
    in_view: &Range<u32>,
    is_painted: impl Fn(u32) -> bool,
) -> Option<Range<u32>> {
    let is_missing = |band: &u32| !is_painted(*band);
    if let Some(first) = in_view.clone().find(is_missing) {
        let end = (first..in_view.end).find(|band| is_painted(*band));
        return Some(first..end.unwrap_or(in_view.end));
    }
    bands_kept(page, in_view)
        .find(is_missing)
        .map(|band| band..band + 1)
}

/// `width` across, the last band ending with the page.
pub(super) fn area_of(bands: &Range<u32>, page: PageSize, width: u32) -> PageArea {
    let top = bands.start * BAND_HEIGHT;
    let end = (bands.end * BAND_HEIGHT).min(page.height);
    PageArea {
        left: 0,
        top,
        width,
        height: end.saturating_sub(top),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: PageSize = PageSize {
        width: 800,
        height: 10 * BAND_HEIGHT + 100,
    };

    #[test]
    fn a_view_shows_the_bands_it_touches_and_none_past_the_pages_end() {
        assert_eq!(bands_in_view(PAGE, 0, BAND_HEIGHT), 0..1);
        assert_eq!(bands_in_view(PAGE, 1, BAND_HEIGHT), 0..2);
        assert_eq!(bands_in_view(PAGE, 3 * BAND_HEIGHT, 1000), 3..5);
        assert_eq!(bands_in_view(PAGE, 1_000_000, 1000), 8..11);
        assert_eq!(bands_in_view(PAGE, 0, 1_000_000), 0..11);
    }

    #[test]
    fn a_page_shorter_than_the_view_is_shown_whole_however_it_was_scrolled() {
        let short = PageSize {
            width: 800,
            height: 600,
        };
        assert_eq!(bands_in_view(short, 5_000, 1_000), 0..2);
        assert_eq!(bands_kept(short, &(0..2)), 0..2);
    }

    #[test]
    fn what_is_in_view_is_painted_at_once_before_what_is_beside_it() {
        let mut painted: Vec<u32> = vec![5];
        let mut runs = Vec::new();
        while let Some(run) = missing_bands(PAGE, &(3..7), |band| painted.contains(&band)) {
            painted.extend(run.clone());
            runs.push(run);
        }
        assert_eq!(runs, [3..5, 6..7, 2..3, 7..8]);
    }

    #[test]
    fn the_last_band_ends_where_the_page_does() {
        assert_eq!(area_of(&(8..10), PAGE, 640).height, 2 * BAND_HEIGHT);
        assert_eq!(
            area_of(&(9..11), PAGE, 640),
            PageArea {
                left: 0,
                top: 9 * BAND_HEIGHT,
                width: 640,
                height: BAND_HEIGHT + 100,
            }
        );
    }
}
