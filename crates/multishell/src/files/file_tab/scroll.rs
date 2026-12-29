//! A file tab's scroll kept by its top line across hiding, a layout or font
//! switch and a relaunch; see docs/design/files/file-tabs.md.

use std::collections::HashMap;
use std::ops::Range;

use gpui::{App, ScrollHandle, point, px};
use multishell_core::model::tabs::{FileTabScroll, TabId};

use super::super::diff::change_steps::{CONTEXT_ROWS_ABOVE_A_CHANGE, rows_above_a_change};
use super::super::diff::diff_rows::FileRows;
use super::super::diff::row_gaps::RowGaps;
use super::super::diff::scroll_place::{
    offset_for_row, place_at_row, row_of_place, rows_in_view, top_row,
};
use super::super::file_reads::shows_split;
use super::super::file_row_height;
use super::super::live_views::LiveViews;
use super::super::sideways_scroll::TextToShow;
use super::FileTab;

/// What the rows were last drawn in, so a change of either is met by moving
/// the scroll to the same line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct DrawnLayout {
    is_split: bool,
    row_height: f32,
}

/// Each live file tab's scroll, for the quit to write into the state file.
pub(crate) fn file_tab_scrolls(cx: &App) -> HashMap<TabId, FileTabScroll> {
    LiveViews::read_each(cx, |view: &FileTab, _| {
        Some((view.id, view.scroll_to_save()?))
    })
}

fn layout_now(rows: &FileRows, cx: &App) -> DrawnLayout {
    DrawnLayout {
        is_split: shows_split(rows, cx),
        row_height: file_row_height(cx),
    }
}

impl FileTab {
    pub(in crate::files) fn rows_scroll(&self) -> ScrollHandle {
        self.list.0.borrow().base_handle.clone()
    }

    pub(super) fn rows_in_view(&self, cx: &App) -> Range<usize> {
        let handle = self.rows_scroll();
        let slots = rows_in_view(
            f32::from(handle.offset().y),
            f32::from(handle.bounds().size.height),
            file_row_height(cx),
        );
        let gaps = &self.cards.gaps;
        gaps.rows_before(slots.start)..gaps.rows_before(slots.end)
    }

    /// At the next draw, scrolled only as far as shows it, and not at all where
    /// it shows already.
    pub(super) fn show_text(&mut self, text: TextToShow) {
        self.list.scroll_to_item(
            self.cards.gaps.slot_of(text.row),
            gpui::ScrollStrategy::Nearest,
        );
        self.text_to_show = Some(text);
    }

    pub(super) fn reveal_row(&self, row: usize, cx: &App) {
        let view_height = f32::from(self.rows_scroll().bounds().size.height);
        let is_laid_out = view_height > 0.0;
        let rows_above = match is_laid_out {
            true => rows_above_a_change(view_height, file_row_height(cx)),
            false => CONTEXT_ROWS_ABOVE_A_CHANGE,
        };
        self.list.scroll_to_item_strict_with_offset(
            self.cards.gaps.slot_of(row),
            gpui::ScrollStrategy::Top,
            rows_above,
        );
    }

    /// Where the rows are scrolled to, by the layout they were last drawn in.
    fn current_place(&self) -> Option<FileTabScroll> {
        let (Some(rows), Some(layout)) = (self.rows(), self.drawn_layout) else {
            return None;
        };
        let offset = self.rows_scroll().offset();
        let slot = top_row(f32::from(offset.y), layout.row_height);
        let row = self.cards.gaps.row_place(slot);
        Some(place_at_row(
            rows,
            layout.is_split,
            row,
            f64::from(self.offset_x),
        ))
    }

    /// The scroll the quit saves: the rows' own, else where they were left.
    fn scroll_to_save(&self) -> Option<FileTabScroll> {
        self.current_place().or(self.kept_place)
    }

    /// Before a hidden tab lets go of its rows.
    pub(super) fn keep_place(&mut self) {
        if let Some(place) = self.current_place() {
            self.kept_place = Some(place);
        }
    }

    /// The place kept while the rows were away, once they land.
    pub(super) fn restore_place(&mut self, cx: &App) {
        let Some(rows) = self.rows().cloned() else {
            return;
        };
        let Some(place) = self.kept_place.take() else {
            return;
        };
        let layout = layout_now(&rows, cx);
        let row = row_of_place(&rows, layout.is_split, &place);
        let slot = self.cards.gaps.slot_place(row);
        self.scroll_rows_to(offset_for_row(slot, layout.row_height));
        self.offset_x = place.x.max(0.0) as f32;
        self.drawn_layout = Some(layout);
    }

    /// A switch of layout or font size since the last draw keeps the line at
    /// the top, where the same offset would show another.
    pub(super) fn follow_layout(&mut self, cx: &App) {
        let Some(rows) = self.rows() else {
            return;
        };
        let now = layout_now(rows, cx);
        let Some(drawn) = self.drawn_layout.replace(now) else {
            return;
        };
        if drawn == now {
            return;
        }
        // The cards sit under other rows in the layout shown now.
        self.part_rows(RowGaps::default(), drawn.row_height);
        let Some(rows) = self.rows() else {
            return;
        };
        let offset = self.rows_scroll().offset();
        let row = top_row(f32::from(offset.y), drawn.row_height);
        let place = place_at_row(rows, drawn.is_split, row, f64::from(self.offset_x));
        let moved = row_of_place(rows, now.is_split, &place);
        self.scroll_rows_to(offset_for_row(moved, now.row_height));
    }

    /// A reveal asked for is where the user wants to be, so a place waiting
    /// for the rows is dropped.
    pub(super) fn forget_place(&mut self) {
        self.kept_place = None;
    }

    pub(super) fn scroll_rows_to(&self, offset_y: f32) {
        let handle = self.rows_scroll();
        let offset = handle.offset();
        handle.set_offset(point(offset.x, px(offset_y)));
    }
}
