//! Going to a line the Search page found, or to a review comment.

use gpui::{Context, Focusable, Window};
use multishell_core::model::review_comment::ReviewCommentId;

use super::super::diff::find_matches::LineMatch;
use super::super::file_reads::shows_split;
use super::super::review::HostsReviewCards;
use super::FileTab;
use crate::find::HasFindBar;
use crate::workspace::worktree_in_view;

/// A line to bring into view once the rows come, and what the Search page
/// found on it.
#[derive(Clone, Debug)]
pub(crate) struct GoTo {
    pub(crate) line: usize,
    pub(crate) found: Option<LineMatch>,
}

impl FileTab {
    /// A Search page's hit: its line brought into view and its match selected.
    pub(crate) fn go_to(&mut self, go_to: GoTo, window: &mut Window, cx: &mut Context<FileTab>) {
        if self.shows_page_in_browser(cx) {
            return;
        }
        self.forget_place();
        if let Some(found) = &go_to.found {
            self.show_find_text(&found.text, window, cx);
            // The worktree may have left view while the host answered.
            if worktree_in_view(cx) == Some(&self.worktree) {
                let field = self.bring_up_find_field(window, cx);
                window.focus(&field.focus_handle(cx), cx);
                cx.notify();
            }
        }
        self.go_to = Some(go_to);
        self.apply_go_to(cx);
    }

    #[cfg(test)]
    pub(crate) fn line_to_show_for_test(&self) -> Option<usize> {
        self.go_to.as_ref().map(|it| it.line)
    }

    /// A Review row's comment, whose card is shown over the place kept for the tab.
    pub(crate) fn go_to_comment(&mut self, id: ReviewCommentId, cx: &mut Context<FileTab>) {
        self.go_to = None;
        self.reveal_comment(id, cx);
    }

    /// Waits for a read on its way, the rows shown being older than the search.
    pub(super) fn apply_go_to(&mut self, cx: &mut Context<FileTab>) {
        if self.reading.is_some() {
            return;
        }
        // A page's lines are not the file's, so its find selects its first match.
        if self.shows_page(cx) {
            self.go_to = None;
            return;
        }
        let Some(rows) = self.rows().cloned() else {
            return;
        };
        let Some(go_to) = self.go_to.take() else {
            return;
        };
        let line = u32::try_from(go_to.line).unwrap_or(u32::MAX);
        let Some((row, drawn)) = rows
            .searched(shows_split(&rows, cx))
            .iter()
            .enumerate()
            .find(|(_, row)| row.new_number == Some(line))
        else {
            return;
        };
        let is_match_there = go_to
            .found
            .as_ref()
            .is_some_and(|found| self.find.select_at(row, drawn.drawn_offset(found.column)));
        if is_match_there {
            self.show_found_match(cx);
        } else {
            self.reveal_row(row, cx);
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use multishell_ui::appearance::set_default_appearance_for_test;

    use std::sync::Arc;

    use gpui::{Entity, Task};
    use multishell_core::shared::cycle_direction::CycleDirection;

    use super::super::super::drag_selecting::DragSelecting;
    use super::super::super::file_reads::Built;
    use super::super::Shown;
    use super::super::tests::{clipboard_text, show_rows, shown_tab, three_rows, unread_tab};
    use super::*;

    fn line_three_with_points() -> GoTo {
        GoTo {
            line: 3,
            found: Some(LineMatch {
                text: "points".to_owned(),
                column: 0,
            }),
        }
    }

    #[gpui::test]
    fn the_search_pages_line_keeps_find_on_its_match_once_the_field_settles(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(set_default_appearance_for_test);
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut view = unread_tab(cx);
            view.shown = Shown::Text(Arc::new(three_rows()));
            view
        });

        view.update_in(cx, |view, window, cx| {
            view.go_to(line_three_with_points(), window, cx);
        });
        cx.run_until_parked();

        let selected = view.read_with(cx, |view, _| {
            view.find.selected_match().map(|found| found.at)
        });
        assert_eq!(selected, Some(2));
    }

    #[gpui::test]
    fn the_search_pages_line_holds_when_the_file_is_read_after_it_opens(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(set_default_appearance_for_test);
        let (view, cx) = cx.add_window_view(|_, cx| unread_tab(cx));

        view.update_in(cx, |view, window, cx| {
            view.go_to(line_three_with_points(), window, cx);
        });
        cx.run_until_parked();
        view.update(cx, |view, cx| {
            view.land(Built::Text(three_rows()), false, cx)
        });
        cx.run_until_parked();

        let selected = view.read_with(cx, |view, _| {
            view.find.selected_match().map(|found| found.at)
        });
        assert_eq!(selected, Some(2));
    }

    fn match_at(line: usize, text: &str, column: usize) -> GoTo {
        let found = Some(LineMatch {
            text: text.to_owned(),
            column,
        });
        GoTo { line, found }
    }

    fn chosen(view: &Entity<FileTab>, cx: &mut gpui::VisualTestContext) -> Option<(usize, usize)> {
        view.read_with(cx, |view, _| {
            let found = view.find.selected_match()?;
            Some((found.at, found.range.start))
        })
    }

    #[gpui::test]
    fn a_search_line_selects_the_match_at_its_column_past_the_lines_tabs(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = shown_tab(cx);
        show_rows(&view, &[" total", " \ttotals + total\tx", " end"], cx);

        view.update_in(cx, |view, window, cx| {
            view.go_to(match_at(2, "total", 10), window, cx);
        });
        assert_eq!(chosen(&view, cx), Some((1, 13)));
        view.update_in(cx, |view, window, cx| {
            view.go_to(match_at(2, "total\tx", 10), window, cx);
        });
        assert_eq!(chosen(&view, cx), Some((1, 13)));
    }

    #[gpui::test]
    fn a_search_line_waits_for_the_read_on_its_way_unless_a_step_moves_on(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = shown_tab(cx);
        show_rows(&view, &[" total", " b"], cx);
        let newer = [" b", " b", " total", " total"];
        for (steps, expected) in [(0, (3, 0)), (1, (2, 0))] {
            view.update_in(cx, |view, window, cx| {
                view.reading = Some(Task::ready(()));
                view.go_to(match_at(4, "total", 0), window, cx);
                for _ in 0..steps {
                    view.step_find(CycleDirection::Next, cx);
                }
                view.reading = None;
            });
            show_rows(&view, &newer, cx);
            assert_eq!(chosen(&view, cx), Some(expected), "{steps}");
            show_rows(&view, &[" total", " b"], cx);
        }
    }

    #[gpui::test]
    fn the_match_find_lands_on_is_what_copy_takes(cx: &mut gpui::TestAppContext) {
        let (view, cx) = shown_tab(cx);

        view.update_in(cx, |view, window, cx| {
            view.go_to(line_three_with_points(), window, cx);
        });
        cx.run_until_parked();
        view.update(cx, |view, cx| view.copy_selection(cx));

        assert_eq!(clipboard_text(cx).as_deref(), Some("points"));
    }
}
