//! The All changes tab's keys: they scroll the whole list, and with Shift grow
//! the selection within its one file, over the rows shown.

use gpui::{Context, ListOffset, Window, px};
use multishell_core::shared::cycle_direction::CycleDirection;

use super::super::all_changes_view::{HEADER_HEIGHT, item_height};
use super::super::diff_view::row_height;
use super::super::file_font;
use super::super::file_tab_selection::column_rows;
use super::super::sideways_scroll::TextToShow;
use super::super::text_keys::{
    Caret, GrowSelection, ScrollText, Stride, moved_caret, rows_per_page,
};
use super::super::text_selection::{TextPoint, TextSelection};
use super::selection::{FileSelection, shown_rows};
use super::{AllChangesTab, Item};
use crate::appearance::Appearance;

/// The sticky header lies over about this many rows at the list's top.
const ROWS_UNDER_THE_STICKY_HEADER: usize = 2;

/// The place `distance` above `top`, from each item's own height: the list
/// counts one it has not laid out as nothing, and so would go past it. It
/// stops under an item of no known height.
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

impl AllChangesTab {
    pub(super) fn height_under_the_header(&self) -> f32 {
        f32::from(self.list.viewport_bounds().size.height) - HEADER_HEIGHT
    }

    pub(in crate::files) fn scroll_text(
        &mut self,
        action: &ScrollText,
        window: &mut Window,
        cx: &mut Context<AllChangesTab>,
    ) {
        if !self.focus_handle.is_focused(window) {
            return cx.propagate();
        }
        self.note_scrolled();
        let row = row_height(file_font(cx).1);
        let metrics = cx.global::<Appearance>().metrics;
        let distance = match action.stride {
            Stride::Character | Stride::Row => row,
            Stride::Page => row * rows_per_page(self.height_under_the_header(), row) as f32,
            Stride::Whole => f32::INFINITY,
        };
        match (action.direction, action.stride) {
            (CycleDirection::Next, Stride::Whole) => self.list.scroll_to_end(),
            (CycleDirection::Next, _) => self.list.scroll_by(px(distance)),
            (CycleDirection::Previous, _) => {
                let top = self.list.logical_scroll_top();
                self.list.scroll_to(offset_above(top, distance, |index| {
                    let above = self.items.get(index)?;
                    Some(item_height(above, row, metrics))
                }));
            }
        }
        cx.notify();
    }

    /// The first row in view under the sticky header, where the keys begin
    /// with nothing selected.
    fn first_row_in_view(&self) -> Option<(usize, usize)> {
        let covered = self.list.viewport_bounds().top() + px(HEADER_HEIGHT);
        let top = self.list.logical_scroll_top().item_ix;
        self.items
            .iter()
            .enumerate()
            .skip(top)
            .find_map(|(index, item)| match item {
                Item::Row { file, row } => {
                    let bounds = self.list.bounds_for_item(index)?;
                    (bounds.top() >= covered).then_some((*file, *row))
                }
                _ => None,
            })
    }

    pub(in crate::files) fn grow_selection(
        &mut self,
        action: &GrowSelection,
        window: &mut Window,
        cx: &mut Context<AllChangesTab>,
    ) {
        if !self.focus_handle.is_focused(window) {
            return cx.propagate();
        }
        let held = self
            .drawn_selection()
            .map(|(file, selection)| (file, selection.clone()));
        let Some((file, selection)) = held.or_else(|| {
            let (file, row) = self.first_row_in_view()?;
            let top = TextPoint { row, offset: 0 };
            Some((
                file,
                TextSelection::of(self.searched_column(file)?, top..top),
            ))
        }) else {
            return;
        };
        let (Some(rows), Some(path)) = (
            self.file_rows(file).cloned(),
            self.files.get(file).map(|file| file.change.path.clone()),
        ) else {
            return;
        };
        let Some(drawn) = column_rows(&rows, selection.column) else {
            return;
        };
        let page = rows_per_page(self.height_under_the_header(), row_height(file_font(cx).1));
        let caret = moved_caret(
            drawn,
            &shown_rows(&self.items, file),
            Caret::at(selection.caret(), drawn, self.last_caret),
            action.stride,
            action.direction,
            page,
        );
        let text = TextToShow::caret(selection.column, caret.point);
        self.text_to_show = Some((path.clone(), text));
        self.select(FileSelection {
            path,
            selection: selection.with_caret(caret.point),
        });
        self.last_caret = Some(caret);
        self.reveal_shown_row(file, caret.point.row, page);
        self.write_selection_clipboard(cx);
        cx.notify();
    }

    fn reveal_shown_row(&mut self, file: usize, row: usize, rows_per_page: usize) {
        let Some(index) = self
            .items
            .iter()
            .position(|item| *item == Item::Row { file, row })
        else {
            return;
        };
        let view = self.list.viewport_bounds();
        let bounds = self.list.bounds_for_item(index);
        let is_above = match bounds {
            Some(bounds) => bounds.top() < view.top() + px(HEADER_HEIGHT),
            None => index <= self.list.logical_scroll_top().item_ix,
        };
        let top_item = if is_above {
            index.saturating_sub(ROWS_UNDER_THE_STICKY_HEADER)
        } else if bounds.is_none_or(|bounds| bounds.bottom() > view.bottom()) {
            index.saturating_sub(rows_per_page)
        } else {
            return;
        };
        self.note_scrolled();
        self.list.scroll_to(ListOffset {
            item_ix: top_item,
            offset_in_item: px(0.0),
        });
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
        let top = ListOffset {
            item_ix: 3,
            offset_in_item: px(0.0),
        };

        let place = offset_above(top, 60.0, |index| heights[index]);

        assert_eq!((place.item_ix, place.offset_in_item), (2, px(0.0)));
    }
}
