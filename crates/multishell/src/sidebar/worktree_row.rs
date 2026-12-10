//! A worktree's row under its project: its state dot, its name in the
//! monospaced face with the part up to the last slash dimmed, and its tab
//! count; and under the selected one, a row per tab. See worktrees/sidebar.md.

use gpui::{AnyElement, Div, FontWeight, Hsla, SharedString, Stateful, div, prelude::*, px, svg};
use multishell_daemon::SessionState;

use crate::components::state_dot::{StateDotKind, state_dot};
use crate::icons::{Icon, TERMINAL_ASPECT_RATIO};
use crate::metrics::{
    GLYPH_BUTTON_CORNER_RADIUS, Metrics, SIDEBAR_GLYPH_GAP, SIDEBAR_ROW_SIDE_INSET,
};
use crate::tabs::{PaneRow, dot_color_key, dot_kind};
use crate::terminal::MONOSPACED_FAMILY;
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};

/// Swift's StateDot on a sidebar row.
const ROW_DOT_SIZE: f32 = 7.0;
const COUNT_SIDE_PADDING: f32 = 6.0;
const COUNT_MIN_WIDTH: f32 = 20.0;

/// What a worktree's dot says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WorktreeDot {
    /// Nothing to report: a hollow ring.
    Idle,
    State(SessionState),
    /// Being created or removed.
    Busy,
}

/// Where a worktree's create or remove has got to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StageProgress {
    Running,
    Failed,
}

/// A stage shows over the tabs' state: nothing else can happen there meanwhile.
pub(crate) fn worktree_dot_for(
    state: Option<SessionState>,
    stage: Option<StageProgress>,
) -> WorktreeDot {
    match (stage, state) {
        (Some(StageProgress::Running), _) => WorktreeDot::Busy,
        (Some(StageProgress::Failed), _) => WorktreeDot::State(SessionState::Failed),
        (None, Some(state)) => WorktreeDot::State(state),
        (None, None) => WorktreeDot::Idle,
    }
}

/// Its name as drawn: the part through the last slash dimmed, the rest not.
pub(crate) fn split_branch_name(name: &str) -> (&str, &str) {
    match name.rfind('/') {
        Some(slash) => name.split_at(slash + 1),
        None => ("", name),
    }
}

pub(crate) struct WorktreeRowLook {
    pub(crate) name: String,
    pub(crate) dot: WorktreeDot,
    pub(crate) tab_count: usize,
    pub(crate) is_selected: bool,
}

pub(crate) fn worktree_row(
    id: impl Into<gpui::ElementId>,
    look: WorktreeRowLook,
    theme: &Theme,
    metrics: Metrics,
) -> Stateful<Div> {
    let color = |key| theme.interface_color(key, InterfaceSection::ProjectsPanel);
    let (dimmed, rest) = split_branch_name(&look.name);
    let name = div()
        .flex()
        .flex_row()
        .min_w_0()
        .overflow_hidden()
        .font_family(MONOSPACED_FAMILY)
        .text_size(px(metrics.branch_name()))
        .whitespace_nowrap()
        .when(!dimmed.is_empty(), |name| {
            name.child(
                div()
                    .flex_none()
                    .text_color(color(InterfaceColorKey::TextTertiary))
                    .child(SharedString::from(dimmed.to_owned())),
            )
        })
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_color(color(InterfaceColorKey::Text))
                .child(SharedString::from(rest.to_owned())),
        );
    let count = (look.tab_count > 0).then(|| {
        div()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .min_w(px(COUNT_MIN_WIDTH))
            .px(px(COUNT_SIDE_PADDING))
            .rounded_full()
            .bg(color(InterfaceColorKey::Fill))
            .text_size(px(metrics.badge()))
            .text_color(color(InterfaceColorKey::TextSecondary))
            .child(SharedString::from(look.tab_count.to_string()))
    });
    div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .gap(px(SIDEBAR_GLYPH_GAP))
        .h(px(metrics.row_height()))
        .pl(px(metrics.worktree_indent()))
        .pr(px(SIDEBAR_ROW_SIDE_INSET))
        .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
        .when(look.is_selected, |row| {
            row.bg(color(InterfaceColorKey::SelectionBackground))
        })
        .when(!look.is_selected, |row| {
            row.hover(|row| row.bg(color(InterfaceColorKey::Fill)))
        })
        .child(
            div()
                .flex_none()
                .flex()
                .justify_center()
                .w(px(metrics.pane_glyph_size()))
                .child(worktree_dot(
                    look.dot,
                    theme,
                    color(InterfaceColorKey::TextTertiary),
                )),
        )
        .child(name)
        .child(div().flex_1())
        .children(count)
}

