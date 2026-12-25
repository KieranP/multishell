//! A board card's first line: its dot and mark, project › worktree, and git's
//! counts at its right edge.

use gpui::{Div, FontWeight, SharedString, div, prelude::*, px};
use multishell_git::WorktreeStatus;
use multishell_ui::appearance::MONOSPACED_FAMILY;
use multishell_ui::components::branch_name::{BranchNameForm, branch_name_text, fitted_name};
use multishell_ui::components::breadcrumb_chevron::{breadcrumb_chevron, breadcrumb_chevron_width};
use multishell_ui::components::spacer::spacer;
use multishell_ui::components::state_dot::state_dot;
use multishell_ui::components::tooltip::WithTooltip;
use multishell_ui::metrics::{INLINE_STATE_DOT_DIAMETER, Metrics};
use multishell_ui::sized_text::SizedText;
use multishell_ui::text_width::TextFace;
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection};

use super::board::BoardCard;
use super::board_view::BoardLook;
use super::mark::{PaneMark, pane_mark};
use crate::git_state::{GitBadge, GitBadgeForm, status_summary};
use crate::sidebar::{git_counts, git_counts_width};
use crate::tabs::{dot_color_key, dot_kind};

pub(super) const ITEM_GAP: f32 = 4.0;
pub(super) const SPACER_MINIMUM: f32 = 6.0;
const ELLIPSIS: &str = "…";
const PROJECT_FACE: TextFace = TextFace::Interface(FontWeight::NORMAL);

/// What the line has room for.
struct LocationFit {
    /// `None` for the whole name.
    cut_project_width: Option<f32>,
    branch: BranchNameForm,
    badge: Option<GitBadge>,
}

/// What two names get of `room`: the shorter half at most, the longer what
/// that leaves.
fn shared_room(room: f32, shorter: f32) -> (f32, f32) {
    let of_shorter = shorter.min((room / 2.0).max(0.0));
    (of_shorter, (room - of_shorter).max(0.0))
}

/// The narrowest where none `fits`; `None` for a status with nothing to count.
fn widest_badge(status: &WorktreeStatus, fits: impl Fn(&GitBadge) -> bool) -> Option<GitBadge> {
    [GitBadgeForm::Full, GitBadgeForm::WithoutFiles]
        .into_iter()
        .filter_map(|form| GitBadge::of(status, form))
        .find(fits)
        .or_else(|| GitBadge::of(status, GitBadgeForm::Essentials))
}

/// The names give way until each is an ellipsis, and only then the counts.
fn location_fit(card: &BoardCard, line_width: f32, look: BoardLook<'_>) -> LocationFit {
    let BoardLook {
        theme,
        metrics,
        width_of,
        ..
    } = look;
    let size = metrics.badge();
    let branch_width = |text: &str| width_of(text, TextFace::Monospaced, size);
    let mut beside_names = vec![
        card_pane_glyph_size(metrics),
        breadcrumb_chevron_width(breadcrumb_chevron_size(metrics)),
    ];
    if card.dot_state().is_some() {
        beside_names.push(INLINE_STATE_DOT_DIAMETER * theme.state_dot_scale());
    }
    let gaps = (beside_names.len() + 1) as f32 * ITEM_GAP;
    let names_and_badge = line_width - beside_names.iter().sum::<f32>() - gaps;

    let before_badge = SPACER_MINIMUM + 2.0 * ITEM_GAP;
    let least_names = width_of(ELLIPSIS, PROJECT_FACE, size) + branch_width(ELLIPSIS);
    let badge_width = |badge: &GitBadge| git_counts_width(badge, metrics, width_of);
    let badge_room = names_and_badge - before_badge - least_names;
    let badge = card
        .status
        .as_ref()
        .and_then(|status| widest_badge(status, |badge| badge_width(badge) <= badge_room));
    let of_badge = badge
        .as_ref()
        .map_or(0.0, |badge| before_badge + badge_width(badge));
    let names = names_and_badge - of_badge;

    let project = width_of(&card.project_name, PROJECT_FACE, size);
    let whole_branch = branch_width(&card.worktree_name);
    let is_branch_shorter = whole_branch < project;
    let branch_room = if is_branch_shorter {
        shared_room(names, whole_branch).0
    } else {
        shared_room(names, project).1
    };
    let is_branch = !card.has_custom_name;
    let (branch, drawn_branch) =
        fitted_name(&card.worktree_name, is_branch, branch_room, &branch_width);
    let project_room = if is_branch_shorter {
        names - drawn_branch
    } else {
        shared_room(names, project).0
    };
    LocationFit {
        cut_project_width: (project > project_room).then(|| project_room.max(0.0)),
        branch,
        badge,
    }
}

