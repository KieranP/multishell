//! A worktree row's pull request and CI run glyphs, each opening the files
//! panel on its page. See Docs/design/services/marks-and-pages.md.

use std::time::Duration;

use gpui::{
    AnyElement, App, Div, ElementId, Role, Stateful, Svg, TimedTransformation, Transformation,
    Window, div, prelude::*, px, svg,
};
use multishell_core::shared::files_panel::FilesPanelMode;
use multishell_daemon::{CiRunStatus, PullRequestState};

use crate::components::tooltip::WithTooltip;
use crate::icons::Icon;
use crate::metrics::Metrics;
use crate::services::{PullRequestMark, ServiceMarks, ServiceWords, ci_run_color};
use crate::theme::Theme;

const GLYPH_GAP: f32 = 4.0;
const RUNNING_TURN: Duration = Duration::from_secs(1);

/// The grid the glyphs are drawn on, and the corner dot's place there. The
/// notched icons cut a ring around it, as GPUI cannot take one out of a drawing.
const GRID_SIDE: f32 = 16.0;
const CORNER_CENTRE: (f32, f32) = (13.0, 3.0);
const CORNER_RADIUS: f32 = 2.6;

pub(super) fn service_glyphs_width(marks: ServiceMarks, metrics: Metrics) -> f32 {
    let glyphs = marks.count();
    glyphs as f32 * metrics.service_glyph_size() + glyphs.saturating_sub(1) as f32 * GLYPH_GAP
}

/// One tooltip over both glyphs. `None` for a row with neither.
pub(super) fn service_glyphs(
    row: &ElementId,
    marks: ServiceMarks,
    words: ServiceWords,
    show_page: impl Fn(FilesPanelMode, &mut Window, &mut App) + Clone + 'static,
    theme: &Theme,
    metrics: Metrics,
) -> Option<AnyElement> {
    if marks.count() == 0 {
        return None;
    }
    let side = metrics.service_glyph_size();
    let button = |part: &'static str, label: Option<String>, page: FilesPanelMode| {
        let (row, show_page) = (row.clone(), show_page.clone());
        let selector = format!("{part} {row}");
        div()
            .id((row, part))
            .debug_selector(move || selector)
            .flex_none()
            .role(Role::Button)
            .aria_label(label.unwrap_or_default())
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                show_page(page, window, cx);
            })
    };
    let pull_request = marks.pull_request.map(|mark| {
        button(
            "pull-request",
            words.pull_request,
            FilesPanelMode::PullRequest,
        )
        .child(pull_request_glyph(mark, theme, side))
    });
    let ci_run = marks.ci_run.map(|status| {
        button("ci-run", words.ci_run, FilesPanelMode::CiRuns)
            .child(ci_run_glyph(status, theme, side))
    });
    Some(
        glyph_pair(row)
            .children(pull_request)
            .children(ci_run)
            .with_tooltip(words.tooltip)
            .into_any_element(),
    )
}

fn glyph_pair(row: &ElementId) -> Stateful<Div> {
    div()
        .id((row.clone(), "services"))
        .flex_none()
        .flex()
        .flex_row()
        .gap(px(GLYPH_GAP))
}

fn pull_request_glyph(mark: PullRequestMark, theme: &Theme, side: f32) -> Div {
    let icon = match (mark.state, mark.corner.is_some()) {
        (PullRequestState::Open, false) => Icon::PullRequestOpen,
        (PullRequestState::Open, true) => Icon::PullRequestOpenNotched,
        (PullRequestState::Draft, false) => Icon::PullRequestDraft,
        (PullRequestState::Draft, true) => Icon::PullRequestDraftNotched,
        (PullRequestState::Closed, _) => Icon::PullRequestClosed,
        (PullRequestState::Merged, _) => Icon::PullRequestMerged,
    };
    let (key, section) = mark.color;
    let unit = side / GRID_SIDE;
    let dot = mark.corner.map(|(key, section)| {
        let (x, y) = CORNER_CENTRE;
        div()
            .absolute()
            .left(px((x - CORNER_RADIUS) * unit))
            .top(px((y - CORNER_RADIUS) * unit))
            .size(px(2.0 * CORNER_RADIUS * unit))
            .rounded_full()
            .bg(theme.interface_color(key, section))
    });
    div()
        .relative()
        .size(px(side))
        .child(drawing(icon, side).text_color(theme.interface_color(key, section)))
        .children(dot)
}

fn ci_run_glyph(status: CiRunStatus, theme: &Theme, side: f32) -> AnyElement {
    let icon = match status {
        CiRunStatus::Passed => Icon::RunPassed,
        CiRunStatus::Failed => Icon::RunFailed,
        CiRunStatus::Running => Icon::RunRunning,
        CiRunStatus::OnHold => Icon::RunOnHold,
        CiRunStatus::Cancelled => Icon::RunCancelled,
        CiRunStatus::Unknown => Icon::RunUnknown,
    };
    let (key, section) = ci_run_color(status);
    let glyph = drawing(icon, side).text_color(theme.interface_color(key, section));
    if status == CiRunStatus::Running {
        let turn = TimedTransformation::rotation(RUNNING_TURN, Transformation::default());
        return glyph.with_timed_transformation(turn).into_any_element();
    }
    glyph.into_any_element()
}

fn drawing(icon: Icon, side: f32) -> Svg {
    svg().path(icon.path()).size(px(side))
}
