//! A pull request's glyph with its corner dot, and a CI run's, as rows and the
//! panel's pages draw them.

use std::time::Duration;

use gpui::{AnyElement, Div, Svg, div, prelude::*, px, svg};
use multishell_platform::{GlyphMotion, GlyphStroke};
use multishell_services::{CiRunStatus, PullRequestState};
use multishell_ui::components::moving_glyph::MovingGlyph;
use multishell_ui::icons::Icon;
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};

use super::marks::{PullRequestMark, ci_run_color};
use super::merge_path::{MergeStep, MergeStepKind};

const RUNNING: GlyphMotion = GlyphMotion::Turning {
    period: Duration::from_secs(1),
};
/// `Icon::RunRunning`'s.
const RUNNING_STROKE: GlyphStroke = GlyphStroke {
    arcs: &[
        (0.0, 0.25),
        (0.2997, 0.4503),
        (0.5497, 0.7003),
        (0.7861, 0.9239),
    ],
    radius: 6.5 / GRID_SIDE,
    width: 1.6 / GRID_SIDE,
};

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

/// `area` is what the glyph sits on, for a cancelled run's grey. One to an element with an id,
/// which a running one's is known by.
pub(crate) fn ci_run_glyph(
    status: CiRunStatus,
    area: InterfaceSection,
    theme: &Theme,
    side: f32,
) -> AnyElement {
    ci_run_glyph_dimmed(status, area, theme, side, 1.0)
}

/// In a row dimmed to `opacity`, which would not dim a ring the compositor turns.
pub(crate) fn ci_run_glyph_dimmed(
    status: CiRunStatus,
    area: InterfaceSection,
    theme: &Theme,
    side: f32,
    opacity: f32,
) -> AnyElement {
    let icon = match status {
        CiRunStatus::Passed => Icon::RunPassed,
        CiRunStatus::Failed => Icon::RunFailed,
        CiRunStatus::Running => Icon::RunRunning,
        CiRunStatus::OnHold => Icon::RunOnHold,
        CiRunStatus::Cancelled => Icon::RunCancelled,
        CiRunStatus::Unknown => Icon::RunUnknown,
    };
    let (key, section) = ci_run_color(status, area);
    let color = theme.interface_color(key, section).opacity(opacity);
    if status == CiRunStatus::Running {
        let (id, path) = ("running-ring", icon.path());
        return MovingGlyph::new(id, path, RUNNING_STROKE, RUNNING, color, side).into_any_element();
    }
    drawing(icon, side).text_color(color).into_any_element()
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
        ci_run_glyph(step.status, InterfaceSection::FilesPanel, theme, side)
    }
}

fn drawing(icon: Icon, side: f32) -> Svg {
    svg().path(icon.path()).size(px(side))
}