pub(super) fn location_line(card: &BoardCard, line_width: f32, look: BoardLook<'_>) -> Div {
    let BoardLook { theme, metrics, .. } = look;
    let color = |key| theme.interface_color(key, InterfaceSection::AgentsCard);
    let LocationFit {
        cut_project_width,
        branch,
        badge,
    } = location_fit(card, line_width, look);
    let counts = card.status.as_ref().zip(badge).map(|(status, badge)| {
        let arrows = color(InterfaceColorKey::TextTertiary);
        div()
            .id("card-git-badge")
            .debug_selector(|| "card-git-badge".to_owned())
            .flex_none()
            .child(git_counts(badge, arrows, theme, metrics))
            .with_tooltip(status_summary(status))
    });
    let project = div()
        .debug_selector(|| "card-project".to_owned())
        .flex_none()
        .truncate()
        .when_some(cut_project_width, |name, width| name.w(px(width)))
        .text_color(color(InterfaceColorKey::TextSecondary))
        .child(SharedString::from(card.project_name.clone()));
    let chevron = breadcrumb_chevron(
        breadcrumb_chevron_size(metrics),
        color(InterfaceColorKey::TextTertiary),
    );
    let highlight = color(InterfaceColorKey::Highlight);
    let worktree = if card.has_custom_name {
        div()
            .min_w_0()
            .truncate()
            .font_family(MONOSPACED_FAMILY)
            .text_color(highlight)
            .child(SharedString::from(card.worktree_name.clone()))
            .into_any_element()
    } else {
        branch_name_text(branch, color(InterfaceColorKey::TextTertiary), highlight)
            .id("card-branch")
            .debug_selector(|| "card-branch".to_owned())
            .with_tooltip(card.worktree_name.clone())
            .into_any_element()
    };
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(ITEM_GAP))
        .sized_text(metrics.badge())
        .when_some(card.dot_state(), |line, state| {
            line.child(state_dot(
                dot_kind(state),
                theme.interface_color(dot_color_key(state), InterfaceSection::States),
                INLINE_STATE_DOT_DIAMETER * theme.state_dot_scale(),
            ))
        })
        .child(pane_mark(
            PaneMark::of(card.agent.as_deref(), card.is_action),
            card_pane_glyph_size(metrics),
            color(InterfaceColorKey::TextSecondary),
            theme,
        ))
        .child(project)
        .child(chevron)
        .child(worktree)
        .when_some(counts, |line, counts| {
            line.child(spacer(SPACER_MINIMUM)).child(counts)
        })
}

/// The mark or terminal glyph on a board card's first line.
fn card_pane_glyph_size(metrics: Metrics) -> f32 {
    metrics.badge() + 4.0
}

/// The chevron between a card's project and worktree.
fn breadcrumb_chevron_size(metrics: Metrics) -> f32 {
    metrics.badge() - 3.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_font_draws_a_cards_mark_14_points_wide() {
        let metrics = Metrics::new(multishell_ui::metrics::DEFAULT_UI_FONT_SIZE);
        assert_eq!(card_pane_glyph_size(metrics), 14.0);
    }

    #[test]
    fn two_names_short_of_room_split_it_evenly_and_a_short_one_leaves_the_rest() {
        assert_eq!(shared_room(200.0, 60.0), (60.0, 140.0));
        assert_eq!(shared_room(100.0, 60.0), (50.0, 50.0));
        assert_eq!(shared_room(100.0, 20.0), (20.0, 80.0));
        assert_eq!(shared_room(-4.0, 20.0), (0.0, 0.0));
    }
}
