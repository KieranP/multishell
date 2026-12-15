//! The row under a project's worktrees that holds the ones the user hid,
//! collapsed until clicked. See Docs/design/worktrees/sidebar.md.

use gpui::{Div, FontWeight, Role, SharedString, Stateful, div, prelude::*, px};
use multishell_daemon::SessionState;

use super::project_row::{collapsed_state, collapsed_state_dot};
use super::worktree_row::width_around_glyph;
use crate::components::disclosure_chevron::{chevron_turn, disclosure_chevron};
use crate::metrics::{
    GLYPH_BUTTON_CORNER_RADIUS, Metrics, SIDEBAR_GLYPH_GAP, SIDEBAR_ROW_SIDE_INSET,
    STATE_DOT_DIAMETER,
};
use crate::spoken;
use crate::text_width::{TextFace, TextWidth};
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};
use crate::words::t;

/// The row's width with its label, its count and its dot, if any, whole.
pub(super) fn hidden_section_row_width(
    worktree_count: usize,
    shows_dot: bool,
    theme: &Theme,
    metrics: Metrics,
    width_of: TextWidth,
) -> f32 {
    let face = TextFace::Interface(FontWeight::NORMAL);
    let label = width_of(&t!("sidebar-hidden"), face, metrics.secondary());
    let count = width_of(&worktree_count.to_string(), face, metrics.badge());
    let dot = if shows_dot {
        SIDEBAR_GLYPH_GAP + STATE_DOT_DIAMETER * theme.state_dot_scale()
    } else {
        0.0
    };
    width_around_glyph(metrics) + label + SIDEBAR_GLYPH_GAP + count + dot
}

/// The hidden worktrees' most urgent dot stands on the row only while they
/// are collapsed away, as a project's does.
pub(super) fn hidden_section_row(
    id: impl Into<gpui::ElementId>,
    is_expanded: bool,
    worktree_count: usize,
    state: Option<SessionState>,
    theme: &Theme,
    metrics: Metrics,
) -> Stateful<Div> {
    let id = id.into();
    let color = |key| theme.interface_color(key, InterfaceSection::ProjectsPanel);
    let text = color(InterfaceColorKey::TextTertiary);
    let state = collapsed_state(is_expanded, state);
    let dot = state.map(|state| collapsed_state_dot((id.clone(), "state"), state, theme));
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(spoken::hidden_section(is_expanded, worktree_count, state))
        .aria_expanded(is_expanded)
        .flex()
        .flex_row()
        .items_center()
        .gap(px(SIDEBAR_GLYPH_GAP))
        .h(px(metrics.row_height()))
        .pl(px(metrics.worktree_indent()))
        .pr(px(SIDEBAR_ROW_SIDE_INSET))
        .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
        .hover(|row| row.bg(color(InterfaceColorKey::Fill)))
        .text_color(text)
        .child(
            div()
                .flex_none()
                .flex()
                .justify_center()
                .w(px(metrics.pane_glyph_size()))
                .child(disclosure_chevron(
                    chevron_turn(is_expanded),
                    metrics.small(),
                    text,
                )),
        )
        .child(
            div()
                .text_size(px(metrics.secondary()))
                .child(SharedString::from(t!("sidebar-hidden"))),
        )
        .child(
            div()
                .text_size(px(metrics.badge()))
                .child(SharedString::from(worktree_count.to_string())),
        )
        .children(dot)
}
