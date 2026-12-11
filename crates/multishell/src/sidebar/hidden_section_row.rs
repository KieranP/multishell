//! The row under a project's worktrees that holds the ones the user hid,
//! collapsed until clicked. See Docs/design/worktrees/sidebar.md.

use gpui::{
    Div, Role, SharedString, Stateful, Transformation, div, percentage, prelude::*, px, svg,
};
use multishell_daemon::SessionState;

use crate::components::state_dot::state_dot;
use crate::components::tooltip::WithTooltip;
use crate::icons::Icon;
use crate::metrics::{
    GLYPH_BUTTON_CORNER_RADIUS, Metrics, SIDEBAR_GLYPH_GAP, SIDEBAR_ROW_SIDE_INSET,
    STATE_DOT_DIAMETER,
};
use crate::spoken::{self, state_name};
use crate::tabs::{dot_color_key, dot_kind};
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};
use crate::words::t;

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
    let state = state.filter(|_| !is_expanded);
    let turn = if is_expanded { 0.25 } else { 0.0 };
    let dot = state.map(|state| {
        div()
            .id((id.clone(), "state"))
            .flex_none()
            .child(state_dot(
                dot_kind(state),
                theme.interface_color(dot_color_key(state), InterfaceSection::States),
                STATE_DOT_DIAMETER * theme.state_dot_scale(),
            ))
            .with_tooltip(t!(
                "sidebar-collapsed-state",
                state = state_name(Some(state))
            ))
    });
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
                .child(
                    svg()
                        .path(Icon::ChevronRight.path())
                        .size(px(metrics.small()))
                        .text_color(text)
                        .with_transformation(Transformation::rotate(percentage(turn))),
                ),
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
