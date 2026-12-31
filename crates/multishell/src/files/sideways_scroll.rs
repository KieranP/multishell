//! How far a file's text scrolls sideways: until its widest line, measured as
//! it is drawn, ends inside its column; and how far shows a stretch of a line.

use std::ops::Range;
use std::sync::Arc;

use gpui::{Font, Window};
use multishell_ui::autoscroll::side_past;
use multishell_ui::text_width::shaped_line;

use super::diff::diff_rows::FileRows;
use super::diff::find_matches::FindMatch;
use super::diff::rows_column::{RowsColumn, column_rows};
use super::diff::text_selection::{TextPoint, TextSelection};
use super::diff_view::{Column, SPLIT_DIVIDER_WIDTH, columns, row_height};
use super::review::GutterMark;
use super::text_measuring::{Advances, measured_width, widest_line};

const ROOM_AFTER_TEXT: f32 = 24.0;

/// What a file's columns are built for.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ColumnsLook {
    pub(super) font: Font,
    pub(super) font_size: f32,
    pub(super) is_split: bool,
}

/// A stretch of one row's text the next draw brings into view sideways.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct TextToShow {
    pub(super) column: RowsColumn,
    pub(super) row: usize,
    pub(super) range: Range<usize>,
}

impl TextToShow {
    pub(super) fn caret(column: RowsColumn, at: TextPoint) -> TextToShow {
        TextToShow {
            column,
            row: at.row,
            range: at.offset..at.offset,
        }
    }
}

/// A file's columns and how wide the text of each is, kept while its rows and
/// look stay, as both take a pass over every line.
pub(super) struct MeasuredColumns {
    rows: Arc<FileRows>,
    look: ColumnsLook,
    pub(super) columns: Vec<Column>,
    text_widths: Vec<f32>,
}

impl MeasuredColumns {
    pub(super) fn new(rows: &Arc<FileRows>, look: ColumnsLook, window: &Window) -> MeasuredColumns {
        let (font, size) = (&look.font, look.font_size);
        let width_of = |text: &str| measured_width(window, font, size, text);
        let columns = columns(rows, look.is_split, width_of("0"), row_height(size));
        let advances = Advances::of(font, size, window);
        let text_widths = columns
            .iter()
            .map(|column| {
                let lines = column.rows.iter().map(|row| row.text.as_ref());
                widest_line(lines, advances, width_of)
            })
            .collect();
        MeasuredColumns {
            rows: rows.clone(),
            look,
            columns,
            text_widths,
        }
    }

    pub(super) fn are_of(&self, rows: &Arc<FileRows>, look: &ColumnsLook) -> bool {
        Arc::ptr_eq(&self.rows, rows) && self.look == *look
    }

    /// Colours move no text, so only the rows are taken, where these columns
    /// are of `uncolored`.
    pub(super) fn take_colors(&mut self, uncolored: &Arc<FileRows>, colored: &Arc<FileRows>) {
        if !Arc::ptr_eq(&self.rows, uncolored) {
            return;
        }
        self.rows = colored.clone();
        let shown = RowsColumn::drawn(colored, self.look.is_split);
        let rows = shown.iter().filter_map(|it| column_rows(colored, *it));
        for (column, rows) in self.columns.iter_mut().zip(rows) {
            column.rows = rows.clone();
        }
    }

    /// The furthest the columns scroll, together, with `width` between them.
    pub(super) fn furthest_offset_x(&self, width: f32) -> f32 {
        self.text_widths
            .iter()
            .enumerate()
            .map(|(index, text_width)| {
                text_width.ceil() + ROOM_AFTER_TEXT - self.text_area_width(index, width)
            })
            .fold(0.0, f32::max)
    }

    pub(super) fn column_width(&self, width: f32) -> f32 {
        width / self.columns.len().max(1) as f32
    }

    /// `None` for a column the layout measured has not got.
    pub(super) fn gutter_width(&self, index: usize) -> Option<f32> {
        Some(self.columns.get(index)?.gutter_width)
    }

    fn text_area_width(&self, index: usize, width: f32) -> f32 {
        let divider = if index + 1 < self.columns.len() {
            SPLIT_DIVIDER_WIDTH
        } else {
            0.0
        };
        self.column_width(width) - divider - self.gutter_width(index).unwrap_or(0.0)
    }

