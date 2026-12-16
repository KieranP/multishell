//! The Review page: the worktree's comments by file, or what says it has none.
//! See Docs/design/files/review-comments.md.

use gpui::{
    AnyElement, Context, Div, MouseButton, Role, SharedString, Stateful, Window, div, prelude::*,
    px, relative,
};
use multishell_core::model::review_comment::{ReviewComment, ReviewCommentId};
use multishell_core::model::settings::ChangeScope;
use multishell_core::model::worktree::WorktreeId;

use super::empty_page::empty_page;
use super::file_rows::{row_glyph, with_scroll_bar};
use super::pane_toggle::PanelPage;
use super::row_menu::RowMenuTarget;
use super::{FileOpening, FilesPanel, FilesPanelEvent, LIST_SIDE_INSET};
use crate::components::tooltip::WithTooltip;
use crate::files::shown_scope;
use crate::icons::Icon;
use crate::metrics::{GLYPH_BUTTON_CORNER_RADIUS, Metrics, PANEL_SIDE_INSET};
use crate::review_comments::chip::{ReviewChip, chip_pill};
use crate::review_comments::line_label::line_label;
use crate::review_comments::review_groups::{
    ReviewGroup, offers_clear_sent, review_groups, scope_note,
};
use crate::review_comments::{clear_sent_comments, comments_in, selected_comment};
use crate::terminal::MONOSPACED_FAMILY;
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};
use crate::words::t;

const GROUP_GAP: f32 = 8.0;
const LIST_VERTICAL_INSET: f32 = 4.0;
const ROW_SIDE_INSET: f32 = PANEL_SIDE_INSET - LIST_SIDE_INSET;
const FILE_GLYPH_GAP: f32 = 6.0;
const COMMENT_VERTICAL_PADDING: f32 = 6.0;
const COMMENT_LINE_GAP: f32 = 3.0;
const COMMENT_ITEM_GAP: f32 = 6.0;
const COMMENT_TEXT_LINES: usize = 2;
const COMMENT_LINE_HEIGHT: f32 = 1.3;
const SCROLL_BAR: &str = "review-scroll-bar";

pub(super) fn review_page(
    panel: &mut FilesPanel,
    theme: &'static Theme,
    metrics: Metrics,
    window: &mut Window,
    cx: &mut Context<FilesPanel>,
) -> AnyElement {
    let Some(worktree) = panel.worktree.clone() else {
        return div().flex_1().into_any_element();
    };
    let comments = comments_in(&worktree, cx);
    if comments.is_empty() {
        let (title, hint) = (t!("review-empty"), t!("review-empty-hint"));
        return empty_page(Icon::SpeechBubble, title, Some(hint), theme, metrics)
            .into_any_element();
    }
    let offers_clear = offers_clear_sent(comments);
    let groups = review_groups(comments);
    let look = RowLook {
        shown_scope: shown_scope(&worktree, cx),
        selected: selected_comment(&worktree, cx),
        theme,
        metrics,
    };
    let clear = offers_clear.then(|| clear_sent_button(worktree.clone(), theme, metrics));
    let list = div()
        .id("review-comments")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(&panel.review_scroll)
        .flex()
        .flex_col()
        .gap(px(GROUP_GAP))
        .px(px(LIST_SIDE_INSET))
        .py(px(LIST_VERTICAL_INSET))
        .children(clear)
        .children(
            groups
                .iter()
                .map(|group| group_view(group, &worktree, look, cx)),
        );
    let scrolled = panel.review_scroll.clone();
    with_scroll_bar(list, scrolled, SCROLL_BAR, theme, window, cx).into_any_element()
}

#[derive(Clone, Copy)]
struct RowLook {
    shown_scope: ChangeScope,
    selected: Option<ReviewCommentId>,
    theme: &'static Theme,
    metrics: Metrics,
}

fn clear_sent_button(worktree: WorktreeId, theme: &Theme, metrics: Metrics) -> Div {
    let color = |key| theme.interface_color(key, InterfaceSection::FilesPanel);
    let lit = color(InterfaceColorKey::Text);
    div()
        .flex_none()
        .flex()
        .justify_end()
        .px(px(ROW_SIDE_INSET))
        .child(
            div()
                .id("review-clear-sent")
                .debug_selector(|| "review-clear-sent".to_owned())
                .role(Role::Button)
                .text_size(px(metrics.caption()))
                .text_color(color(InterfaceColorKey::TextSecondary))
                .hover(|button| button.text_color(lit))
                .child(t!("review-clear-sent"))
                .on_click(move |_, _, cx| clear_sent_comments(&worktree, cx)),
        )
}

fn group_view(
    group: &ReviewGroup,
    worktree: &WorktreeId,
    look: RowLook,
    cx: &Context<FilesPanel>,
) -> Div {
    let comments = group.comments.iter();
    div()
        .flex_none()
        .flex()
        .flex_col()
        .child(file_row(group, worktree, look, cx))
        .children(comments.map(|comment| comment_row(comment, worktree, look, cx)))
}

