//! A pane under the selected worktree: its agent's mark, its number where its
//! tab is split, its title, its workers, and its state with the time in it.

use std::time::Instant;

use gpui::{App, Div, ElementId, FontWeight, Role, SharedString, Stateful, div, prelude::*, px};
use multishell_core::shared::id::SessionId;

use super::worktree_row::{width_around_glyph, width_beside_glyph};
use crate::agent_launch::agent_display_name;
use crate::agents::worker_count_text;
use crate::agents::{
    chip_width, pane_mark, position_badge, position_badge_width, short_elapsed_since, worker_chip,
};
use crate::components::state_dot::state_dot;
use crate::components::tooltip::WithTooltip;
use crate::icons::TERMINAL_ASPECT_RATIO;
use crate::metrics::{
    GLYPH_BUTTON_CORNER_RADIUS, INLINE_STATE_DOT_DIAMETER, Metrics, SIDEBAR_GLYPH_GAP,
    SIDEBAR_ROW_SIDE_INSET,
};
use crate::spoken::{self, SpokenPane, state_name};
use crate::tabs::{PaneRow, dot_color_key, dot_kind};
use crate::terminal::MONOSPACED_FAMILY;
use crate::text_width::{TextFace, TextWidth};
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};

/// Between the state dot and the time beside it.
const RAIL_GAP: f32 = 4.0;

/// What a row too narrow for everything gives up: the chip first, then the time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PaneRowFit {
    pub(super) shows_chip: bool,
    pub(super) shows_elapsed: bool,
}

/// `room` is what the row leaves after its title at full width. The state's
/// rail holds the dot and the time; `elapsed` is the time with its gap.
pub(super) fn pane_row_fit(
    room: f32,
    dot: Option<f32>,
    chip: Option<f32>,
    elapsed: Option<f32>,
) -> PaneRowFit {
    let elapsed = elapsed.filter(|_| dot.is_some());
    PaneRowFit {
        shows_chip: chip.is_some() && trailing_width(dot, chip, elapsed) <= room,
        shows_elapsed: elapsed.is_some() && trailing_width(dot, None, elapsed) <= room,
    }
}

/// The chip and the state's rail with the gaps before them.
fn trailing_width(dot: Option<f32>, chip: Option<f32>, elapsed: Option<f32>) -> f32 {
    let rail = dot.map(|dot| dot + elapsed.unwrap_or(0.0));
    let items: Vec<f32> = [chip, rail].into_iter().flatten().collect();
    // The spacer before them is a child too, so it adds a gap of its own.
    let gaps = if items.is_empty() { 0 } else { items.len() + 1 };
    items.iter().sum::<f32>() + gaps as f32 * SIDEBAR_GLYPH_GAP
}

/// What each part of a pane's row takes whole.
struct PaneRowParts {
    /// The mark, the number and the title.
    leading: f32,
    dot: Option<f32>,
    chip: Option<f32>,
    /// With the gap before it.
    elapsed: Option<f32>,
}

impl PaneRowParts {
    fn of(
        row: &PaneRow,
        elapsed: Option<&str>,
        theme: &Theme,
        metrics: Metrics,
        width_of: TextWidth,
    ) -> PaneRowParts {
        let mark = match row.agent {
            Some(_) => metrics.glyph(),
            None => metrics.glyph() * TERMINAL_ASPECT_RATIO,
        };
        let number = row.number.map_or(0.0, |number| {
            position_badge_width(number, metrics, width_of) + SIDEBAR_GLYPH_GAP
        });
        let weight = if row.is_focused {
            FontWeight::MEDIUM
        } else {
            FontWeight::NORMAL
        };
        let title = width_of(&row.title, TextFace::Interface(weight), metrics.secondary());
        PaneRowParts {
            leading: mark + number + title,
            dot: row.state.map(|_| dot_diameter(theme)),
            chip: (!row.workers.is_empty()).then(|| chip_width(&row.workers, metrics, width_of)),
            elapsed: elapsed
                .map(|text| RAIL_GAP + width_of(text, TextFace::Monospaced, metrics.badge())),
        }
    }
}

fn dot_diameter(theme: &Theme) -> f32 {
    INLINE_STATE_DOT_DIAMETER * theme.state_dot_scale()
}

fn elapsed_in_state(row: &PaneRow) -> Option<String> {
    row.state
        .and_then(|_| short_elapsed_since(row.since, Instant::now()))
}

/// The row's width with its title whole and nothing given up.
pub(super) fn pane_row_width(
    row: &PaneRow,
    theme: &Theme,
    metrics: Metrics,
    width_of: TextWidth,
) -> f32 {
    let elapsed = elapsed_in_state(row);
    let parts = PaneRowParts::of(row, elapsed.as_deref(), theme, metrics, width_of);
    // The spacer's own gap is there with nothing after it.
    let trailing = trailing_width(parts.dot, parts.chip, parts.elapsed).max(SIDEBAR_GLYPH_GAP);
    width_around_glyph(metrics) + parts.leading + trailing
}

