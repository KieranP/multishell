//! A worktree's row under its project: its state dot, its name in the
//! monospaced face with the part up to the last slash dimmed, its git badges
//! and its tab count; and under the selected one, a row per tab. See
//! worktrees/sidebar.md.

use gpui::{AnyElement, Div, FontWeight, Hsla, SharedString, Stateful, div, prelude::*, px, svg};
use multishell_daemon::{SessionState, WorktreeStatus};

use crate::components::state_dot::{StateDotKind, state_dot};
use crate::git_state::{GitBadge, GitBadgeForm, GitBadgePart, RowBadgeFit};
use crate::icons::{Icon, SPLIT_ASPECT_RATIO, TERMINAL_ASPECT_RATIO};
use crate::metrics::{
    GLYPH_BUTTON_CORNER_RADIUS, Metrics, SIDEBAR_GLYPH_GAP, SIDEBAR_ROW_SIDE_INSET,
};
use crate::tabs::{PaneRow, dot_color_key, dot_kind};
use crate::terminal::MONOSPACED_FAMILY;
use crate::text_width::{TextFace, TextWidth};
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};

/// Swift's StateDot on a sidebar row.
const ROW_DOT_SIZE: f32 = 7.0;
const COUNT_SIDE_PADDING: f32 = 6.0;
const COUNT_MIN_WIDTH: f32 = 20.0;
/// Between a git badge's counts, as Swift's HStack spaced them.
const BADGE_PART_GAP: f32 = 4.0;
/// What a crowded row keeps of its name, in the name's own face, before it
/// drops a badge.
const NAME_KEPT_SAMPLE: &str = "abc…";
/// Stands in for the part of a branch name before its last slash.
const ELIDED_PREFIX: &str = "…/";

/// How much of a branch name a row draws, widest first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BranchNameForm {
    Whole {
        prefix: String,
        leaf: String,
    },
    /// `…/leaf`, the prefix given up first since branches share it.
    ElidedPrefix {
        leaf: String,
    },
    /// The leaf alone, cut in its middle where it is still too wide, so
    /// `fix-login-v2` and `-v3` still differ.
    Leaf {
        leaf: String,
    },
}

/// The widest form of `name` that fits `room`, as `width_of` measures it.
pub(crate) fn branch_name_form(
    name: &str,
    room: f32,
    width_of: &dyn Fn(&str) -> f32,
) -> BranchNameForm {
    let (prefix, leaf) = split_branch_name(name);
    let leaf = leaf.to_owned();
    if prefix.is_empty() {
        return BranchNameForm::Leaf { leaf };
    }
    if width_of(name) <= room {
        return BranchNameForm::Whole {
            prefix: prefix.to_owned(),
            leaf,
        };
    }
    if width_of(&format!("{ELIDED_PREFIX}{leaf}")) <= room {
        return BranchNameForm::ElidedPrefix { leaf };
    }
    BranchNameForm::Leaf { leaf }
}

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

/// What the row's git badges show, before the fit decides what stays.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct RowGitState {
    pub(crate) is_locked: bool,
    pub(crate) shows_merged: bool,
    /// `None` until git has answered.
    pub(crate) status: Option<WorktreeStatus>,
}

pub(crate) struct WorktreeRowLook {
    pub(crate) name: BranchNameForm,
    pub(crate) dot: WorktreeDot,
    pub(crate) tab_count: usize,
    pub(crate) is_selected: bool,
    pub(crate) git: RowGitState,
    pub(crate) fit: RowBadgeFit,
}