    /// The offset nearest `offset_x` that shows `text`, its start where it is
    /// wider than the text area.
    pub(super) fn offset_x_showing(
        &self,
        text: &TextToShow,
        offset_x: f32,
        width: f32,
        window: &Window,
    ) -> f32 {
        let index = text.column.index();
        let Some(row) = self
            .columns
            .get(index)
            .and_then(|column| column.rows.get(text.row))
        else {
            return offset_x;
        };
        let line = shaped_line(
            window.text_system(),
            self.look.font.clone(),
            self.look.font_size,
            &row.text,
        );
        let start = f32::from(line.x_for_index(text.range.start));
        let end = f32::from(line.x_for_index(text.range.end));
        let text_area = self.text_area_width(index, width);
        if start < offset_x {
            start
        } else if end > offset_x + text_area {
            start.min(end - text_area)
        } else {
            offset_x
        }
    }

    /// Which way a drag held at `x` across the columns scrolls `column`'s text.
    pub(super) fn autoscroll_side(&self, column: RowsColumn, x: f32, width: f32) -> i32 {
        let index = column.index();
        let gutter = self.gutter_width(index).unwrap_or(0.0);
        let left = self.column_width(width) * index as f32 + gutter;
        side_past(x, left, left + self.text_area_width(index, width))
    }
}

