//! A file tab's scroll kept by its top line across hiding, a layout or font
//! switch and a relaunch; see Docs/design/files/file-tabs.md.

use std::collections::HashMap;

use gpui::{App, Global, WeakEntity, point, px};
use multishell_core::model::tabs::{FileTabScroll, TabId};

use super::diff_view::row_height;
use super::file_font;
use super::file_tab::{FileTab, Shown, shows_split};
use super::row_gaps::RowGaps;
use super::scroll_place::{offset_for_row, place_at_row, row_of_place, top_row};

/// What the rows were last drawn in, so a change of either is met by moving
/// the scroll to the same line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct DrawnLayout {
    is_split: bool,
    row_height: f32,
}

/// Every file tab's view, for the quit to read their scrolls.
#[derive(Default)]
struct FileTabViews(Vec<WeakEntity<FileTab>>);

impl Global for FileTabViews {}

/// Joins `view` to the views the quit reads, letting go of any gone.
pub(super) fn note_file_tab_view(view: WeakEntity<FileTab>, cx: &mut App) {
    let views = cx.default_global::<FileTabViews>();
    views.0.retain(|it| it.upgrade().is_some());
    views.0.push(view);
}

/// Each live file tab's scroll, for the quit to write into the state file.
pub(crate) fn file_tab_scrolls(cx: &App) -> HashMap<TabId, FileTabScroll> {
    let Some(views) = cx.try_global::<FileTabViews>() else {
        return HashMap::new();
    };
    views
        .0
        .iter()
        .filter_map(WeakEntity::upgrade)
        .filter_map(|view| {
            let view = view.read(cx);
            Some((view.id, view.scroll_to_save()?))
        })
        .collect()
}

fn layout_now(rows: &super::diff_rows::FileRows, cx: &App) -> DrawnLayout {
    DrawnLayout {
        is_split: shows_split(rows, cx),
        row_height: row_height(file_font(cx).1),
    }
}

impl FileTab {
    /// Where the rows are scrolled to, by the layout they were last drawn in.
    fn current_place(&self) -> Option<FileTabScroll> {
        let (Shown::Text(rows), Some(layout)) = (&self.shown, self.drawn_layout) else {
            return None;
        };
        let offset = self.list.0.borrow().base_handle.offset();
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
    pub(super) fn scroll_to_save(&self) -> Option<FileTabScroll> {
        self.current_place().or(self.place)
    }

    /// Before a hidden tab lets go of its rows.
    pub(super) fn keep_place(&mut self) {
        if let Some(place) = self.current_place() {
            self.place = Some(place);
        }
    }

    /// The place kept while the rows were away, once they land.
    pub(super) fn restore_place(&mut self, cx: &App) {
        let Shown::Text(rows) = &self.shown else {
            return;
        };
        let Some(place) = self.place.take() else {
            return;
        };
        let layout = layout_now(rows, cx);
        let row = row_of_place(rows, layout.is_split, &place);
        let slot = self.cards.gaps.slot_place(row);
        self.scroll_rows_to(offset_for_row(slot, layout.row_height));
        self.offset_x = place.x.max(0.0) as f32;
        self.drawn_layout = Some(layout);
    }

    /// A switch of layout or font size since the last draw keeps the line at
    /// the top, where the same offset would show another.
    pub(super) fn follow_layout(&mut self, cx: &App) {
        let Shown::Text(rows) = &self.shown else {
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
        let Shown::Text(rows) = &self.shown else {
            return;
        };
        let offset = self.list.0.borrow().base_handle.offset();
        let row = top_row(f32::from(offset.y), drawn.row_height);
        let place = place_at_row(rows, drawn.is_split, row, f64::from(self.offset_x));
        let moved = row_of_place(rows, now.is_split, &place);
        self.scroll_rows_to(offset_for_row(moved, now.row_height));
    }

    /// A reveal asked for is where the user wants to be, so a place waiting
    /// for the rows is dropped.
    pub(super) fn forget_place(&mut self) {
        self.place = None;
    }

    pub(super) fn scroll_rows_to(&self, offset_y: f32) {
        let handle = self.list.0.borrow().base_handle.clone();
        let offset = handle.offset();
        handle.set_offset(point(offset.x, px(offset_y)));
    }
}