/// The width the badges take at `fit`, for the row to pick the widest that
/// leaves its name a few characters.
pub(crate) fn badges_width(
    git: &RowGitState,
    tab_count: usize,
    fit: RowBadgeFit,
    metrics: Metrics,
    width_of: TextWidth,
) -> f32 {
    let mut widths = Vec::new();
    if let Some(form) = fit.git {
        if git.is_locked {
            widths.push(metrics.small());
        }
        if git.shows_merged {
            widths.push(metrics.badge());
        }
        if let Some(badge) = git
            .status
            .as_ref()
            .and_then(|status| GitBadge::of(status, form))
        {
            let parts: Vec<f32> = badge
                .0
                .iter()
                .map(|(_, text)| {
                    width_of(
                        text,
                        TextFace::Interface(FontWeight::MEDIUM),
                        metrics.badge(),
                    )
                })
                .collect();
            let gaps = parts.len().saturating_sub(1) as f32 * BADGE_PART_GAP;
            widths.push(parts.iter().sum::<f32>() + gaps);
        }
    }
    if fit.shows_count && tab_count > 0 {
        let digits = width_of(
            &tab_count.to_string(),
            TextFace::Interface(FontWeight::NORMAL),
            metrics.badge(),
        );
        widths.push((digits + 2.0 * COUNT_SIDE_PADDING).max(COUNT_MIN_WIDTH));
    }
    let gaps = widths.len().saturating_sub(1) as f32 * SIDEBAR_GLYPH_GAP;
    widths.iter().sum::<f32>() + gaps
}

/// What a row of `row_width` gives its name and badges together: all but
/// the indent, the dot and the gap after it.
fn name_and_badges_width(row_width: f32, metrics: Metrics) -> f32 {
    row_width
        - metrics.worktree_indent()
        - SIDEBAR_ROW_SIDE_INSET
        - metrics.pane_glyph_size()
        - SIDEBAR_GLYPH_GAP
}

/// What a row of `row_width` leaves its badges once its name keeps
/// `abc…`, as Swift's row reserved, and the gap before them.
pub(crate) fn badge_room(row_width: f32, metrics: Metrics, width_of: TextWidth) -> f32 {
    let name_kept = width_of(
        NAME_KEPT_SAMPLE,
        TextFace::Monospaced,
        metrics.branch_name(),
    );
    name_and_badges_width(row_width, metrics) - SIDEBAR_GLYPH_GAP - name_kept
}

/// What the name has once badges `badges_width` wide are drawn.
pub(crate) fn name_room(row_width: f32, metrics: Metrics, badges_width: f32) -> f32 {
    let badges = match badges_width > 0.0 {
        true => SIDEBAR_GLYPH_GAP + badges_width,
        false => 0.0,
    };
    name_and_badges_width(row_width, metrics) - badges
}