/// One draw's additions to a file's columns: find's matches on the one it
/// searches, which is the last, the gutter's marks and the selection.
pub(super) fn dress_columns(
    columns: &mut [Column],
    found: Option<(Arc<Vec<FindMatch>>, Option<FindMatch>)>,
    gutter_mark: impl Fn(RowsColumn) -> GutterMark,
    selection: Option<&TextSelection>,
) {
    let is_split = columns.len() > 1;
    for (column, shown) in columns.iter_mut().zip(RowsColumn::shown(is_split)) {
        column.gutter_mark = gutter_mark(*shown);
    }
    if let Some((matches, selected)) = found
        && let Some(searched) = columns.last_mut()
    {
        searched.matches = Some(matches);
        searched.selected_match = selected;
    }
    if let Some(selection) = selection
        && let Some(column) = columns.get_mut(selection.column.index())
    {
        column.selected = Some(selection.range.clone());
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Entity, TestAppContext, VisualTestContext, point, px};
    use multishell_core::model::review_comment::DiffSide;
    use multishell_core::shared::cycle_direction::CycleDirection;
    use multishell_ui::autoscroll::AUTOSCROLL_INTERVAL;

    use super::super::diff::diff_rows::tests::patched_rows;
    use super::super::diff::find_matches::LineMatch;
    use super::super::diff_view::gutter_width;
    use super::super::file_tab::tests::{list_top, show_rows, shown_tab};
    use super::super::file_tab::{FileTab, GoTo, Shown};
    use super::super::wheel_axis::tests::swipe;
    use super::*;
    use crate::find::HasFindBar;

    const FONT_SIZE: f32 = 12.0;
    /// What the test platform's text system advances a character by.
    const CHARACTER_WIDTH: f32 = FONT_SIZE * 0.6;
    const TAB_WIDTH: f32 = 450.0;

    fn rows_of(text: &str, count: usize) -> FileRows {
        let line = format!(" {text}");
        patched_rows(&vec![line.as_str(); count])
    }

    fn narrow_tab_of<'a>(
        text: &str,
        cx: &'a mut TestAppContext,
    ) -> (Entity<FileTab>, &'a mut VisualTestContext) {
        let (view, cx) = shown_tab(cx);
        let rows = rows_of(text, 200);
        view.update(cx, |view, cx| {
            view.set_width(TAB_WIDTH);
            view.shown = Shown::Text(Arc::new(rows));
            cx.notify();
        });
        cx.run_until_parked();
        (view, cx)
    }

    fn gutter(view: &Entity<FileTab>, cx: &mut VisualTestContext) -> f32 {
        view.read_with(cx, |view, _| {
            let Some(rows) = view.rows() else {
                return 0.0;
            };
            gutter_width(
                &rows.unified,
                DiffSide::OnDisk,
                CHARACTER_WIDTH,
                row_height(FONT_SIZE),
            )
        })
    }

    fn swipe_rows(moves: &[(f32, f32)], cx: &mut VisualTestContext) {
        swipe(point(px(200.0), px(150.0)), moves, cx);
    }

    fn offset_x(view: &Entity<FileTab>, cx: &mut VisualTestContext) -> f32 {
        view.read_with(cx, |view, _| view.offset_x)
    }

    fn assert_near(found: f32, expected: f32) {
        assert!((found - expected).abs() < 1.5, "{found} for {expected}");
    }

    #[gpui::test]
    fn in_a_narrow_group_a_long_line_scrolls_until_its_end_and_the_room_after_it_show(
        cx: &mut TestAppContext,
    ) {
        let (view, cx) = narrow_tab_of(&"x".repeat(100), cx);
        let text_area = TAB_WIDTH - gutter(&view, cx);

        swipe_rows(&[(-5_000.0, 0.0)], cx);

        let text = 100.0 * CHARACTER_WIDTH;
        assert_near(offset_x(&view, cx), text + ROOM_AFTER_TEXT - text_area);
    }

    #[gpui::test]
    fn a_line_of_wide_characters_scrolls_to_its_end_as_drawn(cx: &mut TestAppContext) {
        let (view, cx) = narrow_tab_of(&"\u{1F600}".repeat(100), cx);
        let text_area = TAB_WIDTH - gutter(&view, cx);

        swipe_rows(&[(-5_000.0, 0.0)], cx);

        let text = 200.0 * CHARACTER_WIDTH;
        assert_near(offset_x(&view, cx), text + ROOM_AFTER_TEXT - text_area);
    }

    #[gpui::test]
    fn a_slanted_swipe_down_scrolls_the_rows_and_leaves_the_text_where_it_is(
        cx: &mut TestAppContext,
    ) {
        let (view, cx) = narrow_tab_of(&"x".repeat(400), cx);

        swipe_rows(&[(-9.0, -40.0), (-12.0, -8.0)], cx);

        assert_eq!(offset_x(&view, cx), 0.0);
        assert!(list_top(&view, cx) <= -40.0);
    }

    #[gpui::test]
    fn a_slanted_swipe_sideways_moves_the_text_and_leaves_the_rows_where_they_are(
        cx: &mut TestAppContext,
    ) {
        let (view, cx) = narrow_tab_of(&"x".repeat(400), cx);

        swipe_rows(&[(-40.0, -9.0), (-8.0, -12.0)], cx);

        assert_eq!(offset_x(&view, cx), 48.0);
        assert_eq!(list_top(&view, cx), 0.0);
    }

    #[gpui::test]
    fn a_step_to_a_change_keeps_the_text_where_it_was_scrolled_to(cx: &mut TestAppContext) {
        let (view, cx) = narrow_tab_of("", cx);
        let wide = format!("+{}", "x".repeat(400));
        let mut lines = vec![" kept"; 200];
        (lines[2], lines[150]) = (&*wide, "+new");
        show_rows(&view, &lines, cx);
        swipe_rows(&[(-48.0, 0.0)], cx);

        for _ in 0..2 {
            view.update(cx, |view, cx| view.step_change(CycleDirection::Next, cx));
            cx.run_until_parked();
        }

        assert!(list_top(&view, cx) < 0.0);
        assert_eq!(offset_x(&view, cx), 48.0);
    }

    #[gpui::test]
    fn the_columns_are_kept_between_draws_and_let_go_as_the_tab_is_hidden(cx: &mut TestAppContext) {
        let (view, cx) = narrow_tab_of("alpha", cx);
        let drawn_rows = |cx: &mut VisualTestContext| {
            view.update(cx, |_, cx| cx.notify());
            cx.run_until_parked();
            view.read_with(cx, |view, _| {
                let measured = view.measured_columns.as_ref().unwrap();
                measured.columns[0].rows.clone()
            })
        };
        let first = drawn_rows(cx);
        assert!(Arc::ptr_eq(&first, &drawn_rows(cx)));

        view.update(cx, |view, cx| {
            view.set_in_front(true, cx);
            view.set_in_front(false, cx);
        });

        assert!(view.read_with(cx, |view, _| view.measured_columns.is_none()));
    }

    #[gpui::test]
    fn columns_are_of_one_read_font_and_layout(cx: &mut TestAppContext) {
        let (_view, cx) = narrow_tab_of("alpha", cx);
        let (rows, read_again) = (Arc::new(rows_of("a", 1)), Arc::new(rows_of("a", 1)));
        let look = ColumnsLook {
            font: gpui::font("Menlo"),
            font_size: FONT_SIZE,
            is_split: false,
        };
        let measured = cx.update(|window, _| MeasuredColumns::new(&rows, look.clone(), window));

        assert!(measured.are_of(&rows, &look));
        assert!(!measured.are_of(&read_again, &look));
        let (mut family, mut size, mut split) = (look.clone(), look.clone(), look);
        family.font = gpui::font("Monaco");
        size.font_size = 14.0;
        split.is_split = true;
        for other in [family, size, split] {
            assert!(!measured.are_of(&rows, &other), "{other:?}");
        }
    }

    const FAR_WORD: &str = "target";

    fn tab_with_a_far_word(cx: &mut TestAppContext) -> (Entity<FileTab>, &mut VisualTestContext) {
        narrow_tab_of(&format!("near{}{FAR_WORD}", "x".repeat(200)), cx)
    }

    fn offset_showing_the_end(view: &Entity<FileTab>, cx: &mut VisualTestContext) -> f32 {
        let length = 4 + 200 + FAR_WORD.len();
        length as f32 * CHARACTER_WIDTH - (TAB_WIDTH - gutter(view, cx))
    }

    fn find(text: &str, view: &Entity<FileTab>, cx: &mut VisualTestContext) {
        view.update_in(cx, |view, window, cx| view.show_find_text(text, window, cx));
        cx.run_until_parked();
    }

    #[gpui::test]
    fn find_scrolls_sideways_to_a_match_past_either_edge(cx: &mut TestAppContext) {
        let (view, cx) = tab_with_a_far_word(cx);

        find(FAR_WORD, &view, cx);
        assert_near(offset_x(&view, cx), offset_showing_the_end(&view, cx));

        find("near", &view, cx);
        assert_eq!(offset_x(&view, cx), 0.0);
    }

    #[gpui::test]
    fn a_step_to_a_match_in_view_moves_nothing(cx: &mut TestAppContext) {
        let (view, cx) = tab_with_a_far_word(cx);
        find(FAR_WORD, &view, cx);
        let shown_at = offset_x(&view, cx);

        for _ in 0..6 {
            view.update(cx, |view, cx| view.step_find(CycleDirection::Next, cx));
            cx.run_until_parked();
        }

        assert_eq!(offset_x(&view, cx), shown_at);
        assert_eq!(list_top(&view, cx), 0.0);
    }

    #[gpui::test]
    fn a_search_pages_match_past_the_edge_is_scrolled_to(cx: &mut TestAppContext) {
        let (view, cx) = tab_with_a_far_word(cx);

        view.update_in(cx, |view, window, cx| {
            let found = LineMatch {
                text: FAR_WORD.to_owned(),
                column: 204,
            };
            let go_to = GoTo {
                line: 2,
                found: Some(found),
            };
            view.go_to(go_to, window, cx);
        });
        cx.run_until_parked();

        assert_near(offset_x(&view, cx), offset_showing_the_end(&view, cx));
    }

    #[gpui::test]
    fn a_selection_grown_past_the_edge_by_keys_shows_the_end_that_moved(cx: &mut TestAppContext) {
        let (view, cx) = tab_with_a_far_word(cx);

        cx.simulate_keystrokes("shift-end");
        cx.run_until_parked();
        assert_near(offset_x(&view, cx), offset_showing_the_end(&view, cx));

        cx.simulate_keystrokes("shift-home");
        cx.run_until_parked();
        assert_eq!(offset_x(&view, cx), 0.0);
    }

    #[gpui::test]
    fn a_drag_held_past_the_side_scrolls_the_text_until_its_end(cx: &mut TestAppContext) {
        let (view, cx) = tab_with_a_far_word(cx);
        cx.simulate_resize(gpui::size(px(TAB_WIDTH), px(400.0)));
        cx.run_until_parked();
        let left = gpui::MouseButton::Left;
        let none = gpui::Modifiers::none();

        cx.simulate_mouse_down(point(px(200.0), px(150.0)), left, none);
        cx.simulate_mouse_move(point(px(TAB_WIDTH + 30.0), px(150.0)), left, none);
        let held_for = |steps: u32, cx: &mut VisualTestContext| {
            for _ in 0..steps {
                cx.executor().advance_clock(AUTOSCROLL_INTERVAL);
                cx.run_until_parked();
            }
            offset_x(&view, cx)
        };

        let after_three = held_for(3, cx);
        assert_near(after_three, 3.0 * row_height(FONT_SIZE));
        let at_the_end = held_for(200, cx);
        assert_near(
            at_the_end,
            offset_showing_the_end(&view, cx) + ROOM_AFTER_TEXT,
        );
        cx.simulate_mouse_up(point(px(200.0), px(150.0)), left, none);
        assert_eq!(held_for(3, cx), at_the_end);
    }
}
