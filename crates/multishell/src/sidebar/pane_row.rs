//! A pane under the selected worktree: its agent's mark, its number where its
//! tab is split, its title, its workers, and its state with the time in it.

use gpui::{App, Div, ElementId, FontWeight, Role, SharedString, Stateful, div, prelude::*, px};
use multishell_core::shared::continuous_instant::ContinuousInstant;
use multishell_ui::appearance::MONOSPACED_FAMILY;
use multishell_ui::components::state_dot::state_dot;
use multishell_ui::components::tooltip::WithTooltip;
use multishell_ui::metrics::{INLINE_STATE_DOT_DIAMETER, Metrics, SIDEBAR_ROW_SIDE_INSET};
use multishell_ui::text_width::{TextFace, TextWidth};
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};

use super::row_metrics::{SIDEBAR_GLYPH_GAP, worktree_indent};
use super::worktree_row::{NAME_KEPT_SAMPLE, width_around_glyph, width_beside_glyph};
use crate::agent_launch::agent_display_name;
use crate::agents::worker_count_text;
use crate::agents::{
    PaneMark, chip_width, pane_mark, position_badge, position_badge_width, short_elapsed_since,
    worker_chip,
};
use crate::spoken::{self, SpokenPane, state_name};
use crate::tabs::{PaneRow, dot_color_key, dot_kind};

/// Between the state dot and the time beside it.
const RAIL_GAP: f32 = 4.0;
/// Kept clear after the title, beside the row's gap.
const TITLE_CLEARANCE: f32 = 4.0;

/// What a row gives up once its title is cut to a few letters: the chip first,
/// then the time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PaneRowFit {
    shows_chip: bool,
    shows_elapsed: bool,
}

/// `room` is what the row leaves after the least its title keeps. The state's
/// rail holds the dot and the time; `elapsed` is the time with its gap.
fn pane_row_fit(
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

/// The chip and the state's rail with what is kept clear before them.
fn trailing_width(dot: Option<f32>, chip: Option<f32>, elapsed: Option<f32>) -> f32 {
    let rail = dot.map(|dot| dot + elapsed.unwrap_or(0.0));
    let items: Vec<f32> = [chip, rail].into_iter().flatten().collect();
    // The title keeps its own clearance and a gap with nothing after it too.
    let gaps = items.len().max(1) as f32 * SIDEBAR_GLYPH_GAP;
    items.iter().sum::<f32>() + gaps + TITLE_CLEARANCE
}

/// What each part of a pane's row takes whole.
struct PaneRowParts {
    /// The mark and the number.
    leading: f32,
    title: f32,
    /// `abc…` in the title's face, kept clear for a shorter title too.
    kept_title: f32,
    dot: Option<f32>,
    chip: Option<f32>,
    /// With the gap before it.
    elapsed: Option<f32>,
}

fn title_weight(row: &PaneRow) -> FontWeight {
    if row.is_focused {
        FontWeight::SEMIBOLD
    } else {
        FontWeight::NORMAL
    }
}

fn mark_of_row(row: &PaneRow) -> PaneMark<'_> {
    PaneMark::of(row.agent.as_deref(), row.is_action)
}

impl PaneRowParts {
    fn of(
        row: &PaneRow,
        elapsed: Option<&str>,
        theme: &Theme,
        metrics: Metrics,
        width_of: TextWidth,
    ) -> PaneRowParts {
        let mark = metrics.pane_glyph_size();
        let number = row.number.map_or(0.0, |number| {
            position_badge_width(number, metrics, width_of) + SIDEBAR_GLYPH_GAP
        });
        let face = TextFace::Interface(title_weight(row));
        PaneRowParts {
            leading: mark + number,
            title: width_of(&row.title, face, metrics.caption()),
            kept_title: width_of(NAME_KEPT_SAMPLE, face, metrics.caption()),
            dot: row.state.map(|_| dot_diameter(theme)),
            chip: (!row.workers.is_empty()).then(|| chip_width(&row.workers, metrics, width_of)),
            elapsed: elapsed
                .map(|text| RAIL_GAP + width_of(text, TextFace::Monospaced, metrics.badge())),
        }
    }

    /// In a row `row_width` wide.
    fn fit_in(&self, row_width: f32, metrics: Metrics) -> PaneRowFit {
        pane_row_fit(
            width_beside_glyph(row_width, metrics) - self.leading - self.kept_title,
            self.dot,
            self.chip,
            self.elapsed,
        )
    }
}

fn dot_diameter(theme: &Theme) -> f32 {
    INLINE_STATE_DOT_DIAMETER * theme.state_dot_scale()
}

