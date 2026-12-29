//! A run's workflows and their jobs on the CI page, each job a button to its page. See
//! docs/design/services/marks-and-pages.md.

use gpui::{Context, Div, FontWeight, Role, SharedString, Stateful, Window, div, prelude::*, px};
use multishell_core::model::worktree::Worktree;
use multishell_services::{CiJob, CiRun, CiRunStatus, CiWorkflow};
use multishell_ui::components::disclosure_chevron::disclosure_chevron;
use multishell_ui::components::keyboard_control::KeyboardControl;
use multishell_ui::components::screen_reader::{DisabledControl, ScreenReaderText, read_text};
use multishell_ui::components::spacer::spacer;
use multishell_ui::components::tooltip::WithTooltip;
use multishell_ui::fonts::MONOSPACED_FAMILY;
use multishell_ui::metrics::{DISABLED_OPACITY, GLYPH_BUTTON_CORNER_RADIUS, Metrics};
use multishell_ui::sized_text::SizedText;
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection};

use super::FilesPanel;
use super::ci_failure_excerpt::failure_excerpt;
use super::handoff_slot::{HandoffSlots, beside_slot};
use super::service_page::{PAGE_SIDE_INSET, page_mark_size, page_note};
use crate::services::{self, CiFailure, CiFailurePlace, ci_run_glyph_dimmed, spoken_ci_status};
use crate::spoken::parts_in_turn;
use crate::words::t;

const ROW_GLYPH_GAP: f32 = 7.0;
const CHEVRON_GAP: f32 = 6.0;
const JOB_NOTE_BOTTOM_GAP: f32 = 4.0;
const JOB_BOX: &str = "ci-job-box";
const RUN_OUTPUT_BOX: &str = "ci-run-output-box";

/// What every row under the card is drawn from.
pub(super) struct WorkflowDrawing<'a> {
    pub(super) worktree: &'a Worktree,
    pub(super) slots: HandoffSlots<'a>,
}