fn worktree_dot(dot: WorktreeDot, theme: &Theme, idle: Hsla) -> AnyElement {
    let state_color = |key| theme.interface_color(key, InterfaceSection::States);
    match dot {
        WorktreeDot::Idle => state_dot(StateDotKind::Ring, idle, ROW_DOT_SIZE),
        WorktreeDot::Busy => state_dot(
            StateDotKind::OrbitingArc,
            state_color(InterfaceColorKey::Working),
            ROW_DOT_SIZE,
        ),
        WorktreeDot::State(state) => state_dot(
            dot_kind(state),
            state_color(dot_color_key(state)),
            ROW_DOT_SIZE,
        ),
    }
}

/// A tab under the selected worktree; the shown one in the text colour.
pub(crate) fn pane_row(
    id: impl Into<gpui::ElementId>,
    row: &PaneRow,
    theme: &Theme,
    metrics: Metrics,
) -> Stateful<Div> {
    let color = |key| theme.interface_color(key, InterfaceSection::ProjectsPanel);
    let text = if row.is_shown {
        color(InterfaceColorKey::Text)
    } else {
        color(InterfaceColorKey::TextSecondary)
    };
    let glyph_height = metrics.glyph();
    div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .gap(px(SIDEBAR_GLYPH_GAP))
        .h(px(metrics.pane_row_height()))
        .pl(px(metrics.worktree_indent() + metrics.pane_glyph_size()))
        .pr(px(SIDEBAR_ROW_SIDE_INSET))
        .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
        .hover(|row| row.bg(color(InterfaceColorKey::Fill)))
        .child(
            svg()
                .flex_none()
                .path(Icon::Terminal.path())
                .w(px(glyph_height * TERMINAL_ASPECT_RATIO))
                .h(px(glyph_height))
                .text_color(text),
        )
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(px(metrics.secondary()))
                .when(row.is_shown, |title| title.font_weight(FontWeight::MEDIUM))
                .text_color(text)
                .child(SharedString::from(row.title.clone())),
        )
        .child(div().flex_1())
        .when_some(row.state, |pane, state| {
            pane.child(state_dot(
                dot_kind(state),
                theme.interface_color(dot_color_key(state), InterfaceSection::States),
                ROW_DOT_SIZE,
            ))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_worktree_mid_stage_shows_busy_over_its_tabs_state() {
        assert_eq!(
            worktree_dot_for(Some(SessionState::Failed), Some(StageProgress::Running)),
            WorktreeDot::Busy
        );
        assert_eq!(
            worktree_dot_for(Some(SessionState::Done), None),
            WorktreeDot::State(SessionState::Done)
        );
        assert_eq!(worktree_dot_for(None, None), WorktreeDot::Idle);
    }

    #[test]
    fn a_worktree_whose_stage_failed_shows_the_failure_until_dismissed() {
        assert_eq!(
            worktree_dot_for(Some(SessionState::Running), Some(StageProgress::Failed)),
            WorktreeDot::State(SessionState::Failed)
        );
    }

    #[test]
    fn a_branch_name_is_dimmed_through_its_last_slash() {
        assert_eq!(
            split_branch_name("fix/parser-crash"),
            ("fix/", "parser-crash")
        );
        assert_eq!(split_branch_name("kp/fix/x"), ("kp/fix/", "x"));
        assert_eq!(split_branch_name("main"), ("", "main"));
    }
}
