//! A run's workflows and their jobs on the CI page, each job a button to its
//! page over what the run's report says of it, under a title that collapses
//! them. See Docs/design/services/marks-and-pages.md.

use gpui::{
    Context, Div, FontWeight, Hsla, Role, SharedString, Stateful, Window, div, prelude::*, px,
};
use multishell_core::model::worktree::Worktree;
use multishell_daemon::{CiFailureReport, CiJob, CiRunStatus, CiWorkflow};

use super::FilesPanel;
use super::ci_failure_text::failure_text;
use super::service_page::PAGE_SIDE_INSET;
use crate::components::disclosure_chevron::{chevron_turn, disclosure_chevron};
use crate::components::screen_reader::{DisabledControl, ScreenReaderText, read_text};
use crate::components::tooltip::WithTooltip;
use crate::metrics::Metrics;
use crate::services::{self, ci_run_glyph, spoken_ci_status};
use crate::terminal::MONOSPACED_FAMILY;
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};
use crate::words::t;

const ROW_GLYPH_GAP: f32 = 7.0;
const CHEVRON_GAP: f32 = 6.0;
const DISABLED_OPACITY: f32 = 0.5;
const RUN_OUTPUT: &str = "ci-run-output";

/// What every row under the card is drawn from.
pub(super) struct WorkflowDrawing<'a> {
    pub(super) worktree: &'a Worktree,
    pub(super) theme: &'a Theme,
    pub(super) metrics: Metrics,
}

impl WorkflowDrawing<'_> {
    fn color(&self, key: InterfaceColorKey) -> Hsla {
        self.theme
            .interface_color(key, InterfaceSection::FilesPanel)
    }

    /// The whole row collapses what is under it.
    pub(super) fn section_header(
        &self,
        id: &'static str,
        title: String,
        is_expanded: bool,
        toggle: impl Fn(&mut FilesPanel) + 'static,
        cx: &Context<FilesPanel>,
    ) -> Stateful<Div> {
        let faint = self.color(InterfaceColorKey::TextTertiary);
        let size = self.metrics.service_page_mark_size();
        let chevron = disclosure_chevron(chevron_turn(is_expanded), size, faint);
        div()
            .id(id)
            .debug_selector(move || id.to_owned())
            .role(Role::Button)
            .aria_label(title.clone())
            .aria_expanded(is_expanded)
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(CHEVRON_GAP))
            .px(px(PAGE_SIDE_INSET))
            .h(px(self.metrics.pane_row_height()))
            .text_size(px(self.metrics.small()))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(faint)
            .child(chevron.flex_none())
            .child(title.to_uppercase())
            .on_click(cx.listener(move |panel, _, _, cx| {
                toggle(panel);
                cx.notify();
            }))
    }

    pub(super) fn rows(
        &self,
        workflows: &[CiWorkflow],
        report: Option<&CiFailureReport>,
        window: &mut Window,
        cx: &mut Context<FilesPanel>,
    ) -> Div {
        let (theme, metrics) = (self.theme, self.metrics);
        let mut rows = div().flex_none().flex().flex_col();
        for (index, workflow) in workflows.iter().enumerate() {
            rows = rows.child(self.workflow_row(index, workflow));
            for (job_index, job) in workflow.jobs.iter().enumerate() {
                let excerpt = report.and_then(|it| it.excerpt_of(&workflow.name, &job.name));
                let text = excerpt.map(|excerpt| {
                    let id = format!("ci-job-text {index} {job_index}");
                    let indent = metrics.service_page_job_indent();
                    failure_text(id, &excerpt, indent, theme, metrics, window, cx)
                });
                rows = rows
                    .child(self.job_row(index, job_index, job))
                    .children(text);
            }
        }
        let unplaced = report.map(|it| it.unplaced_among(workflows));
        let unplaced = unplaced.unwrap_or_default();
        rows = rows.children((!unplaced.is_empty()).then(|| self.run_output_row()));
        for (index, excerpt) in unplaced.into_iter().enumerate() {
            let id = format!("ci-run-output-text {index}");
            rows = rows.child(failure_text(id, excerpt, 0.0, theme, metrics, window, cx));
        }
        rows
    }

    /// Over the report's text that names no job listed.
    fn run_output_row(&self) -> Stateful<Div> {
        read_text(RUN_OUTPUT, t!("handoff-run-output"))
            .debug_selector(|| RUN_OUTPUT.to_owned())
            .flex_none()
            .flex()
            .items_center()
            .px(px(PAGE_SIDE_INSET))
            .h(px(self.metrics.pane_row_height()))
            .whitespace_nowrap()
            .text_size(px(self.metrics.secondary()))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(self.color(InterfaceColorKey::Text))
    }

    fn workflow_row(&self, index: usize, workflow: &CiWorkflow) -> Stateful<Div> {
        self.row(format!("ci-workflow {index}"), workflow.status)
            .reads_as(spoken(&workflow.name, workflow.status))
            .pl(px(PAGE_SIDE_INSET))
            .child(
                name_text(&workflow.name)
                    .text_ellipsis()
                    .text_size(px(self.metrics.secondary()))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(self.color(InterfaceColorKey::Text)),
            )
    }

    /// A button to its page, dimmed where the service gave nothing to find it by.
    fn job_row(&self, workflow_index: usize, index: usize, job: &CiJob) -> Stateful<Div> {
        let color = match job.status {
            CiRunStatus::Failed => InterfaceColorKey::Text,
            _ => InterfaceColorKey::TextSecondary,
        };
        let indent = PAGE_SIDE_INSET + self.metrics.service_page_job_indent();
        let row = self
            .row(format!("ci-job {workflow_index} {index}"), job.status)
            .role(Role::Button)
            .aria_label(spoken(&job.name, job.status))
            .pl(px(indent))
            .child(
                name_text(&job.name)
                    .text_ellipsis_middle()
                    .font_family(MONOSPACED_FAMILY)
                    .text_size(px(self.metrics.caption()))
                    .text_color(self.color(color)),
            );
        let Some(id) = job.id.clone() else {
            return row
                .with_tooltip(job.name.clone())
                .opacity(DISABLED_OPACITY)
                .reads_as_disabled();
        };
        let worktree = self.worktree.id().clone();
        row.with_tooltip(t!("action-open-job", job = job.name.as_str()))
            .on_click(move |_, _, cx| services::open_ci_job(&worktree, id.clone(), cx))
    }

    fn row(&self, id: String, status: CiRunStatus) -> Stateful<Div> {
        let side = self.metrics.service_page_row_glyph_size();
        let id = SharedString::from(id);
        div()
            .id(id.clone())
            .debug_selector(move || id.to_string())
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(ROW_GLYPH_GAP))
            .pr(px(PAGE_SIDE_INSET))
            .h(px(self.metrics.pane_row_height()))
            .child(ci_run_glyph(status, self.theme, side))
    }
}

fn name_text(name: &str) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .child(SharedString::from(name.to_owned()))
}

fn spoken(name: &str, status: CiRunStatus) -> String {
    format!("{name}, {}", spoken_ci_status(status))
}
