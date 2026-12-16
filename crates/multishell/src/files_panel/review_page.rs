//! The Review page: the worktree's comments by file, or what says it has none,
//! over the foot that sends them. See Docs/design/files/review-comments.md.

use gpui::{AnyElement, Context, StyleRefinement, Window, div, prelude::*};

use super::FilesPanel;
use crate::components::empty_page::empty_page;
use crate::icons::Icon;
use crate::metrics::Metrics;
use crate::review_comments::comments_in;
use crate::theme::{InterfaceSection, Theme};
use crate::words::t;

pub(super) fn review_page(
    panel: &FilesPanel,
    theme: &Theme,
    metrics: Metrics,
    window: &Window,
    cx: &mut Context<FilesPanel>,
) -> AnyElement {
    let page = div().flex_1().min_h_0().flex().flex_col();
    let Some(worktree) = &panel.worktree else {
        return page.into_any_element();
    };
    let width = panel.width;
    panel
        .review_foot
        .update(cx, |foot, _| foot.place(worktree, width));
    let rows = panel.review_rows.clone();
    let body = if comments_in(worktree, cx).is_empty() {
        let (title, hint) = (t!("review-empty"), t!("review-empty-hint"));
        let section = InterfaceSection::FilesPanel;
        let glyph = Icon::SpeechBubble;
        empty_page(glyph, title, Some(hint), section, theme, metrics).into_any_element()
    } else if window.is_a11y_active() {
        // GPUI leaves a cached view's nodes out of the tree a screen reader is read.
        div().flex_1().min_h_0().child(rows).into_any_element()
    } else {
        let filling = StyleRefinement::default().flex_1().min_h_0();
        rows.cached(filling).into_any_element()
    };
    page.child(body)
        .child(panel.review_foot.clone())
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::SystemTime;

    use gpui::{Modifiers, MouseButton, VisualTestContext};
    use multishell_core::model::review_comment::{DiffSide, ReviewComment};
    use multishell_core::model::settings::ChangeScope;

    use super::super::tests::{PanelWindow, REPOSITORY, panel_window};
    use super::super::{PanelPage, set_page};
    use super::*;
    use crate::components::glyph_tabs::WAITING_DOT_SELECTOR;
    use crate::components::scroll_bar::drag_thumb_for_test;
    use crate::files_panel::review_rows::SCROLL_BAR;
    use crate::review_comments::{
        change_comments, select_comment, selected_comment, set_comments_for_test,
    };
    use crate::spoken::nodes_for_test::SpokenNodes;

    fn comment(path: &str, line: u32, text: &str) -> ReviewComment {
        ReviewComment::new(
            path.to_owned(),
            DiffSide::OnDisk,
            ChangeScope::Modified,
            line..=line,
            vec!["one".to_owned()],
            text.to_owned(),
        )
    }

    fn sent(mut comment: ReviewComment) -> ReviewComment {
        comment.mark_sent("Codex", SystemTime::now());
        comment
    }

    fn page_listing(comments: Vec<ReviewComment>) -> (PanelWindow, VisualTestContext) {
        let panel = panel_window();
        let reviews = panel.folder.path().join("reviews");
        panel.cx.update(|cx| {
            set_comments_for_test(reviews, cx);
            change_comments(&PathBuf::from(REPOSITORY), cx, |it| *it = comments);
            set_page(PanelPage::Review, cx);
        });
        let visual = VisualTestContext::from_window(panel.window.into(), &panel.cx);
        visual.run_until_parked();
        (panel, visual)
    }

    fn bounds_of(selector: &str, cx: &mut VisualTestContext) -> Option<gpui::Bounds<gpui::Pixels>> {
        cx.debug_bounds(Box::leak(selector.to_owned().into_boxed_str()))
    }

    fn click(selector: &str, cx: &mut VisualTestContext) {
        let target = bounds_of(selector, cx).unwrap();
        cx.simulate_click(target.center(), Modifiers::none());
        cx.run_until_parked();
    }

    fn texts(cx: &mut VisualTestContext) -> Vec<String> {
        cx.update(|_, cx| {
            let comments = comments_in(&PathBuf::from(REPOSITORY), cx).iter();
            comments.map(|it| it.text().to_owned()).collect()
        })
    }

    #[test]
    fn a_files_name_opens_its_tab_and_a_comments_row_shows_its_card() {
        let (first, second) = (
            comment("src/a.rs", 3, "First"),
            comment("b.rs", 1, "Second"),
        );
        let (first_id, second_id) = (first.id, second.id);
        let (panel, mut cx) = page_listing(vec![first, second]);
        let row = |id| format!("review-row {id}");
        let top =
            |selector: &str, cx: &mut VisualTestContext| bounds_of(selector, cx).unwrap().top();
        assert!(top(&row(second_id), &mut cx) < top("review-file src/a.rs", &mut cx));

        click("review-file src/a.rs", &mut cx);
        click(&row(first_id), &mut cx);

        assert_eq!(panel.opened(), [("src/a.rs".to_owned(), None)]);
        assert_eq!(*panel.comments_shown.borrow(), [first_id]);
    }

    #[test]
    fn dragging_the_scroll_bar_moves_the_rows_kept_drawn() {
        let comments: Vec<_> = (1..=60).map(|line| comment("a.rs", line, "Long")).collect();
        let (_panel, mut cx) = page_listing(comments);
        let top = |cx: &mut VisualTestContext| bounds_of("review-file a.rs", cx).unwrap().top();
        let before = top(&mut cx);

        drag_thumb_for_test(SCROLL_BAR, 200.0, &mut cx);

        assert!(top(&mut cx) < before);
    }

    #[test]
    fn a_rows_menu_removes_its_comment_and_clear_sent_leaves_those_waiting() {
        let comments = vec![
            comment("a.rs", 1, "Waiting"),
            sent(comment("a.rs", 2, "Sent")),
            sent(comment("a.rs", 3, "Read")),
        ];
        let read = comments[2].id;
        let (_panel, mut cx) = page_listing(comments);

        let row = bounds_of(&format!("review-row {read}"), &mut cx).unwrap();
        cx.simulate_mouse_down(row.center(), MouseButton::Right, Modifiers::none());
        cx.simulate_mouse_up(row.center(), MouseButton::Right, Modifiers::none());
        cx.run_until_parked();
        click("context-menu-item 0", &mut cx);
        assert_eq!(texts(&mut cx), ["Waiting", "Sent"]);

        click("review-clear-sent", &mut cx);
        assert_eq!(texts(&mut cx), ["Waiting"]);
        assert!(bounds_of("review-clear-sent", &mut cx).is_none());
    }

    #[test]
    fn each_file_and_comment_is_read_whole_with_a_button_that_takes_the_comment_off() {
        let elsewhere = ReviewComment::new(
            "src/a.rs".to_owned(),
            DiffSide::Committed,
            ChangeScope::Branch,
            7..=8,
            vec!["one".to_owned()],
            "Why?".to_owned(),
        );
        let first = comment("src/a.rs", 3, "First\nand on\nand on");
        let selected = first.id;
        let (panel, mut cx) = page_listing(vec![first, sent(elsewhere)]);
        panel
            .cx
            .update(|cx| select_comment(&PathBuf::from(REPOSITORY), selected, cx));

        let spoken = SpokenNodes::of(&mut cx);

        let buttons = spoken.labels("Button");
        for label in [
            "Clear sent",
            "Line 3, To send, First\nand on\nand on, selected",
            "Removed lines 7–8, (Branch), Sent to Codex, Why?",
        ] {
            assert!(buttons.contains(&label), "{label} in {buttons:?}");
        }
        assert_eq!(
            spoken.labelled("a.rs, 1 to send")[0].description,
            "src/a.rs"
        );
        for remove in ["Delete", "Dismiss"] {
            let removes = spoken.labelled(remove);
            assert_eq!(removes.len(), 1, "{remove}");
            assert_eq!(removes[0].actions, ["Click"]);
        }
    }

    #[test]
    fn a_comments_row_spans_the_panel_so_its_highlight_does() {
        let only = comment("a.rs", 1, "Waiting");
        let row = format!("review-row {}", only.id);
        let (panel, mut cx) = page_listing(vec![only]);
        let width = panel.window.read_with(&panel.cx, |it, _| it.width).unwrap();

        let drawn = bounds_of(&row, &mut cx).unwrap();

        let (left, drawn_width) = (f32::from(drawn.left()), f32::from(drawn.size.width));
        assert_eq!((left, drawn_width), (0.0, width));
    }

    #[test]
    fn a_long_comment_is_cut_to_two_lines() {
        let (short, long) = (
            comment("a.rs", 1, "One\nTwo"),
            comment("a.rs", 2, &"word ".repeat(200)),
        );
        let many = comment("a.rs", 3, &"line\n".repeat(40));
        let ids = [short.id, long.id, many.id];
        let (_panel, mut cx) = page_listing(vec![short, long, many]);

        let heights = ids.map(|id| {
            let row = bounds_of(&format!("review-row {id}"), &mut cx).unwrap();
            f32::from(row.size.height).round()
        });

        assert_eq!(heights, [heights[0]; 3]);
    }

    #[test]
    fn reviews_glyph_has_its_dot_until_the_page_shows_or_nothing_waits() {
        let (panel, mut cx) = page_listing(vec![comment("a.rs", 1, "Waiting")]);
        let has_dot = |cx: &mut VisualTestContext| {
            cx.run_until_parked();
            bounds_of(WAITING_DOT_SELECTOR, cx).is_some()
        };
        assert!(!has_dot(&mut cx));

        panel.cx.update(|cx| set_page(PanelPage::Files, cx));
        assert!(has_dot(&mut cx));

        panel.cx.update(|cx| {
            let worktree = PathBuf::from(REPOSITORY);
            change_comments(&worktree, cx, |it| {
                it[0].mark_sent("Codex", SystemTime::now())
            });
        });
        assert!(!has_dot(&mut cx));
    }

    #[test]
    fn a_selection_goes_with_its_worktrees_comments() {
        let (panel, _cx) = page_listing(vec![comment("a.rs", 1, "Waiting")]);
        let worktree = PathBuf::from(REPOSITORY);
        panel.cx.update(|cx| {
            let id = comments_in(&worktree, cx)[0].id;
            select_comment(&worktree, id, cx);
            assert_eq!(selected_comment(&worktree, cx), Some(id));

            crate::review_comments::release_review_files(std::slice::from_ref(&worktree), cx);

            assert_eq!(selected_comment(&worktree, cx), None);
        });
    }
}