pub(crate) fn worktree_row(
    id: impl Into<gpui::ElementId>,
    look: WorktreeRowLook,
    theme: &Theme,
    metrics: Metrics,
) -> Stateful<Div> {
    let color = |key| theme.interface_color(key, InterfaceSection::ProjectsPanel);
    let (dimmed, leaf) = match look.name {
        BranchNameForm::Whole { prefix, leaf } => (Some(prefix), leaf),
        BranchNameForm::ElidedPrefix { leaf } => (Some(ELIDED_PREFIX.to_owned()), leaf),
        BranchNameForm::Leaf { leaf } => (None, leaf),
    };
    let name = div()
        .flex_1()
        .flex()
        .flex_row()
        .min_w_0()
        .overflow_hidden()
        .font_family(MONOSPACED_FAMILY)
        .text_size(px(metrics.branch_name()))
        .whitespace_nowrap()
        .children(dimmed.map(|dimmed| {
            div()
                .flex_none()
                .text_color(color(InterfaceColorKey::TextTertiary))
                .child(SharedString::from(dimmed))
        }))
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis_middle()
                .text_color(color(InterfaceColorKey::Text))
                .child(SharedString::from(leaf)),
        );
    let git_badges = look
        .fit
        .git
        .map(|form| git_badges(&look.git, form, theme, metrics));
    let count = (look.fit.shows_count && look.tab_count > 0).then(|| {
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
        .children(git_badges.into_iter().flatten())
        .children(count)
}

/// The lock, the merged glyph, then the counts, each its own child so the
/// row's gap sits between them.
fn git_badges(
    git: &RowGitState,
    form: GitBadgeForm,
    theme: &Theme,
    metrics: Metrics,
) -> Vec<AnyElement> {
    let panel = |key| theme.interface_color(key, InterfaceSection::ProjectsPanel);
    let git_color = |key| theme.interface_color(key, InterfaceSection::Git);
    let glyph = |icon: Icon, side: f32, color: Hsla| {
        svg()
            .flex_none()
            .path(icon.path())
            .size(px(side))
            .text_color(color)
            .into_any_element()
    };
    let mut badges = Vec::new();
    if git.is_locked {
        badges.push(glyph(
            Icon::Lock,
            metrics.small(),
            panel(InterfaceColorKey::TextTertiary),
        ));
    }
    if git.shows_merged {
        badges.push(glyph(
            Icon::Merge,
            metrics.badge(),
            git_color(InterfaceColorKey::Merged),
        ));
    }
    if let Some(badge) = git
        .status
        .as_ref()
        .and_then(|status| GitBadge::of(status, form))
    {
        let parts = badge.0.into_iter().map(|(part, text)| {
            let color = match part {
                GitBadgePart::Insertions => git_color(InterfaceColorKey::Added),
                GitBadgePart::Deletions => git_color(InterfaceColorKey::Removed),
                GitBadgePart::UnscoredFiles => git_color(InterfaceColorKey::Changed),
                GitBadgePart::Ahead | GitBadgePart::Behind => {
                    panel(InterfaceColorKey::TextSecondary)
                }
            };
            div().text_color(color).child(SharedString::from(text))
        });
        badges.push(
            div()
                .flex_none()
                .flex()
                .flex_row()
                .gap(px(BADGE_PART_GAP))
                .whitespace_nowrap()
                .text_size(px(metrics.badge()))
                .font_weight(FontWeight::MEDIUM)
                .children(parts)
                .into_any_element(),
        );
    }
    badges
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

/// A pane under the selected worktree, numbered where its tab is split; the
/// one the keyboard is in drawn in the text colour.
/// Between a pane row's split glyph and its number.
const PANE_NUMBER_GAP: f32 = 2.0;

pub(crate) fn pane_row(
    id: impl Into<gpui::ElementId>,
    row: &PaneRow,
    theme: &Theme,
    metrics: Metrics,
) -> Stateful<Div> {
    let color = |key| theme.interface_color(key, InterfaceSection::ProjectsPanel);
    let text = if row.is_focused {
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
        .when_some(row.number, |pane, number| {
            let badge = color(InterfaceColorKey::TextTertiary);
            pane.child(
                div()
                    .flex_none()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(PANE_NUMBER_GAP))
                    .text_size(px(metrics.small()))
                    .text_color(badge)
                    .child(
                        svg()
                            .path(Icon::SplitRight.path())
                            .w(px(metrics.small() * SPLIT_ASPECT_RATIO))
                            .h(px(metrics.small()))
                            .text_color(badge),
                    )
                    .child(SharedString::from(number.to_string())),
            )
        })
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(px(metrics.secondary()))
                .when(row.is_focused, |title| {
                    title.font_weight(FontWeight::MEDIUM)
                })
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
    fn a_cramped_branch_name_gives_up_its_prefix_then_cuts_its_leaf_in_the_middle() {
        let width = |text: &str| text.chars().count() as f32 * 10.0;
        let form = |name, room| branch_name_form(name, room, &width);
        assert_eq!(
            form("feature/search", 140.0),
            BranchNameForm::Whole {
                prefix: "feature/".to_owned(),
                leaf: "search".to_owned()
            }
        );
        assert_eq!(
            form("feature/search", 139.0),
            BranchNameForm::ElidedPrefix {
                leaf: "search".to_owned()
            }
        );
        assert_eq!(
            form("feature/search", 79.0),
            BranchNameForm::Leaf {
                leaf: "search".to_owned()
            }
        );
        assert_eq!(
            form("main", 10.0),
            BranchNameForm::Leaf {
                leaf: "main".to_owned()
            }
        );
    }

    #[test]
    fn a_name_keeps_room_for_abc_and_an_ellipsis_in_its_own_face_before_a_badge_drops() {
        let width_of = |text: &str, face: TextFace, _: f32| match face {
            TextFace::Monospaced => text.chars().count() as f32 * 10.0,
            TextFace::Interface(_) => text.chars().count() as f32 * 5.0,
        };
        let metrics = Metrics::new(crate::metrics::DEFAULT_UI_FONT_SIZE);
        let wide = badge_room(400.0, metrics, &width_of);
        let room_without_name = 400.0
            - metrics.worktree_indent()
            - SIDEBAR_ROW_SIDE_INSET
            - metrics.pane_glyph_size()
            - 2.0 * SIDEBAR_GLYPH_GAP;
        assert_eq!(wide, room_without_name - 40.0);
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
