//! Keys that scroll a file's text, and Shift with them growing the selection
//! from its caret. No caret is drawn; see docs/design/files/file-tabs.md.

use gpui::{Action, App, Context, Window, point, px};
use multishell_core::model::settings::ShortcutPlatform;
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_ui::key_binding::Shortcut;
use multishell_ui::metrics::rows_per_page;
use multishell_ui::selection_keys::{
    KEEPS_SELECTION_TO_AN_END, next_word_end, previous_word_start,
};
use unicode_segmentation::UnicodeSegmentation;

use super::diff::diff_rows::DiffRow;
use super::diff::text_selection::{TextPoint, TextSelection, column_rows};
use super::diff_view::row_height;
use super::drag_selecting::DragSelecting;
use super::file_font;
use super::file_tab::{FileTab, Shown};
use super::file_tab_selection::searched_column;
use super::sideways_scroll::TextToShow;

/// Picks `mac` on macOS and `other` elsewhere.
pub(super) fn window_keys(
    platform: ShortcutPlatform,
    mac: &'static str,
    other: &'static str,
) -> &'static str {
    match platform {
        ShortcutPlatform::Linux => other,
        ShortcutPlatform::Mac => mac,
    }
}

/// How far one key goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stride {
    Character,
    Word,
    /// To the row's start or end.
    RowEnd,
    /// The same, and from there on to the next row's.
    Paragraph,
    Row,
    Page,
    /// All the way to the first or last row.
    Whole,
}

