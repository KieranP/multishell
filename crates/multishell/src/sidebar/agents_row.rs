//! The row above Projects that brings up the Agents Dashboard, carrying its
//! waiting, working and done counts.

use gpui::{Div, Role, SharedString, Stateful, div, prelude::*, px};
use multishell_ui::components::icon_glyph::icon_glyph;
use multishell_ui::components::spacer::spacer;
use multishell_ui::fonts::MEDIUM_WEIGHT;
use multishell_ui::icons::Icon;
use multishell_ui::metrics::{
    GLYPH_BUTTON_CORNER_RADIUS, Metrics, SIDEBAR_ROW_SIDE_INSET, width_with_gaps,
};
use multishell_ui::text_width::{TextFace, TextWidth, tabular_digits};
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};

use super::row_metrics::{SIDEBAR_GLYPH_GAP, leading_glyph_column};
use super::worktree_row::name_color;
use crate::agents::BoardLane;
use crate::session_state_dot::session_state_dot;
use crate::spoken;
use crate::words::t;

const COUNT_DOT_GAP: f32 = 3.0;
const NAME_COUNTS_GAP: f32 = 4.0;
/// Under the row, apart from the Projects header.
pub(super) const AGENTS_ROW_BOTTOM_GAP: f32 = 4.0;

/// The row's width with its name whole and every count shown.
pub(super) fn agents_row_width(
    counts: &[(BoardLane, usize)],
    theme: &Theme,
    metrics: Metrics,
    width_of: TextWidth,
) -> f32 {
    let medium = TextFace::Interface(MEDIUM_WEIGHT);
    let digits = TextFace::InterfaceDigits(MEDIUM_WEIGHT);
    let dot = theme.inline_state_dot_diameter();
    let mut parts = vec![
        metrics.pane_glyph_size(),
        width_of(&t!("label-agents-dashboard"), medium, metrics.secondary()),
        NAME_COUNTS_GAP,
    ];
    parts.extend(
        counts
            .iter()
            .filter(|(lane, _)| lane.header_state().is_some())
            .map(|(_, count)| {
                dot + COUNT_DOT_GAP + width_of(&count.to_string(), digits, metrics.badge())
            }),
    );
    width_with_gaps(parts, SIDEBAR_GLYPH_GAP) + 2.0 * SIDEBAR_ROW_SIDE_INSET
}

/// Selected while the board is up, in the worktree rows' own wash.
pub(super) fn agents_row(
    counts: &[(BoardLane, usize)],
    is_selected: bool,
    theme: &Theme,
    metrics: Metrics,
) -> Stateful<Div> {
    let color = |key| theme.interface_color(key, InterfaceSection::ProjectsPanel);
    let glyph = if is_selected {
        color(InterfaceColorKey::Text)
    } else {
        color(InterfaceColorKey::TextSecondary)
    };
    let name = name_color(color(InterfaceColorKey::Text), is_selected);
    let dot = theme.inline_state_dot_diameter();
    let spoken = spoken::agents_dashboard(is_selected, counts);
    let counts = counts.iter().filter_map(|&(lane, count)| {
        let state = lane.header_state()?;
        Some(
            div()
                .flex_none()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(COUNT_DOT_GAP))
                .child(session_state_dot(state, dot, theme))
                .child(
                    div()
                        .text_size(px(metrics.badge()))
                        .font_weight(MEDIUM_WEIGHT)
                        .font_features(tabular_digits())
                        .text_color(color(InterfaceColorKey::TextSecondary))
                        .child(SharedString::from(count.to_string())),
                ),
        )
    });
    div()
        .id("agents-dashboard-row")
        .role(Role::Button)
        .aria_label(spoken)
        .flex()
        .flex_row()
        .items_center()
        .gap(px(SIDEBAR_GLYPH_GAP))
        .h(px(metrics.row_height()))
        .px(px(SIDEBAR_ROW_SIDE_INSET))
        .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
        .when(is_selected, |row| {
            row.bg(color(InterfaceColorKey::SelectionBackground))
        })
        .child(leading_glyph_column(
            icon_glyph(Icon::Grid, metrics.glyph(), glyph),
            metrics,
        ))
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(px(metrics.secondary()))
                .font_weight(MEDIUM_WEIGHT)
                .text_color(name)
                .child(SharedString::from(t!("label-agents-dashboard"))),
        )
        .child(spacer(NAME_COUNTS_GAP))
        .children(counts)
}
