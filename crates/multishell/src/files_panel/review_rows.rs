//! The Review page's list: each file's comments, in a view of its own so that
//! only a change to them draws them again.

use gpui::{
    Context, Div, MouseButton, Role, SharedString, Stateful, WeakEntity, Window, div, prelude::*,
    px,
};
use multishell_core::model::review_comment::{ReviewComment, ReviewCommentId};
use multishell_core::model::settings::ChangeScope;
use multishell_core::model::worktree::WorktreeId;
use multishell_ui::components::keyboard_control::KeyboardControl;
use multishell_ui::components::middle_cut_text::middle_cut_text;
use multishell_ui::components::screen_reader::undrawn_button;
use multishell_ui::components::spacer::spacer;
use multishell_ui::components::tooltip::WithTooltip;
use multishell_ui::fonts::MONOSPACED_FAMILY;
use multishell_ui::icons::Icon;
use multishell_ui::metrics::{GLYPH_BUTTON_CORNER_RADIUS, PANEL_SIDE_INSET, text_line_height};
use multishell_ui::sized_text::SizedText;
use multishell_ui::theme::InterfaceColorKey;

use super::page_parts::{PanelLook, caption_button, row_glyph, with_scroll_bar};
use super::panel_page::PanelPage;
use super::row_menu::RowMenuTarget;
use super::{FileOpening, FilesPanel, FilesPanelEvent};
use crate::files::{file_name, shown_scope};
use crate::review_comments::chip::{ReviewChip, chip_pill, remove_title};
use crate::review_comments::line_label::line_label;
use crate::review_comments::review_groups::{
    ReviewGroup, offers_clear_sent, review_groups, scope_note,
};
use crate::review_comments::{clear_sent_comments, comments_in, remove_comment, selected_comment};
use crate::spoken::{self, parts_in_turn};
use crate::words::t;

const GROUP_GAP: f32 = 8.0;
const LIST_VERTICAL_INSET: f32 = 4.0;
const FILE_GLYPH_GAP: f32 = 6.0;
/// Kept free before a row's count or chip, beside the row's gaps.
const END_CLEARANCE: f32 = 4.0;
const COMMENT_VERTICAL_PADDING: f32 = 6.0;
pub(super) const COMMENT_LINE_GAP: f32 = 3.0;
pub(super) const COMMENT_ITEM_GAP: f32 = 6.0;
const COMMENT_TEXT_LINES: usize = 2;
pub(super) const SCROLL_BAR: &str = "review-scroll-bar";

pub(super) struct ReviewRows {
    panel: WeakEntity<FilesPanel>,
    #[cfg(test)]
    pub(super) draw_count: usize,
}

impl ReviewRows {
    pub(super) fn new(panel: WeakEntity<FilesPanel>) -> ReviewRows {
        ReviewRows {
            panel,
            #[cfg(test)]
            draw_count: 0,
        }
    }
}

impl Render for ReviewRows {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(test)]
        {
            self.draw_count += 1;
        }
        let list = self
            .panel
            .update(cx, |panel, cx| review_list(panel, window, cx));
        div()
            .size_full()
            .flex()
            .flex_col()
            .children(list.ok().flatten())
    }
}

fn review_list(
    panel: &FilesPanel,
    window: &mut Window,
    cx: &mut Context<FilesPanel>,
) -> Option<Div> {
    let worktree = panel.worktree.as_ref()?;
    let panel_look = PanelLook::of(cx);
    let comments = comments_in(worktree, cx);
    let offers_clear = offers_clear_sent(comments);
    let groups = review_groups(comments);
    let look = RowLook {
        shown_scope: shown_scope(worktree, cx),
        selected: selected_comment(worktree, cx),
        panel_look,
        is_screen_reader_on: window.is_a11y_active(),
    };
    let clear = offers_clear.then(|| clear_sent_button(worktree.clone(), panel_look));
    let list = div()
        .id("review-comments")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(&panel.review_scroll)
        .flex()
        .flex_col()
        .gap(px(GROUP_GAP))
        .py(px(LIST_VERTICAL_INSET))
        .children(clear)
        .children(
            groups
                .iter()
                .map(|group| group_view(group, worktree, look, cx)),
        );
    let scrolled = panel.review_scroll.clone();
    Some(with_scroll_bar(
        list,
        scrolled,
        SCROLL_BAR,
        panel_look.theme,
        window,
        cx,
    ))
}

#[derive(Clone, Copy)]
struct RowLook {
    shown_scope: ChangeScope,
    selected: Option<ReviewCommentId>,
    panel_look: PanelLook<'static>,
    is_screen_reader_on: bool,
}

