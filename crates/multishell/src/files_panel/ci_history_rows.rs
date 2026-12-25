//! The branch's earlier runs on the CI page, under a title that counts them,
//! each opening on its workflows. See docs/design/services/marks-and-pages.md.

use std::time::SystemTime;

use gpui::{Context, Div, Role, SharedString, Stateful, Window, div, prelude::*, px};
use multishell_services::CiRun;
use multishell_ui::components::disclosure_chevron::disclosure_chevron;
use multishell_ui::components::keyboard_control::KeyboardControl;
use multishell_ui::components::spacer::spacer;
use multishell_ui::metrics::{GLYPH_BUTTON_CORNER_RADIUS, text_line_height};
use multishell_ui::sized_text::SizedText;
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection};

use super::FilesPanel;
use super::ci_workflow_rows::WorkflowDrawing;
use super::service_page::{PAGE_SIDE_INSET, page_mark_size};
use crate::services::{self, ci_run_glyph, spoken_ci_status};
use crate::words::t;

const EARLIER_RUNS: &str = "ci-earlier-runs";
const COLUMN_GAP: f32 = 8.0;
const LINE_GAP: f32 = 2.0;
const ROW_VERTICAL_PADDING: f32 = 6.0;

impl WorkflowDrawing<'_> {
    /// `None` where the page's own run is the only one.
    pub(super) fn earlier_runs(
        &self,
        is_expanded: bool,
        window: &mut Window,
        cx: &mut Context<FilesPanel>,
    ) -> Option<Div> {
        let runs: Vec<CiRun> = services::earlier_ci_runs(self.worktree, cx)
            .into_iter()
            .cloned()
            .collect();
        if runs.is_empty() {
            return None;
        }
        let header = self.section_header(
            EARLIER_RUNS,
            t!("panel-earlier-runs", count = runs.len()),
            None,
            is_expanded,
            |panel, cx| {
                let shows = &mut panel.ci_page.shows_earlier_runs;
                *shows = !*shows;
                services::close_ci_runs(cx);
            },
            cx,
        );
        let mut section = div().flex_none().flex().flex_col().child(header);
        if !is_expanded {
            return Some(section);
        }
        for run in &runs {
            let is_opened = services::is_ci_run_opened(&run.id, cx);
            section = section
                .child(self.earlier_run_row(run, is_opened, cx))
                .children(is_opened.then(|| self.run_rows(run, &[], window, cx)));
        }
        Some(section)
    }

    fn earlier_run_row(
        &self,
        run: &CiRun,
        is_opened: bool,
        cx: &Context<FilesPanel>,
    ) -> Stateful<Div> {
        let metrics = self.look.metrics;
        let faint = self.look.color(InterfaceColorKey::TextTertiary);
        let local_tip = services::of_worktree(self.worktree, cx);
        let local_tip = local_tip.and_then(|it| it.local_tip.as_deref());
        let headline = services::run_headline(run);
        let started = services::run_start_text(run, local_tip, SystemTime::now());
        let spoken = match started.is_empty() {
            true => headline.clone(),
            false => format!("{headline}, {started}"),
        };
        let beside_headline = || {
            div()
                .flex_none()
                .flex()
                .items_center()
                .h(px(text_line_height(metrics.caption())))
        };
        let glyph = ci_run_glyph(
            run.status,
            InterfaceSection::FilesPanel,
            self.look.theme,
            metrics.service_page_row_glyph_size(),
        );
        let chevron = disclosure_chevron(is_opened, page_mark_size(metrics), faint);
        let id = SharedString::from(format!("ci-earlier-run {}", run.id));
        let (run, status) = (run.id.clone(), run.status);
        div()
            .id(id.clone())
            .debug_selector(move || id.to_string())
            .role(Role::Button)
            .aria_label(spoken)
            .aria_value(spoken_ci_status(status))
            .aria_expanded(is_opened)
            .flex_none()
            .flex()
            .flex_row()
            .items_start()
            .gap(px(COLUMN_GAP))
            .px(px(PAGE_SIDE_INSET))
            .py(px(ROW_VERTICAL_PADDING))
            .child(beside_headline().child(glyph))
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(LINE_GAP))
                    .child(
                        one_line(headline)
                            .sized_text(metrics.caption())
                            .text_color(self.look.color(InterfaceColorKey::Text)),
                    )
                    .children((!started.is_empty()).then(|| {
                        one_line(started)
                            .sized_text(metrics.small())
                            .text_color(faint)
                    })),
            )
            .child(spacer(0.0))
            .child(beside_headline().child(chevron))
            .reached_by_tab_alone(GLYPH_BUTTON_CORNER_RADIUS)
            .on_click(cx.listener(move |_, _, _, cx| {
                services::toggle_opened_ci_run(&run, cx);
                cx.notify();
            }))
    }
}

fn one_line(text: String) -> Div {
    div()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .child(SharedString::from(text))
}
