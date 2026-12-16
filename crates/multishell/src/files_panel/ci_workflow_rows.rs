//! A run's workflows and their jobs on the CI page, each job a button to its
//! page over what the run's report says of it, under a title that collapses
//! them. See Docs/design/services/marks-and-pages.md.

use gpui::{
    Context, Div, FontWeight, Hsla, Role, SharedString, Stateful, Window, div, prelude::*, px,
};
use multishell_core::model::worktree::Worktree;
use multishell_daemon::{CiJob, CiRun, CiRunStatus, CiWorkflow};

use super::FilesPanel;
use super::ci_failure_text::failure_text;
use super::service_page::{PAGE_SIDE_INSET, page_note};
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

/// What every row under the card is drawn from.
pub(super) struct WorkflowDrawing<'a> {
    pub(super) worktree: &'a Worktree,
    pub(super) theme: &'a Theme,
    pub(super) metrics: Metrics,
}

impl WorkflowDrawing<'_> {
    pub(super) fn color(&self, key: InterfaceColorKey) -> Hsla {
        self.theme
            .interface_color(key, InterfaceSection::FilesPanel)
    }

    /// The whole row collapses what is under it.
    pub(super) fn section_header(
        &self,
        id: &'static str,
        title: String,
        is_expanded: bool,
        toggle: impl Fn(&mut FilesPanel, &mut Context<FilesPanel>) + 'static,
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
                toggle(panel, cx);
                cx.notify();
            }))
    }

    /// What was read of one run, each row's id naming it as several can be open.
    pub(super) fn run_rows(
        &self,
        run: &CiRun,
        window: &mut Window,
        cx: &mut Context<FilesPanel>,
    ) -> Div {
        let (theme, metrics) = (self.theme, self.metrics);
        let workflows = services::workflows_of(run, self.worktree, cx).to_vec();
        let report = services::failure_report_of(run, self.worktree, cx).cloned();
        let run_id = &run.id;
        let mut rows = div().flex_none().flex().flex_col();
        for (index, workflow) in workflows.iter().enumerate() {
            rows = rows.child(self.workflow_row(format!("ci-workflow {run_id} {index}"), workflow));
            for (job_index, job) in workflow.jobs.iter().enumerate() {
                let place = format!("{run_id} {index} {job_index}");
                let report = report.as_ref();
                let excerpt = report.and_then(|it| it.excerpt_of(&workflow.name, &job.name));
                let text = excerpt.map(|excerpt| {
                    let id = format!("ci-job-text {place}");
                    let indent = metrics.service_page_job_indent();
                    failure_text(id, &excerpt, indent, theme, metrics, window, cx)
                });
                rows = rows
                    .child(self.job_row(format!("ci-job {place}"), job))
                    .children(text);
            }
        }
        let unplaced = report.as_ref().map(|it| it.unplaced_among(&workflows));
        let unplaced = unplaced.unwrap_or_default();
        let run_output = format!("ci-run-output {run_id}");
        rows = rows.children((!unplaced.is_empty()).then(|| self.run_output_row(run_output)));
        for (index, excerpt) in unplaced.into_iter().enumerate() {
            let id = format!("ci-run-output-text {run_id} {index}");
            rows = rows.child(failure_text(id, excerpt, 0.0, theme, metrics, window, cx));
        }
        let is_cut_short = report.as_ref().is_some_and(|it| it.is_cut_short);
        let notes = [
            is_cut_short.then(|| t!("panel-ci-report-cut")),
            services::run_details_problem(run, self.worktree, cx),
        ];
        let notes = notes.into_iter().flatten().enumerate();
        rows.children(notes.map(|(index, note)| {
            page_note(
                format!("ci-run-note {run_id} {index}"),
                note,
                theme,
                metrics,
            )
        }))
    }

    /// Over the report's text that names no job listed.
    fn run_output_row(&self, id: String) -> Stateful<Div> {
        read_text(SharedString::from(id.clone()), t!("handoff-run-output"))
            .debug_selector(move || id)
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

    fn workflow_row(&self, id: String, workflow: &CiWorkflow) -> Stateful<Div> {
        self.row(id, workflow.status)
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
    fn job_row(&self, row_id: String, job: &CiJob) -> Stateful<Div> {
        let color = match job.status {
            CiRunStatus::Failed => InterfaceColorKey::Text,
            _ => InterfaceColorKey::TextSecondary,
        };
        let indent = PAGE_SIDE_INSET + self.metrics.service_page_job_indent();
        let row = self
            .row(row_id, job.status)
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
