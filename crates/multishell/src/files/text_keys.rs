//! Keys that scroll a file's text, and Shift with them growing the selection
//! from its caret. No caret is drawn; see Docs/design/files/file-tabs.md.

use gpui::{Action, App, Context, ScrollHandle, Window, point, px};
use multishell_core::model::settings::ShortcutPlatform;
use multishell_core::shared::cycle_direction::CycleDirection;
use unicode_segmentation::UnicodeSegmentation;

use super::diff_rows::DiffRow;
use super::diff_view::row_height;
use super::file_font;
use super::file_tab::{FileTab, Shown};
use super::file_tab_selection::{column_rows, searched_column};
use super::sideways_scroll::TextToShow;
use super::text_selection::{TextPoint, TextSelection};
use crate::app::{Shortcut, window_keys};

/// How far one key goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stride {
    Character,
    Row,
    Page,
    /// All the way to the first or last row.
    Whole,
}

#[derive(Clone, PartialEq, Action)]
#[action(namespace = files, no_json)]
pub(super) struct ScrollText {
    pub(super) stride: Stride,
    pub(super) direction: CycleDirection,
}

#[derive(Clone, PartialEq, Action)]
#[action(namespace = files, no_json)]
pub(super) struct GrowSelection {
    pub(super) stride: Stride,
    pub(super) direction: CycleDirection,
}

pub(super) fn shortcuts(platform: ShortcutPlatform) -> Vec<Shortcut> {
    use CycleDirection::{Next, Previous};
    let scroll = |keys, stride, direction| -> Shortcut {
        (keys, Box::new(ScrollText { stride, direction }))
    };
    let grow = |keys, stride, direction| -> Shortcut {
        (keys, Box::new(GrowSelection { stride, direction }))
    };
    vec![
        scroll("up", Stride::Row, Previous),
        scroll("down", Stride::Row, Next),
        scroll("pageup", Stride::Page, Previous),
        scroll("pagedown", Stride::Page, Next),
        scroll("home", Stride::Whole, Previous),
        scroll("end", Stride::Whole, Next),
        scroll(
            window_keys(platform, "cmd-up", "ctrl-home"),
            Stride::Whole,
            Previous,
        ),
        scroll(
            window_keys(platform, "cmd-down", "ctrl-end"),
            Stride::Whole,
            Next,
        ),
        grow("shift-left", Stride::Character, Previous),
        grow("shift-right", Stride::Character, Next),
        grow("shift-up", Stride::Row, Previous),
        grow("shift-down", Stride::Row, Next),
        grow("shift-pageup", Stride::Page, Previous),
        grow("shift-pagedown", Stride::Page, Next),
        grow("shift-home", Stride::Whole, Previous),
        grow("shift-end", Stride::Whole, Next),
        grow(
            window_keys(platform, "cmd-shift-up", "ctrl-shift-home"),
            Stride::Whole,
            Previous,
        ),
        grow(
            window_keys(platform, "cmd-shift-down", "ctrl-shift-end"),
            Stride::Whole,
            Next,
        ),
    ]
}

/// The end of a selection the keys move, and the column a run of Up and Down
/// began in, so a short row between keeps it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Caret {
    pub(super) point: TextPoint,
    column: usize,
}

impl Caret {
    /// `last` where no other selection came since it, else afresh at `point`.
    pub(super) fn at(point: TextPoint, rows: &[DiffRow], last: Option<Caret>) -> Caret {
        last.filter(|caret| caret.point == point)
            .unwrap_or_else(|| {
                let before = rows
                    .get(point.row)
                    .and_then(|row| row.text.get(..point.offset));
                Caret {
                    point,
                    column: before.map_or(0, |text| text.graphemes(true).count()),
                }
            })
    }
}

