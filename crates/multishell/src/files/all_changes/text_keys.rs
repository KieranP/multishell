//! The All changes tab's keys: they scroll the whole list, and with Shift grow
//! the selection within its one file, over the rows shown.

use gpui::{Context, Window, px};
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_ui::appearance::Appearance;
use multishell_ui::metrics::rows_per_page;

use super::super::diff::caret_movement::{Stride, grown_by_a_key};
use super::super::diff::rows_column::column_rows;
use super::super::diff::text_selection::{TextPoint, TextSelection};
use super::super::drag_selecting::DragSelecting;
use super::super::file_row_height;
use super::super::shortcuts::{GrowSelection, ScrollText};
use super::super::sideways_scroll::TextToShow;
use super::file_header::HEADER_HEIGHT;
use super::item_geometry::{at_top, item_height, offset_above, shown_rows};
use super::selection::FileSelection;
use super::{AllChangesTab, Item};

/// The sticky header lies over about this many rows at the list's top.
const ROWS_UNDER_THE_STICKY_HEADER: usize = 2;

impl AllChangesTab {
    pub(super) fn scroll_text(
        &mut self,
        action: &ScrollText,
        window: &mut Window,
        cx: &mut Context<AllChangesTab>,
    ) {
        if !self.focus_handle.is_focused(window) {
            return cx.propagate();
        }
        self.note_scrolled();
        let row = file_row_height(cx);
        let metrics = cx.global::<Appearance>().metrics;
        let page = rows_per_page(self.height_under_the_header(), row);
        let distance = action.stride.scroll_distance(row, page);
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

    pub(super) fn grow_selection(
        &mut self,
        action: &GrowSelection,
        window: &mut Window,
        cx: &mut Context<AllChangesTab>,
    ) {
        if !self.focus_handle.is_focused(window) {
            return cx.propagate();
        }
        let held = self
            .shown_selection()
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
        let Some((rows, path)) = self.rows_and_path_of(file) else {
            return;
        };
        let Some(drawn) = column_rows(&rows, selection.column) else {
            return;
        };
        let page = rows_per_page(self.height_under_the_header(), file_row_height(cx));
        let shown = shown_rows(&self.items, file);
        let (grown, caret) = grown_by_a_key(
            &selection,
            action.stride,
            action.direction,
            drawn,
            &shown,
            self.last_caret,
            page,
        );
        let text = TextToShow::caret(selection.column, caret.point);
        self.text_to_show = Some((path.clone(), text));
        self.select(FileSelection {
            path,
            selection: grown,
        });
        self.last_caret = Some(caret);
        self.reveal_shown_row(file, caret.point.row, page);
        self.write_selection_clipboard(cx);
        cx.notify();
    }

    fn reveal_shown_row(&mut self, file: usize, row: usize, rows_per_page: usize) {
        let Some(index) = self.item_of_row(file, row) else {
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
        self.list.scroll_to(at_top(top_item));
    }
}
