//! A run's workflows and their jobs on the CI page, each job a button to its
//! page, under a title that collapses them. See
//! Docs/design/services/marks-and-pages.md.

use gpui::{Context, Div, FontWeight, Hsla, Role, SharedString, Stateful, div, prelude::*, px};
use multishell_core::model::worktree::Worktree;
use multishell_daemon::{CiJob, CiRunStatus, CiWorkflow};

use super::FilesPanel;
use super::service_page::PAGE_SIDE_INSET;
use crate::components::disclosure_chevron::{chevron_turn, disclosure_chevron};
use crate::components::screen_reader::{DisabledControl, ScreenReaderText};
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

    pub(super) fn rows(&self, workflows: &[CiWorkflow]) -> Div {
        let mut rows = div().flex_none().flex().flex_col();
        for (index, workflow) in workflows.iter().enumerate() {
            let jobs = workflow.jobs.iter().enumerate();
            rows = rows
                .child(self.workflow_row(index, workflow))
                .children(jobs.map(|(job_index, job)| self.job_row(index, job_index, job)));
        }
        rows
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