/// The one the keyboard is in is drawn in the text colour.
pub(super) fn pane_row(
    id: impl Into<ElementId>,
    row: &PaneRow,
    row_width: f32,
    theme: &Theme,
    metrics: Metrics,
    width_of: TextWidth,
    cx: &App,
) -> Stateful<Div> {
    let color = |key| theme.interface_color(key, InterfaceSection::ProjectsPanel);
    let text = if row.is_focused {
        color(InterfaceColorKey::Text)
    } else {
        color(InterfaceColorKey::TextSecondary)
    };
    let glyph_height = metrics.glyph();
    let state_color = row
        .state
        .map(|state| theme.interface_color(dot_color_key(state), InterfaceSection::States));
    let dot = dot_diameter(theme);
    let elapsed = elapsed_in_state(row);
    let parts = PaneRowParts::of(row, elapsed.as_deref(), theme, metrics, width_of);
    let fit = pane_row_fit(
        width_beside_glyph(row_width, metrics) - parts.leading,
        parts.dot,
        parts.chip,
        parts.elapsed,
    );
    let pane = SessionId::from_uuid(row.pane);
    let agent_name = row.agent.as_deref().map(agent_display_name);
    let spoken = spoken::pane(SpokenPane {
        title: &row.title,
        agent_name: agent_name.as_deref(),
        position: row.number.map(|number| (number, row.pane_count)),
        is_focused: row.is_focused,
        state: row.state,
        workers: (!row.workers.is_empty()).then(|| worker_count_text(&row.workers)),
        elapsed: elapsed.clone(),
    });
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(spoken)
        .aria_selected(row.is_focused)
        .flex()
        .flex_row()
        .items_center()
        .gap(px(SIDEBAR_GLYPH_GAP))
        .h(px(metrics.pane_row_height()))
        .pl(px(metrics.worktree_indent() + metrics.pane_glyph_size()))
        .pr(px(SIDEBAR_ROW_SIDE_INSET))
        .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
        .hover(|row| row.bg(color(InterfaceColorKey::Fill)))
        .child(pane_mark(row.agent.as_deref(), glyph_height, text, theme))
        .when_some(row.number, |line, number| {
            line.child(position_badge(
                number,
                color(InterfaceColorKey::TextTertiary),
                metrics,
            ))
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
        .when(fit.shows_chip, |line| {
            line.children(worker_chip(
                SharedString::from(format!("pane-row-workers-{}", row.pane)),
                pane,
                &row.workers,
                cx,
            ))
        })
        .when_some(row.state.zip(state_color), |line, (state, state_color)| {
            line.child(
                div()
                    .id(SharedString::from(format!("pane-row-state-{}", row.pane)))
                    .flex_none()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(RAIL_GAP))
                    .with_tooltip(state_name(Some(state)))
                    .child(state_dot(dot_kind(state), state_color, dot))
                    .when_some(elapsed.filter(|_| fit.shows_elapsed), |rail, elapsed| {
                        rail.child(
                            div()
                                .font_family(MONOSPACED_FAMILY)
                                .text_size(px(metrics.badge()))
                                .text_color(state_color)
                                .child(SharedString::from(elapsed)),
                        )
                    }),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_with_room_for_everything_keeps_the_chip_and_the_time() {
        let fit = pane_row_fit(100.0, Some(6.0), Some(30.0), Some(20.0));
        assert!(fit.shows_chip && fit.shows_elapsed);
    }

    #[test]
    fn a_crowded_row_drops_the_chip_before_the_time() {
        let fit = pane_row_fit(40.0, Some(6.0), Some(30.0), Some(20.0));
        assert_eq!(
            fit,
            PaneRowFit {
                shows_chip: false,
                shows_elapsed: true
            }
        );
        let narrower = pane_row_fit(10.0, Some(6.0), Some(30.0), Some(20.0));
        assert!(!narrower.shows_chip && !narrower.shows_elapsed);
    }

    #[test]
    fn a_row_with_no_time_gives_the_chip_all_the_room() {
        let fit = pane_row_fit(60.0, Some(6.0), Some(30.0), None);
        assert!(fit.shows_chip && !fit.shows_elapsed);
    }

    #[test]
    fn a_chip_with_no_state_beside_it_also_pays_the_gap_after_the_spacer() {
        let chip = 30.0;
        let both_gaps = chip + 2.0 * SIDEBAR_GLYPH_GAP;
        assert!(pane_row_fit(both_gaps, None, Some(chip), None).shows_chip);
        assert!(!pane_row_fit(both_gaps - 1.0, None, Some(chip), None).shows_chip);
    }
}
