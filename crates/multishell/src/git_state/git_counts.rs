//! A `GitBadge` as a worktree's row, a board card and the quick switcher draw it.

use gpui::{AnyElement, Hsla, SharedString, div, prelude::*, px};
use multishell_ui::fonts::MEDIUM_WEIGHT;
use multishell_ui::metrics::{Metrics, width_with_gaps};
use multishell_ui::text_width::{TextFace, TextWidth, tabular_digits};
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};

use super::badge::{GitBadge, GitBadgePart};

/// Between a git badge's counts.
const BADGE_PART_GAP: f32 = 4.0;

/// What `git_counts` draws `badge` across.
pub(crate) fn git_counts_width(badge: &GitBadge, metrics: Metrics, width_of: TextWidth) -> f32 {
    let face = TextFace::InterfaceDigits(MEDIUM_WEIGHT);
    let parts = badge.0.iter();
    let widths = parts.map(|(_, text)| width_of(text, face, metrics.badge()));
    width_with_gaps(widths, BADGE_PART_GAP)
}

/// The line counts in git's colours, the arrows in `arrows`.
pub(crate) fn git_counts(
    badge: GitBadge,
    arrows: Hsla,
    theme: &Theme,
    metrics: Metrics,
) -> AnyElement {
    let git_color = |key| theme.interface_color(key, InterfaceSection::Git);
    let parts = badge.0.into_iter().map(|(part, text)| {
        let color = match part {
            GitBadgePart::Insertions => git_color(InterfaceColorKey::Added),
            GitBadgePart::Deletions => git_color(InterfaceColorKey::Removed),
            GitBadgePart::UnscoredFiles => git_color(InterfaceColorKey::Changed),
            GitBadgePart::Ahead | GitBadgePart::Behind => arrows,
        };
        div().text_color(color).child(SharedString::from(text))
    });
    div()
        .flex_none()
        .flex()
        .flex_row()
        .gap(px(BADGE_PART_GAP))
        .whitespace_nowrap()
        .text_size(px(metrics.badge()))
        .font_weight(MEDIUM_WEIGHT)
        .font_features(tabular_digits())
        .children(parts)
        .into_any_element()
}