/// A click opens the file in its own tab.
fn file_row(
    group: &ReviewGroup,
    worktree: &WorktreeId,
    look: RowLook,
    cx: &Context<FilesPanel>,
) -> Stateful<Div> {
    let RowLook { theme, metrics, .. } = look;
    let color = |key| theme.interface_color(key, InterfaceSection::FilesPanel);
    let tertiary = color(InterfaceColorKey::TextTertiary);
    let name = group.path.rsplit('/').next().unwrap_or(&group.path);
    let count = group.count_text();
    let spoken = match &count {
        Some(count) => format!("{}, {count}", group.path),
        None => group.path.clone(),
    };
    let opening = FileOpening {
        worktree: worktree.clone(),
        path: group.path.clone(),
        line: None,
        found: None,
        page: PanelPage::Review,
    };
    let selector = format!("review-file {}", group.path);
    div()
        .id(SharedString::from(selector.clone()))
        .debug_selector(move || selector)
        .role(Role::Button)
        .aria_label(SharedString::from(spoken))
        .with_tooltip(group.path.clone())
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(FILE_GLYPH_GAP))
        .h(px(metrics.pane_row_height()))
        .px(px(ROW_SIDE_INSET))
        .whitespace_nowrap()
        .child(row_glyph(Icon::Document, tertiary, metrics))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis_middle()
                .text_size(px(metrics.secondary()))
                .text_color(color(InterfaceColorKey::Text))
                .child(SharedString::from(name.to_owned())),
        )
        .children(count.map(|count| {
            div()
                .flex_none()
                .text_size(px(metrics.caption()))
                .text_color(tertiary)
                .child(SharedString::from(count))
        }))
        .on_click(cx.listener(move |_, _, _, cx| {
            cx.emit(FilesPanelEvent::OpenFile(opening.clone()));
        }))
}

/// A click shows the comment's card in a tab.
fn comment_row(
    comment: &ReviewComment,
    worktree: &WorktreeId,
    look: RowLook,
    cx: &Context<FilesPanel>,
) -> Stateful<Div> {
    let RowLook { theme, metrics, .. } = look;
    let color = |key| theme.interface_color(key, InterfaceSection::FilesPanel);
    let tertiary = color(InterfaceColorKey::TextTertiary);
    let id = comment.id;
    let is_selected = look.selected == Some(id);
    let chip = ReviewChip::of(comment);
    let lines = line_label(comment.side, comment.lines());
    let card = t!("review-card", lines = lines.as_str(), state = chip.title());
    let text_height = metrics.secondary() * COMMENT_LINE_HEIGHT * COMMENT_TEXT_LINES as f32;
    let selector = format!("review-row {id}");
    let worktree = worktree.clone();
    let heading = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(COMMENT_ITEM_GAP))
        .text_size(px(metrics.caption()))
        .whitespace_nowrap()
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .font_family(MONOSPACED_FAMILY)
                .text_color(color(InterfaceColorKey::TextSecondary))
                .child(lines),
        )
        .children(scope_note(comment, look.shown_scope).map(|note| {
            div()
                .flex_none()
                .text_color(tertiary)
                .child(SharedString::from(note))
        }))
        .child(div().flex_1())
        .child(chip_pill(&chip, tertiary, theme, metrics));
    div()
        .id(SharedString::from(selector.clone()))
        .debug_selector(move || selector)
        .role(Role::Button)
        .aria_label(SharedString::from(format!("{card}, {}", comment.text())))
        .aria_selected(is_selected)
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(COMMENT_LINE_GAP))
        .py(px(COMMENT_VERTICAL_PADDING))
        .pl(px(ROW_SIDE_INSET + metrics.glyph() + FILE_GLYPH_GAP))
        .pr(px(ROW_SIDE_INSET))
        .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
        .when(is_selected, |row| {
            row.bg(color(InterfaceColorKey::SelectionBackground))
        })
        .child(heading)
        .child(
            div()
                .max_h(px(text_height))
                .overflow_hidden()
                .text_ellipsis()
                .line_clamp(COMMENT_TEXT_LINES)
                .line_height(relative(COMMENT_LINE_HEIGHT))
                .text_size(px(metrics.secondary()))
                .text_color(color(InterfaceColorKey::Text))
                .child(SharedString::from(row_text(comment.text()))),
        )
        .on_click(cx.listener(move |_, _, _, cx| {
            cx.emit(FilesPanelEvent::ShowComment {
                worktree: worktree.clone(),
                comment: id,
            });
        }))
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |panel, event: &gpui::MouseDownEvent, _, cx| {
                panel.open_row_menu(RowMenuTarget::Comment(id), event.position, cx);
            }),
        )
}

/// The comment's first lines: a long one would be laid out whole to be cut.
fn row_text(text: &str) -> String {
    let mut lines = text.lines();
    let shown: Vec<&str> = lines.by_ref().take(COMMENT_TEXT_LINES).collect();
    let ending = if lines.next().is_some() {
        "\u{2026}"
    } else {
        ""
    };
    shown.join("\n") + ending
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::SystemTime;

    use gpui::{Modifiers, VisualTestContext};
    use multishell_core::model::review_comment::DiffSide;

    use super::super::set_page;
    use super::super::tests::{PanelWindow, REPOSITORY, panel_window};
    use super::*;
    use crate::components::glyph_tabs::WAITING_DOT_SELECTOR;
    use crate::review_comments::{change_comments, select_comment, set_comments_for_test};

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

    #[test]
    fn a_comment_of_more_lines_than_its_row_shows_ends_in_an_ellipsis() {
        assert_eq!(row_text("one\ntwo\nthree"), "one\ntwo\u{2026}");
        assert_eq!(row_text("one\ntwo"), "one\ntwo");
        assert_eq!(row_text("one"), "one");
    }
}