impl Stride {
    fn goes_to_an_end(self) -> bool {
        matches!(self, Stride::RowEnd | Stride::Paragraph | Stride::Whole)
    }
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
    let mut shortcuts = vec![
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
        grow(
            window_keys(platform, "alt-shift-left", "ctrl-shift-left"),
            Stride::Word,
            Previous,
        ),
        grow(
            window_keys(platform, "alt-shift-right", "ctrl-shift-right"),
            Stride::Word,
            Next,
        ),
    ];
    if platform == ShortcutPlatform::Mac {
        shortcuts.extend([
            grow("cmd-shift-left", Stride::RowEnd, Previous),
            grow("cmd-shift-right", Stride::RowEnd, Next),
            grow("alt-shift-up", Stride::Paragraph, Previous),
            grow("alt-shift-down", Stride::Paragraph, Next),
        ]);
    }
    shortcuts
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

/// `selection` grown by one key over the rows `shown`, and its caret, which goes on from `last`
/// where no other selection came since.
pub(super) fn grown_by_a_key(
    selection: &TextSelection,
    action: &GrowSelection,
    rows: &[DiffRow],
    shown: &[usize],
    last: Option<Caret>,
    rows_per_page: usize,
) -> (TextSelection, Caret) {
    let GrowSelection { stride, direction } = *action;
    let held = if KEEPS_SELECTION_TO_AN_END && stride.goes_to_an_end() {
        selection.turned(direction)
    } else {
        selection.clone()
    };
    let caret = Caret::at(held.caret(), rows, last);
    let caret = moved_caret(rows, shown, caret, stride, direction, rows_per_page);
    (held.with_caret(caret.point), caret)
}

/// `caret` moved over the rows `shown`, held to the first one's start and the
/// last one's end.
fn moved_caret(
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
        (Stride::Word, true) => (index..=last)
            .find_map(|row| {
                let from = if row == index { offset } else { 0 };
                Some(at(row, next_word_end(text_of(row), from)?))
            })
            .unwrap_or_else(|| end(last)),
        (Stride::Word, false) => (0..=index)
            .rev()
            .find_map(|row| {
                let text = text_of(row);
                let from = if row == index { offset } else { text.len() };
                Some(at(row, previous_word_start(text, from)?))
            })
            .unwrap_or_else(|| at(0, 0)),
        (Stride::Paragraph, true) if offset == text_of(index).len() => end((index + 1).min(last)),
        (Stride::Paragraph, false) if offset == 0 => at(index.saturating_sub(1), 0),
        (Stride::RowEnd | Stride::Paragraph, true) => end(index),
        (Stride::RowEnd | Stride::Paragraph, false) => at(index, 0),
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

impl FileTab {
    fn page_rows(&self, cx: &App) -> usize {
        let height = self.list.0.borrow().base_handle.bounds().size.height;
        rows_per_page(f32::from(height), row_height(file_font(cx).1))
    }

    /// Down for a positive distance, stopping at either end.
    pub(super) fn scroll_rows_by(&self, distance: f32) {
        let handle = self.list.0.borrow().base_handle.clone();
        let (offset, furthest) = (handle.offset(), handle.max_offset());
        let y = (f32::from(offset.y) - distance).clamp(-f32::from(furthest.y), 0.0);
        handle.set_offset(point(offset.x, px(y)));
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
        if self.shows_page(cx) {
            return;
        }
        let height = row_height(file_font(cx).1);
        let distance = match action.stride {
            Stride::Page => height * self.page_rows(cx) as f32,
            Stride::Whole => f32::INFINITY,
            _ => height,
        };
        self.scroll_rows_by(match action.direction {
            CycleDirection::Next => distance,
            CycleDirection::Previous => -distance,
        });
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
        if self.shows_page(cx) {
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
        let page = self.page_rows(cx);
        let (grown, caret) =
            grown_by_a_key(&selection, action, drawn, &shown, self.last_caret, page);
        self.select(grown, cx);
        self.last_caret = Some(caret);
        self.show_text(TextToShow::caret(selection.column, caret.point));
        self.write_selection_clipboard(cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use std::ops::Range;

    use multishell_daemon::{DiffLine, LineKind};

    use super::super::diff::diff_rows::FileRows;
    use super::super::diff::text_selection::SelectedColumn;
    use super::*;

    fn selected_from(
        rows: &[DiffRow],
        from: Range<TextPoint>,
        keys: &[(Stride, CycleDirection)],
    ) -> Range<TextPoint> {
        let shown: Vec<usize> = (0..rows.len()).collect();
        let (mut selection, mut caret) = (TextSelection::of(SelectedColumn::Unified, from), None);
        for (stride, direction) in keys.iter().copied() {
            let action = GrowSelection { stride, direction };
            let (grown, moved) = grown_by_a_key(&selection, &action, rows, &shown, caret, 2);
            (selection, caret) = (grown, Some(moved));
        }
        selection.range
    }

    fn rows(texts: &[&str]) -> Vec<DiffRow> {
        let lines: Vec<DiffLine> = texts
            .iter()
            .map(|text| DiffLine::new(LineKind::Context, None, None, text))
            .collect();
        FileRows::build(&lines, false, false).unified.to_vec()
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
    fn a_word_skips_the_spaces_marks_and_blank_rows_before_the_next() {
        let rows = rows(&["let total = 1;", "", "    done"]);
        let right = (Stride::Word, NEXT);
        assert_eq!(
            walked(&rows, &[0, 1, 2], at(0, 1), &[right; 5]),
            [at(0, 3), at(0, 9), at(0, 13), at(2, 8), at(2, 8)]
        );
        let left = (Stride::Word, PREVIOUS);
        assert_eq!(
            walked(&rows, &[0, 1, 2], at(2, 6), &[left; 5]),
            [at(2, 4), at(0, 12), at(0, 4), at(0, 0), at(0, 0)]
        );
    }

    #[test]
    fn a_paragraph_ends_at_its_row_and_from_there_at_the_next_rows() {
        let rows = rows(&["alpha", "beta"]);
        let down = (Stride::Paragraph, NEXT);
        assert_eq!(
            walked(&rows, &[0, 1], at(0, 2), &[down; 3]),
            [at(0, 5), at(1, 4), at(1, 4)]
        );
        let up = (Stride::Paragraph, PREVIOUS);
        assert_eq!(
            walked(&rows, &[0, 1], at(1, 2), &[up; 3]),
            [at(1, 0), at(0, 0), at(0, 0)]
        );
    }

    #[test]
    fn a_cut_lines_end_is_past_its_mark_and_its_last_word_ends_before_it() {
        let rows = rows(&["x".repeat(10_005).as_str(), "next"]);
        let length = rows[0].text.len();
        let kept = rows[0].text.trim_end_matches('…').len();
        assert!(kept < length);
        assert_eq!(
            walked(&rows, &[0, 1], at(0, 0), &[(Stride::RowEnd, NEXT)]),
            [at(0, length)]
        );
        assert_eq!(
            walked(&rows, &[0, 1], at(0, 0), &[(Stride::Word, NEXT); 2]),
            [at(0, kept), at(1, 4)]
        );
    }

    #[test]
    fn a_word_key_shrinks_a_selection_from_its_caret() {
        let rows = rows(&["one two three"]);
        let keys = [(Stride::Word, NEXT), (Stride::Word, PREVIOUS)];
        assert_eq!(
            selected_from(&rows, at(0, 4)..at(0, 7), &keys),
            at(0, 4)..at(0, 8)
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_key_to_an_end_keeps_what_was_selected_whichever_way_it_goes() {
        let rows = rows(&["one two three", "four"]);
        let from = at(0, 4)..at(0, 7);
        for (stride, end) in [
            (Stride::RowEnd, at(0, 13)),
            (Stride::Paragraph, at(0, 13)),
            (Stride::Whole, at(1, 4)),
        ] {
            let selected = |keys: &[_]| selected_from(&rows, from.clone(), keys);
            assert_eq!(selected(&[(stride, PREVIOUS)]), at(0, 0)..at(0, 7));
            assert_eq!(selected(&[(stride, NEXT)]), at(0, 4)..end);
            assert_eq!(
                selected(&[(stride, PREVIOUS), (stride, NEXT)]),
                at(0, 0)..end
            );
        }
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
}