/// `caret` moved over the rows `shown`, held to the first one's start and the
/// last one's end.
pub(super) fn moved_caret(
    rows: &[DiffRow],
    shown: &[usize],
    caret: Caret,
    stride: Stride,
    direction: CycleDirection,
    rows_per_page: usize,
) -> Caret {
    let Some(last) = shown.len().checked_sub(1) else {
        return caret;
    };
    let text_of = |index: usize| {
        shown
            .get(index)
            .and_then(|row| rows.get(*row))
            .map_or("", |row| row.text.as_ref())
    };
    let at = |index: usize, offset: usize| TextPoint {
        row: shown.get(index).copied().unwrap_or_default(),
        offset,
    };
    let end = |index: usize| at(index, text_of(index).len());
    let index = shown
        .partition_point(|row| *row < caret.point.row)
        .min(last);
    let offset = caret.point.offset.min(text_of(index).len());
    let is_next = direction == CycleDirection::Next;
    let by_rows = |count: usize| {
        let target = match direction {
            CycleDirection::Next => index + count,
            CycleDirection::Previous if count > index => {
                return Caret {
                    point: at(0, 0),
                    ..caret
                };
            }
            CycleDirection::Previous => index - count,
        };
        if target > last {
            return Caret {
                point: end(last),
                ..caret
            };
        }
        let text = text_of(target);
        let offset = text
            .grapheme_indices(true)
            .nth(caret.column)
            .map_or(text.len(), |(offset, _)| offset);
        Caret {
            point: at(target, offset),
            ..caret
        }
    };
    let moved = match (stride, is_next) {
        (Stride::Row, _) => return by_rows(1),
        (Stride::Page, _) => return by_rows(rows_per_page),
        (Stride::Whole, false) => at(0, 0),
        (Stride::Whole, true) => end(last),
        (Stride::Character, true) => match text_of(index)
            .get(offset..)
            .and_then(|rest| rest.graphemes(true).next())
        {
            Some(next) => at(index, offset + next.len()),
            None if index < last => at(index + 1, 0),
            None => end(last),
        },
        (Stride::Character, false) => match text_of(index)
            .get(..offset)
            .and_then(|before| before.graphemes(true).next_back())
        {
            Some(previous) => at(index, offset - previous.len()),
            None if index > 0 => end(index - 1),
            None => at(0, 0),
        },
    };
    Caret::at(moved, rows, None)
}

/// The rows a page moves by: those in view but one, kept for the eye.
pub(super) fn rows_per_page(view_height: f32, row_height: f32) -> usize {
    ((view_height / row_height).floor() as usize)
        .saturating_sub(1)
        .max(1)
}

pub(super) fn scroll_by(handle: &ScrollHandle, distance: f32, direction: CycleDirection) {
    scroll_down(
        handle,
        match direction {
            CycleDirection::Next => distance,
            CycleDirection::Previous => -distance,
        },
    );
}

/// Up for a negative distance, stopping at either end.
fn scroll_down(handle: &ScrollHandle, distance: f32) {
    let (offset, furthest) = (handle.offset(), handle.max_offset());
    let y = (f32::from(offset.y) - distance).clamp(-f32::from(furthest.y), 0.0);
    handle.set_offset(point(offset.x, px(y)));
}

impl FileTab {
    fn page_rows(&self, cx: &App) -> usize {
        let height = self.list.0.borrow().base_handle.bounds().size.height;
        rows_per_page(f32::from(height), row_height(file_font(cx).1))
    }

    /// Down for a positive distance, stopping at either end.
    pub(super) fn scroll_rows_by(&self, distance: f32) {
        scroll_down(&self.list.0.borrow().base_handle, distance);
    }

    pub(super) fn scroll_text(
        &mut self,
        action: &ScrollText,
        window: &mut Window,
        cx: &mut Context<FileTab>,
    ) {
        if !self.focus_handle.is_focused(window) {
            return cx.propagate();
        }
        if let Some(page) = &self.page {
            return page
                .view
                .update(cx, |page, cx| page.scroll_by_key(action, cx));
        }
        let height = row_height(file_font(cx).1);
        let distance = match action.stride {
            Stride::Character | Stride::Row => height,
            Stride::Page => height * self.page_rows(cx) as f32,
            Stride::Whole => f32::INFINITY,
        };
        scroll_by(
            &self.list.0.borrow().base_handle,
            distance,
            action.direction,
        );
        cx.notify();
    }