fn clear_sent_button(worktree: WorktreeId, look: PanelLook<'_>) -> Div {
    let color = look.color(InterfaceColorKey::TextSecondary);
    div()
        .flex_none()
        .flex()
        .justify_end()
        .px(px(PANEL_SIDE_INSET))
        .child(
            caption_button("review-clear-sent", t!("review-clear-sent"), color, look)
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
    let panel_look = look.panel_look;
    let tertiary = panel_look.color(InterfaceColorKey::TextTertiary);
    let name = file_name(&group.path);
    let count = group.count_text();
    let spoken = parts_in_turn([Some(name.to_owned()), count.clone()]);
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
        .aria_description(group.path.clone())
        .with_tooltip(group.path.clone())
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(FILE_GLYPH_GAP))
        .h(px(panel_look.metrics.pane_row_height()))
        .px(px(PANEL_SIDE_INSET))
        .whitespace_nowrap()
        .child(row_glyph(Icon::Document, tertiary, panel_look.metrics))
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .text_size(px(panel_look.metrics.secondary()))
                .text_color(panel_look.color(InterfaceColorKey::Text))
                .child(middle_cut_text(name.to_owned())),
        )
        .child(spacer(END_CLEARANCE))
        .children(count.map(|count| {
            div()
                .flex_none()
                .text_size(px(panel_look.metrics.caption()))
                .text_color(tertiary)
                .child(SharedString::from(count))
        }))
        .reached_by_tab_alone(GLYPH_BUTTON_CORNER_RADIUS)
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
    let panel_look = look.panel_look;
    let tertiary = panel_look.color(InterfaceColorKey::TextTertiary);
    let id = comment.id;
    let is_selected = look.selected == Some(id);
    let chip = ReviewChip::of(comment);
    let lines = line_label(comment.side, comment.lines());
    let note = scope_note(comment, look.shown_scope);
    let spoken = look.is_screen_reader_on.then(|| {
        let state = chip.title();
        spoken::review_comment(&lines, note.clone(), state, comment.text(), is_selected)
    });
    let remove = look.is_screen_reader_on.then(|| {
        let worktree = worktree.clone();
        undrawn_button("remove-comment", remove_title(comment), move |_, _, cx| {
            remove_comment(&worktree, id, cx);
        })
    });
    let selector = format!("review-row {id}");
    let worktree = worktree.clone();
    let heading = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(COMMENT_ITEM_GAP))
        .sized_text(panel_look.metrics.caption())
        .whitespace_nowrap()
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .font_family(MONOSPACED_FAMILY)
                .text_color(panel_look.color(InterfaceColorKey::TextSecondary))
                .child(lines),
        )
        .children(note.map(|note| {
            div()
                .flex_none()
                .text_color(tertiary)
                .child(SharedString::from(note))
        }))
        .child(spacer(END_CLEARANCE))
        .child(chip_pill(
            &chip,
            tertiary,
            panel_look.theme,
            panel_look.metrics,
        ));
    div()
        .id(SharedString::from(selector.clone()))
        .debug_selector(move || selector)
        .role(Role::Button)
        .when_some(spoken, |row, spoken| row.aria_label(spoken))
        .aria_selected(is_selected)
        .relative()
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(COMMENT_LINE_GAP))
        .py(px(COMMENT_VERTICAL_PADDING))
        .pl(px(PANEL_SIDE_INSET
            + panel_look.metrics.glyph()
            + FILE_GLYPH_GAP))
        .pr(px(PANEL_SIDE_INSET))
        .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
        .when(is_selected, |row| {
            row.bg(panel_look.color(InterfaceColorKey::SelectionBackground))
        })
        .child(heading)
        .child(comment_excerpt(comment.text(), panel_look))
        .children(remove)
        .reached_by_tab_alone(GLYPH_BUTTON_CORNER_RADIUS)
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

pub(super) fn comment_excerpt(text: &str, look: PanelLook<'_>) -> Div {
    let line_height = text_line_height(look.metrics.secondary());
    div()
        .max_h(px(line_height * COMMENT_TEXT_LINES as f32))
        .overflow_hidden()
        .text_ellipsis()
        .line_clamp(COMMENT_TEXT_LINES)
        .line_height(px(line_height))
        .text_size(px(look.metrics.secondary()))
        .text_color(look.color(InterfaceColorKey::Text))
        .child(SharedString::from(row_text(text)))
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
    use super::*;

    #[test]
    fn a_comment_of_more_lines_than_its_row_shows_ends_in_an_ellipsis() {
        assert_eq!(row_text("one\ntwo\nthree"), "one\ntwo\u{2026}");
        assert_eq!(row_text("one\ntwo"), "one\ntwo");
        assert_eq!(row_text("one"), "one");
    }
}