pub(super) fn shows_time_in_state(row: &PaneRow) -> bool {
    row.state.is_some() && row.since.is_some()
}

fn elapsed_in_state(row: &PaneRow) -> Option<String> {
    row.state
        .and_then(|_| short_elapsed_since(row.since, ContinuousInstant::now()))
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
    let trailing = trailing_width(parts.dot, parts.chip, parts.elapsed);
    width_around_glyph(metrics) + parts.leading + parts.title.max(parts.kept_title) + trailing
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
    let state_color = row
        .state
        .map(|state| theme.interface_color(dot_color_key(state), InterfaceSection::States));
    let dot = dot_diameter(theme);
    let elapsed = elapsed_in_state(row);
    let parts = PaneRowParts::of(row, elapsed.as_deref(), theme, metrics, width_of);
    let fit = parts.fit_in(row_width, metrics);
    let after_title = match fit.shows_chip || row.state.is_some() {
        true => TITLE_CLEARANCE,
        false => TITLE_CLEARANCE + SIDEBAR_GLYPH_GAP,
    };
    let pane = row.pane;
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
        .pl(px(worktree_indent(metrics) + metrics.pane_glyph_size()))
        .pr(px(SIDEBAR_ROW_SIDE_INSET))
        .child(pane_mark(
            mark_of_row(row),
            metrics.pane_glyph_size(),
            text,
            theme,
        ))
        .when_some(row.number, |line, number| {
            line.child(position_badge(
                number,
                color(InterfaceColorKey::TextTertiary),
                metrics,
            ))
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .pr(px(after_title))
                .truncate()
                .text_size(px(metrics.caption()))
                .font_weight(title_weight(row))
                .text_color(text)
                .child(SharedString::from(row.title.clone())),
        )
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
    use multishell_core::shared::id::PaneId;
    use std::time::Duration;

    use multishell_ui::metrics::DEFAULT_UI_FONT_SIZE;
    use multishell_ui::theme::default_theme;

    use super::*;
    use crate::agents::sample_worker;

    #[test]
    fn a_long_title_is_cut_down_to_a_few_letters_before_the_row_gives_up_its_chip_or_time() {
        let row = PaneRow {
            pane: PaneId::new(),
            number: None,
            pane_count: 1,
            title: "Request authentication".to_owned(),
            state: Some(multishell_daemon::SessionState::Running),
            is_focused: false,
            agent: None,
            is_action: false,
            since: None,
            workers: vec![sample_worker("a")],
        };
        let metrics = Metrics::new(DEFAULT_UI_FONT_SIZE);
        let width_of = |text: &str, _: TextFace, _: f32| 10.0 * text.chars().count() as f32;
        let theme = default_theme();
        let parts = PaneRowParts::of(&row, Some("10m"), theme, metrics, &width_of);
        let title_width = 220.0;
        let cut_title_width = 40.0;
        let whole = pane_row_width(&row, theme, metrics, &width_of) + parts.elapsed.unwrap();
        let narrowest = whole - title_width + cut_title_width;

        let rounding_error = 0.01;
        let fit = parts.fit_in(narrowest + rounding_error, metrics);
        assert!(fit.shows_chip && fit.shows_elapsed);
        let narrower = parts.fit_in(narrowest - 1.0, metrics);
        assert!(!narrower.shows_chip && narrower.shows_elapsed);
    }

    #[test]
    fn a_working_pane_says_how_long_it_has_worked_and_one_with_no_state_says_no_time() {
        let working = PaneRow {
            pane: PaneId::new(),
            number: None,
            pane_count: 1,
            title: "zsh".to_owned(),
            state: Some(multishell_daemon::SessionState::Running),
            is_focused: false,
            agent: None,
            is_action: false,
            since: ContinuousInstant::now().checked_sub(Duration::from_secs(600)),
            workers: Vec::new(),
        };
        let idle = PaneRow {
            state: None,
            ..working.clone()
        };

        assert_eq!(elapsed_in_state(&working).as_deref(), Some("10m"));
        assert_eq!(elapsed_in_state(&idle), None);
    }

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
    fn a_chip_with_no_state_beside_it_also_pays_what_the_title_keeps_clear() {
        let chip = 30.0;
        let needed = TITLE_CLEARANCE + SIDEBAR_GLYPH_GAP + chip;
        assert!(pane_row_fit(needed, None, Some(chip), None).shows_chip);
        assert!(!pane_row_fit(needed - 1.0, None, Some(chip), None).shows_chip);
    }
}
