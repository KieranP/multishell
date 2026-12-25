//! The line at the top of the All changes list, kept while its file's rows are
//! away and across a relaunch; see docs/design/files/all-changes-tab.md.

use std::collections::HashMap;

use gpui::{App, Context, ListOffset, px};
use multishell_core::model::tabs::{AllChangesScroll, FileTabScroll};
use multishell_core::model::worktree::WorktreeId;

use super::super::diff::scroll_place::{place_at_row, row_of_place};
use super::super::diff_view::row_height;
use super::super::file_font;
use super::super::live_views::LiveViews;
use super::{AllChangesTab, Content, Item, ItemKey};

/// How a file is saved where its header, and no line of it, is at the top.
const FILE_TOP: FileTabScroll = FileTabScroll {
    line: 0,
    is_committed_line: false,
    rows_from_line: 0.0,
    x: 0.0,
};

/// Each live All changes tab's scroll by its worktree, which has one tab at most,
/// for the quit to write into the state file.
pub(crate) fn all_changes_scrolls(cx: &App) -> HashMap<WorktreeId, AllChangesScroll> {
    LiveViews::read_each(cx, |view: &AllChangesTab, cx| {
        Some((view.worktree.clone(), view.scroll_to_save(cx)?))
    })
}

impl AllChangesTab {
    /// Opened where the last quit left it.
    pub(crate) fn left_at(mut self, saved: Option<AllChangesScroll>) -> AllChangesTab {
        self.kept_place = saved;
        self
    }

    /// The place at the top where a file's rows are, else `None`.
    fn row_place(&self, cx: &App) -> Option<AllChangesScroll> {
        let top = self.list.logical_scroll_top();
        let item = self.items.get(top.item_ix)?;
        let into_item = f64::from(f32::from(top.offset_in_item) / row_height(file_font(cx).1));
        let row = match item {
            Item::Row { row, .. } => *row as f64 + into_item,
            Item::Fold { rows, .. } => rows.start as f64,
            Item::Cards { after_row, .. } => *after_row as f64,
            Item::TopGap | Item::Header { .. } | Item::Notice { .. } | Item::Bottom { .. } => {
                return None;
            }
        };
        let rows = self.file_rows(item.file())?;
        let is_split = self.draws_split(rows);
        Some(AllChangesScroll {
            path: self.files.get(item.file())?.change.path.clone(),
            scroll: place_at_row(rows, is_split, row, 0.0),
        })
    }

    fn file_top_place(&self) -> Option<AllChangesScroll> {
        let top = self.list.logical_scroll_top().item_ix;
        let item = match self.items.get(top)? {
            bottom @ Item::Bottom { .. } => self.items.get(top + 1).unwrap_or(bottom),
            item => item,
        };
        Some(AllChangesScroll {
            path: self.files.get(item.file())?.change.path.clone(),
            scroll: FILE_TOP,
        })
    }

    /// One still waiting for its rows wins over the header standing in for it.
    pub(super) fn scroll_to_save(&self, cx: &App) -> Option<AllChangesScroll> {
        self.kept_place
            .clone()
            .or_else(|| self.row_place(cx))
            .or_else(|| self.file_top_place())
    }

    /// Before a hidden tab lets go of its rows.
    pub(super) fn keep_place(&mut self, cx: &App) {
        if let Some(place) = self.row_place(cx) {
            self.kept_place = Some(place);
        }
    }