    /// From the selection's caret, or with nothing selected, the first row in view.
    pub(super) fn grow_selection(
        &mut self,
        action: &GrowSelection,
        window: &mut Window,
        cx: &mut Context<FileTab>,
    ) {
        if !self.focus_handle.is_focused(window) {
            return cx.propagate();
        }
        let Shown::Text(rows) = &self.shown else {
            return;
        };
        if self.page.is_some() {
            return;
        }
        let selection = self.shown_selection(cx).cloned().unwrap_or_else(|| {
            let top = TextPoint {
                row: self.rows_in_view(cx).start,
                offset: 0,
            };
            TextSelection::of(searched_column(rows, cx), top..top)
        });
        let Some(drawn) = column_rows(rows, selection.column) else {
            return;
        };
        let shown: Vec<usize> = (0..drawn.len()).collect();
        let caret = moved_caret(
            drawn,
            &shown,
            Caret::at(selection.caret(), drawn, self.last_caret),
            action.stride,
            action.direction,
            self.page_rows(cx),
        );
        self.select(selection.with_caret(caret.point), cx);
        self.last_caret = Some(caret);
        self.show_text(TextToShow::caret(selection.column, caret.point));
        self.write_selection_clipboard(cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use multishell_daemon::{DiffLine, LineKind};

    use super::super::diff_rows::FileRows;
    use super::*;

    fn rows(texts: &[&str]) -> Vec<DiffRow> {
        let lines: Vec<DiffLine> = texts
            .iter()
            .map(|text| DiffLine::new(LineKind::Context, None, None, text))
            .collect();
        FileRows::build(&lines, false, false).unified
    }

    fn at(row: usize, offset: usize) -> TextPoint {
        TextPoint { row, offset }
    }

    /// Where each key in turn leaves a caret that starts at `from`.
    fn walked(
        rows: &[DiffRow],
        shown: &[usize],
        from: TextPoint,
        keys: &[(Stride, CycleDirection)],
    ) -> Vec<TextPoint> {
        let mut caret = Caret::at(from, rows, None);
        keys.iter()
            .map(|(stride, direction)| {
                caret = moved_caret(rows, shown, caret, *stride, *direction, 2);
                caret.point
            })
            .collect()
    }

    const NEXT: CycleDirection = CycleDirection::Next;
    const PREVIOUS: CycleDirection = CycleDirection::Previous;

    #[test]
    fn a_run_of_rows_keeps_its_column_past_a_short_one_and_stops_at_the_ends() {
        let rows = rows(&["alpha", "b", "gamma"]);
        let down = (Stride::Row, NEXT);
        assert_eq!(
            walked(&rows, &[0, 1, 2], at(0, 4), &[down, down, down]),
            [at(1, 1), at(2, 4), at(2, 5)]
        );
        let up = (Stride::Row, PREVIOUS);
        assert_eq!(
            walked(&rows, &[0, 1, 2], at(1, 1), &[up, up]),
            [at(0, 1), at(0, 0)]
        );
    }

    #[test]
    fn a_character_is_a_whole_grapheme_and_goes_on_past_a_rows_ends() {
        let rows = rows(&["e\u{0301}", "b"]);
        let right = (Stride::Character, NEXT);
        assert_eq!(
            walked(&rows, &[0, 1], at(0, 0), &[right; 4]),
            [at(0, 3), at(1, 0), at(1, 1), at(1, 1)]
        );
        let left = (Stride::Character, PREVIOUS);
        assert_eq!(
            walked(&rows, &[0, 1], at(1, 0), &[left; 3]),
            [at(0, 3), at(0, 0), at(0, 0)]
        );
    }

    #[test]
    fn a_page_and_the_ends_count_only_the_rows_shown() {
        let rows = rows(&["a", "b", "c", "d", "e", "f"]);
        let shown = [0, 1, 4, 5];
        let page = (Stride::Page, NEXT);
        assert_eq!(
            walked(&rows, &shown, at(0, 0), &[page, page]),
            [at(4, 0), at(5, 1)]
        );
        assert_eq!(
            walked(
                &rows,
                &shown,
                at(4, 0),
                &[(Stride::Whole, PREVIOUS), (Stride::Whole, NEXT)]
            ),
            [at(0, 0), at(5, 1)]
        );
    }

    #[test]
    fn a_page_keeps_one_row_of_the_last_and_is_never_nothing() {
        assert_eq!(rows_per_page(205.0, 20.0), 9);
        assert_eq!(rows_per_page(10.0, 20.0), 1);
    }
}
