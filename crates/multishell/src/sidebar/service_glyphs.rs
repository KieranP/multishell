//! A worktree row's pull request and CI run glyphs, each opening the files
//! panel on its page. See docs/design/services/marks-and-pages.md.

use gpui::{AnyElement, App, Div, ElementId, Role, Stateful, Window, div, prelude::*, px};
use multishell_core::shared::files_panel::FilesPanelMode;
use multishell_ui::components::keyboard_control::KeyboardControl;
use multishell_ui::components::tooltip::WithTooltip;
use multishell_ui::metrics::{GLYPH_BUTTON_CORNER_RADIUS, Metrics};
use multishell_ui::theme::{InterfaceSection, Theme};

use crate::services::{ServiceMarks, ServiceWords, ci_run_glyph, pull_request_glyph};

const GLYPH_GAP: f32 = 4.0;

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
            .reached_by_tab_alone(GLYPH_BUTTON_CORNER_RADIUS)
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
        button("ci-run", words.ci_run, FilesPanelMode::CiRuns).child(ci_run_glyph(
            status,
            InterfaceSection::ProjectsPanel,
            theme,
            side,
        ))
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