    /// The kept place at the top again, its file's header until the rows land.
    /// It is let go once reached, or once its file is off the list.
    pub(super) fn put_place_back(&mut self, cx: &mut Context<AllChangesTab>) {
        let Some(place) = self.kept_place.take() else {
            return;
        };
        let Some((file, header)) = self.file_of(&place.path).zip(self.header_of(&place.path))
        else {
            return;
        };
        let mut top = ListOffset {
            item_ix: header,
            offset_in_item: px(0.0),
        };
        match self.files.get(file).map(|file| &file.content) {
            Some(Content::Unread) => self.kept_place = Some(place),
            Some(Content::Rows(rows)) if place.scroll != FILE_TOP => {
                let is_split = self.draws_split(rows);
                let row = row_of_place(rows, is_split, &place.scroll);
                let key = ItemKey::Row(row.floor() as usize);
                if let Some((item, is_own)) = self.item_of(&place.path, &key) {
                    let cut = if is_own { row.fract() as f32 } else { 0.0 };
                    top = ListOffset {
                        item_ix: item,
                        offset_in_item: px(cut * row_height(file_font(cx).1)),
                    };
                }
            }
            Some(Content::Rows(_) | Content::Notice(_) | Content::PastRowCap) | None => {}
        }
        self.list.scroll_to(top);
        self.note_lit_file(cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Entity, TestAppContext, VisualTestContext};

    use super::super::tests::{
        added_rows, held_after_scrolling_to, item_at_top, land, path, replaced_lines,
        switch_layout, tab_of,
    };
    use super::*;
    use multishell_ui::appearance::set_default_appearance_for_test;

    const ROW_LEFT_AT: Item = Item::Row { file: 1, row: 50 };
    /// Enough that the list scrolls with no file's rows in it.
    const FILE_COUNT: usize = 30;

    fn listed() -> Vec<String> {
        (0..FILE_COUNT).map(path).collect()
    }

    fn left_at_a_line(cx: &mut TestAppContext) -> (Entity<AllChangesTab>, &mut VisualTestContext) {
        let mut contents = vec![Content::Unread; FILE_COUNT];
        contents[..2].fill(replaced_lines(40));
        let (view, cx) = tab_of(contents, cx);
        let item = view.read_with(cx, |view, _| {
            view.items.iter().position(|item| *item == ROW_LEFT_AT)
        });
        held_after_scrolling_to(item.unwrap(), &view, cx);
        view.update(cx, |view, cx| {
            view.is_in_front = true;
            view.list.scroll_by(px(4.0));
            view.set_in_front(false, cx);
        });
        cx.run_until_parked();
        (view, cx)
    }

    fn land_rows(
        file: usize,
        content: Content,
        view: &Entity<AllChangesTab>,
        cx: &mut VisualTestContext,
    ) {
        view.update(cx, |view, cx| {
            view.land_file(&path(file), content, false, cx)
        });
        cx.run_until_parked();
    }

    fn saved_at(line: i64) -> AllChangesScroll {
        AllChangesScroll {
            path: path(1),
            scroll: FileTabScroll { line, ..FILE_TOP },
        }
    }

    fn opened_at(
        saved: AllChangesScroll,
        cx: &mut TestAppContext,
    ) -> (Entity<AllChangesTab>, &mut VisualTestContext) {
        cx.update(set_default_appearance_for_test);
        cx.add_window_view(|_, cx| {
            AllChangesTab::new(WorktreeId::new("/repo"), cx).left_at(Some(saved))
        })
    }

    fn saved_scroll(
        view: &Entity<AllChangesTab>,
        cx: &mut VisualTestContext,
    ) -> Option<AllChangesScroll> {
        view.read_with(cx, |view, cx| view.scroll_to_save(cx))
    }

    #[gpui::test]
    fn a_tab_left_and_come_back_to_stands_at_the_line_it_was_at(cx: &mut TestAppContext) {
        let (view, cx) = left_at_a_line(cx);
        view.update(cx, |view, cx| view.set_in_front(true, cx));
        land(&listed(), &view, cx);
        assert_eq!(item_at_top(&view, cx), Some(Item::Header { file: 1 }));

        land_rows(0, replaced_lines(40), &view, cx);
        assert_eq!(item_at_top(&view, cx), Some(Item::Header { file: 1 }));

        land_rows(1, replaced_lines(40), &view, cx);
        assert_eq!(item_at_top(&view, cx), Some(ROW_LEFT_AT));
        let cut = view.read_with(cx, |view, _| view.list.logical_scroll_top().offset_in_item);
        assert_eq!(cut, px(4.0));
    }

    #[gpui::test]
    fn a_layout_chosen_while_the_rows_are_away_shows_the_same_line(cx: &mut TestAppContext) {
        let (view, cx) = left_at_a_line(cx);

        switch_layout(true, &view, cx);
        land_rows(1, replaced_lines(40), &view, cx);

        assert_eq!(item_at_top(&view, cx), Some(Item::Row { file: 1, row: 10 }));
    }

    #[gpui::test]
    fn a_scroll_before_the_rows_land_is_left_where_the_reader_took_it(cx: &mut TestAppContext) {
        let (view, cx) = left_at_a_line(cx);
        held_after_scrolling_to(0, &view, cx);
        view.update(cx, |view, _| view.note_scrolled());

        land_rows(1, replaced_lines(40), &view, cx);

        assert_eq!(item_at_top(&view, cx), Some(Item::TopGap));
    }

    #[gpui::test]
    fn a_changes_click_wins_over_the_line_the_tab_was_left_at(cx: &mut TestAppContext) {
        let (view, cx) = left_at_a_line(cx);

        view.update(cx, |view, cx| view.reveal(&path(0), cx));
        land_rows(0, replaced_lines(40), &view, cx);
        land_rows(1, replaced_lines(40), &view, cx);

        assert_eq!(item_at_top(&view, cx), Some(Item::Header { file: 0 }));
    }

    #[gpui::test]
    fn a_saved_scroll_waits_at_its_files_header_and_lands_on_its_line_with_the_rows(
        cx: &mut TestAppContext,
    ) {
        let (view, cx) = opened_at(saved_at(11), cx);

        land(&listed(), &view, cx);
        assert_eq!(item_at_top(&view, cx), Some(Item::Header { file: 1 }));
        assert_eq!(saved_scroll(&view, cx), Some(saved_at(11)));

        let texts = ["added"; 60];
        land_rows(1, added_rows(&texts), &view, cx);
        assert_eq!(item_at_top(&view, cx), Some(Item::Row { file: 1, row: 10 }));
        assert_eq!(saved_scroll(&view, cx), Some(saved_at(11)));
    }

    #[gpui::test]
    fn a_tab_saved_at_a_files_top_opens_at_its_header(cx: &mut TestAppContext) {
        let (view, cx) = opened_at(saved_at(0), cx);

        land(&listed(), &view, cx);
        land_rows(1, added_rows(&["added"; 60]), &view, cx);

        assert_eq!(item_at_top(&view, cx), Some(Item::Header { file: 1 }));
        assert_eq!(saved_scroll(&view, cx), Some(saved_at(0)));
    }

    #[gpui::test]
    fn a_saved_scroll_in_a_file_no_longer_changed_opens_at_the_top_and_stays_there(
        cx: &mut TestAppContext,
    ) {
        let (view, cx) = opened_at(saved_at(11), cx);

        let mut without_its_file = listed();
        without_its_file.remove(1);
        land(&without_its_file, &view, cx);
        land(&listed(), &view, cx);
        land_rows(1, added_rows(&["added"; 60]), &view, cx);

        assert_eq!(item_at_top(&view, cx), Some(Item::TopGap));
    }

    #[gpui::test]
    fn the_quit_reads_each_tabs_scroll_by_its_worktree(cx: &mut TestAppContext) {
        let (view, cx) = left_at_a_line(cx);

        let scrolls = cx.update(|_, cx| all_changes_scrolls(cx));

        let worktree = view.read_with(cx, |view, _| view.worktree.clone());
        let saved = scrolls.get(&worktree);
        assert_eq!(saved.map(|it| it.path.clone()), Some(path(1)));
        assert_eq!(saved.map(|it| it.scroll.line), Some(11));
    }
}
