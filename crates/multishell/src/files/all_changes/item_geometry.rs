//! Where the All changes list's items lie: a file's among them, their heights,
//! and how its rows lie across the list.

use std::ops::Range;

use gpui::{Bounds, ListOffset, Pixels, px};
use multishell_ui::metrics::Metrics;

use super::file_box::{BOX_BOTTOM_HEIGHT, BOX_GAP, BOX_MARGIN};
use super::file_header::HEADER_HEIGHT;
use super::{AllChangesTab, Item};

const ROWS_IN_A_CARDS_ESTIMATE: f32 = 6.0;

/// Where a file's rows lie across the list: their left edge and width.
pub(super) fn rows_across(list: Bounds<Pixels>) -> (f32, f32) {
    let left = f32::from(list.left()) + BOX_MARGIN;
    let width = f32::from(list.size.width) - 2.0 * BOX_MARGIN;
    (left, width.max(0.0))
}

pub(super) fn fold_height(metrics: Metrics) -> f32 {
    (metrics.body_size() * 2.0).round()
}

pub(super) fn notice_height(metrics: Metrics) -> f32 {
    (metrics.body_size() * 3.0).round()
}

/// How tall an item is drawn. Cards are estimated, their text's length deciding.
pub(super) fn item_height(item: &Item, row_height: f32, metrics: Metrics) -> f32 {
    match item {
        Item::TopGap => BOX_GAP,
        Item::Header { .. } => HEADER_HEIGHT,
        Item::Row { .. } => row_height,
        Item::Cards { .. } => ROWS_IN_A_CARDS_ESTIMATE * row_height,
        Item::Fold { .. } => fold_height(metrics),
        Item::Notice { .. } => notice_height(metrics),
        Item::Bottom { .. } => BOX_BOTTOM_HEIGHT,
    }
}

pub(super) fn at_top(item_ix: usize) -> ListOffset {
    ListOffset {
        item_ix,
        offset_in_item: px(0.0),
    }
}

/// The place `distance` above `top`, from each item's own height: the list counts one it has not
/// laid out as nothing, and so would go past it. It stops under an item of no known height.
pub(super) fn offset_above(
    top: ListOffset,
    distance: f32,
    height_of: impl Fn(usize) -> Option<f32>,
) -> ListOffset {
    let mut left = distance - f32::from(top.offset_in_item);
    let mut item_ix = top.item_ix;
    while left > 0.0
        && let Some(above) = item_ix.checked_sub(1)
        && let Some(height) = height_of(above)
    {
        item_ix = above;
        left -= height;
    }
    ListOffset {
        item_ix,
        offset_in_item: px((-left).max(0.0)),
    }
}

/// The items of `file`, its header to its bottom; items lie in file order.
pub(super) fn file_items(items: &[Item], file: usize) -> Range<usize> {
    items.partition_point(|item| item.file() < file)
        ..items.partition_point(|item| item.file() <= file)
}

/// The rows of `file` the items show, in order.
pub(super) fn shown_rows(items: &[Item], file: usize) -> Vec<usize> {
    items
        .get(file_items(items, file))
        .unwrap_or_default()
        .iter()
        .filter_map(|item| match item {
            Item::Row { row, .. } => Some(*row),
            _ => None,
        })
        .collect()
}

impl AllChangesTab {
    pub(super) fn height_under_the_header(&self) -> f32 {
        f32::from(self.list.viewport_bounds().size.height) - HEADER_HEIGHT
    }

    /// The first item laid out at or past `y`; above the list, its top item,
    /// and below it, the last laid out.
    pub(super) fn item_at(&self, y: Pixels) -> usize {
        let top = self.list.logical_scroll_top().item_ix;
        let mut last = top;
        for index in top..self.items.len() {
            let Some(bounds) = self.list.bounds_for_item(index) else {
                break;
            };
            if y < bounds.bottom() {
                return index;
            }
            last = index;
        }
        last
    }

    pub(super) fn item_of_row(&self, file: usize, row: usize) -> Option<usize> {
        self.items
            .iter()
            .position(|item| *item == Item::Row { file, row })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_up_lands_by_heights_the_list_has_not_laid_out_and_stops_at_the_top() {
        let heights = [28.0, 20.0, 20.0, 20.0].map(Some);
        let above = |distance| {
            let top = ListOffset {
                item_ix: 3,
                offset_in_item: px(5.0),
            };
            let place = offset_above(top, distance, |index| heights[index]);
            (place.item_ix, f32::from(place.offset_in_item))
        };
        assert_eq!(above(3.0), (3, 2.0));
        assert_eq!(above(30.0), (1, 15.0));
        assert_eq!(above(f32::INFINITY), (0, 0.0));
    }

    #[test]
    fn a_place_above_stops_under_an_item_of_no_known_height() {
        let heights = [Some(28.0), None, Some(20.0), Some(20.0)];

        let place = offset_above(at_top(3), 60.0, |index| heights[index]);

        assert_eq!((place.item_ix, place.offset_in_item), (2, px(0.0)));
    }
}
