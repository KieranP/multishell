//! A pull request's glyph with its corner dot, and a CI run's, as rows and the
//! panel's pages draw them.

use std::time::Duration;

use gpui::{AnyElement, Div, Svg, TimedTransformation, Transformation, div, prelude::*, px, svg};
use multishell_daemon::{CiRunStatus, PullRequestState};

use super::marks::{PullRequestMark, ci_run_color};
use super::merge_path::{MergeStep, MergeStepKind};
use crate::icons::Icon;
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};

const RUNNING_TURN: Duration = Duration::from_secs(1);

/// The grid the glyphs are drawn on, and the corner dot's place there. The
/// notched icons cut a ring around it, as GPUI cannot take one out of a drawing.
const GRID_SIDE: f32 = 16.0;
const CORNER_CENTRE: (f32, f32) = (13.0, 3.0);
const CORNER_RADIUS: f32 = 2.6;

pub(crate) fn pull_request_glyph(mark: PullRequestMark, theme: &Theme, side: f32) -> Div {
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

pub(crate) fn ci_run_glyph(status: CiRunStatus, theme: &Theme, side: f32) -> AnyElement {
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

/// A merge path step's, in the files panel.
pub(crate) fn merge_step_glyph(step: MergeStep, theme: &Theme, side: f32) -> AnyElement {
    let drawn = |icon, key, section| {
        drawing(icon, side)
            .text_color(theme.interface_color(key, section))
            .into_any_element()
    };
    if step.warns_of_conflicts() {
        let section = InterfaceSection::PullRequests;
        drawn(Icon::Warning, InterfaceColorKey::Conflicts, section)
    } else if step.kind == MergeStepKind::Comments {
        let section = InterfaceSection::FilesPanel;
        drawn(
            Icon::SpeechBubble,
            InterfaceColorKey::TextSecondary,
            section,
        )
    } else {
        ci_run_glyph(step.status, theme, side)
    }
}

fn drawing(icon: Icon, side: f32) -> Svg {
    svg().path(icon.path()).size(px(side))
}