impl WorkflowDrawing<'_> {
    /// The whole row collapses what is under it. `detail` follows the title in
    /// its own case.
    pub(super) fn section_header(
        &self,
        id: &'static str,
        title: String,
        detail: Option<String>,
        is_expanded: bool,
        toggle: impl Fn(&mut FilesPanel, &mut Context<FilesPanel>) + 'static,
        cx: &Context<FilesPanel>,
    ) -> Stateful<Div> {
        let faint = self.slots.look.color(InterfaceColorKey::TextTertiary);
        let size = page_mark_size(self.slots.look.metrics);
        let chevron = disclosure_chevron(is_expanded, size, faint);
        let spoken = parts_in_turn([Some(title.clone()), detail.clone()]);
        div()
            .id(id)
            .debug_selector(move || id.to_owned())
            .role(Role::Button)
            .aria_label(spoken)
            .aria_expanded(is_expanded)
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(CHEVRON_GAP))
            .px(px(PAGE_SIDE_INSET))
            .h(px(self.slots.look.metrics.pane_row_height()))
            .sized_text(self.slots.look.metrics.small())
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(faint)
            .child(chevron.flex_none())
            .child(title.to_uppercase())
            .children(detail.map(|it| {
                div()
                    .sized_text(self.slots.look.metrics.caption())
                    .font_weight(FontWeight::NORMAL)
                    .child(it)
            }))
            .reached_by_tab_alone(GLYPH_BUTTON_CORNER_RADIUS)
            .on_click(cx.listener(move |panel, _, _, cx| {
                toggle(panel, cx);
                cx.notify();
            }))
    }

    /// What was read of one run, each row's id naming it as several can be open.
    /// `failures` are those Send can carry, none of an earlier run.
    pub(super) fn run_rows(
        &self,
        run: &CiRun,
        failures: &[CiFailure],
        window: &mut Window,
        cx: &mut Context<FilesPanel>,
    ) -> Div {
        let look = self.slots.look;
        let workflows = services::workflows_of(run, self.worktree, cx).to_vec();
        let report = services::failure_report_of(run, self.worktree, cx).cloned();
        let run_id = &run.id;
        let failure_at = |place| failures.iter().find(|it| it.place == place);
        // Every job keeps its slot while any can be sent, so the column holds.
        let has_job_slots = failures
            .iter()
            .any(|it| it.place != CiFailurePlace::RunOutput);
        let mut job_number = 0;
        let mut rows = div().flex_none().flex().flex_col();
        for (index, workflow) in workflows.iter().enumerate() {
            rows = rows.child(self.workflow_row(format!("ci-workflow {run_id} {index}"), workflow));
            for (job_index, job) in workflow.jobs.iter().enumerate() {
                let place = format!("{run_id} {index} {job_index}");
                let report = report.as_ref();
                let excerpt = report.and_then(|it| it.excerpt_of(&workflow.name, &job.name));
                let text = excerpt.map(|excerpt| {
                    let id = format!("ci-job-text {place}");
                    let indent = job_indent(look.metrics);
                    failure_excerpt(id, &excerpt, indent, look, window, cx)
                });
                let failure = failure_at(CiFailurePlace::Job {
                    workflow_index: index,
                    job_index,
                });
                let slot = has_job_slots.then(|| {
                    let item = failure.map(|it| it.item.clone());
                    self.slots.of_row((JOB_BOX, job_number), item, &job.name)
                });
                job_number += 1;
                let awaits_report = failure.is_some() && text.is_none() && !run.is_finished;
                rows = rows
                    .child(inset_beside_slot(
                        self.job_row(format!("ci-job {place}"), job),
                        slot,
                    ))
                    .children(text)
                    .children(awaits_report.then(|| self.report_to_come(place)));
            }
        }
        let unplaced = report.as_ref().map(|it| it.unplaced_among(&workflows));
        let unplaced = unplaced.unwrap_or_default();
        let run_output = format!("ci-run-output {run_id}");
        let slot = failure_at(CiFailurePlace::RunOutput).map(|it| {
            let (id, item) = ((RUN_OUTPUT_BOX, 0), Some(it.item.clone()));
            self.slots.of_row(id, item, &t!("handoff-run-output"))
        });
        rows = rows.children(
            (!unplaced.is_empty())
                .then(|| inset_beside_slot(self.run_output_row(run_output), slot)),
        );
        for (index, excerpt) in unplaced.into_iter().enumerate() {
            let id = format!("ci-run-output-text {run_id} {index}");
            rows = rows.child(failure_excerpt(id, excerpt, 0.0, look, window, cx));
        }
        let is_cut_short = report.as_ref().is_some_and(|it| it.is_cut_short);
        let notes = [
            is_cut_short.then(|| t!("panel-ci-report-cut")),
            services::run_details_problem(run, self.worktree, cx),
        ];
        let notes = notes.into_iter().flatten().enumerate();
        rows.children(
            notes.map(|(index, note)| {
                page_note(format!("ci-run-note {run_id} {index}"), note, look)
            }),
        )
    }

    /// Under a job that failed while its run goes.
    fn report_to_come(&self, place: String) -> Stateful<Div> {
        let id = format!("ci-job-note {place}");
        let indent = 2.0 * job_indent(self.slots.look.metrics);
        read_text(
            SharedString::from(id.clone()),
            t!("panel-ci-report-after-run"),
        )
        .debug_selector(move || id)
        .flex_none()
        .pl(px(PAGE_SIDE_INSET + indent))
        .pr(px(PAGE_SIDE_INSET))
        .pb(px(JOB_NOTE_BOTTOM_GAP))
        .sized_text(self.slots.look.metrics.caption())
        .text_color(self.slots.look.color(InterfaceColorKey::TextSecondary))
    }

    /// Over the report's text that names no job listed.
    fn run_output_row(&self, id: String) -> Stateful<Div> {
        read_text(SharedString::from(id.clone()), t!("handoff-run-output"))
            .debug_selector(move || id)
            .flex_none()
            .flex()
            .items_center()
            .px(px(PAGE_SIDE_INSET))
            .h(px(self.slots.look.metrics.pane_row_height()))
            .whitespace_nowrap()
            .sized_text(self.slots.look.metrics.secondary())
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(self.slots.look.color(InterfaceColorKey::Text))
    }

    fn workflow_row(&self, id: String, workflow: &CiWorkflow) -> Stateful<Div> {
        self.row(id, workflow.status, 1.0)
            .reads_as(spoken(&workflow.name, workflow.status))
            .pl(px(PAGE_SIDE_INSET))
            .child(
                name_text(&workflow.name)
                    .text_ellipsis()
                    .sized_text(self.slots.look.metrics.secondary())
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(self.slots.look.color(InterfaceColorKey::Text)),
            )
    }

    /// A button to its page, dimmed where the service gave nothing to find it by.
    fn job_row(&self, row_id: String, job: &CiJob) -> Stateful<Div> {
        let color = match job.status {
            CiRunStatus::Failed => InterfaceColorKey::Text,
            _ => InterfaceColorKey::TextSecondary,
        };
        let opacity = job.id.as_ref().map_or(DISABLED_OPACITY, |_| 1.0);
        let indent = PAGE_SIDE_INSET + job_indent(self.slots.look.metrics);
        let row = self
            .row(row_id, job.status, opacity)
            .role(Role::Button)
            .aria_label(spoken(&job.name, job.status))
            .pl(px(indent))
            .child(
                name_text(&job.name)
                    .flex_initial()
                    .text_ellipsis_middle()
                    .font_family(MONOSPACED_FAMILY)
                    .sized_text(self.slots.look.metrics.caption())
                    .text_color(self.slots.look.color(color).opacity(opacity)),
            )
            .child(spacer(0.0));
        let Some(id) = job.id.clone() else {
            return row.with_tooltip(job.name.clone()).reads_as_disabled();
        };
        let worktree = self.worktree.id().clone();
        row.with_tooltip(t!("action-open-job", job = job.name.as_str()))
            .reached_by_tab_alone(GLYPH_BUTTON_CORNER_RADIUS)
            .on_click(move |_, _, cx| services::open_ci_job(&worktree, id.clone(), cx))
    }

    fn row(&self, id: String, status: CiRunStatus, glyph_opacity: f32) -> Stateful<Div> {
        let side = self.slots.look.metrics.service_page_row_glyph_size();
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
            .h(px(self.slots.look.metrics.pane_row_height()))
            .child(ci_run_glyph_dimmed(
                status,
                InterfaceSection::FilesPanel,
                self.slots.look.theme,
                side,
                glyph_opacity,
            ))
    }
}

/// `beside_slot` with the page's inset past the slot, which a row with none has within it.
pub(super) fn inset_beside_slot(row: Stateful<Div>, slot: Option<Div>) -> Div {
    let has_slot = slot.is_some();
    let row = row.when(has_slot, |row| row.pr(px(ROW_GLYPH_GAP)));
    beside_slot(row, slot)
        .when(has_slot, |beside| beside.pr(px(PAGE_SIDE_INSET)))
        .flex_none()
        .items_center()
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

/// How far a CI job sits inside its workflow's name.
fn job_indent(metrics: Metrics) -> f32 {
    metrics.badge() + 8.0
}
