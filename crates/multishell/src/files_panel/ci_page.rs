//! The CI page: the newest run's card over its workflows and jobs, then the runs
//! before it, or why there is none. See docs/design/services/marks-and-pages.md.

use std::time::{Duration, SystemTime};

use gpui::{
    AnyElement, Context, Div, FontWeight, Point, ScrollHandle, SharedString, Task, Window, div,
    prelude::*, px,
};
use multishell_core::model::settings::ServiceIntegration;
use multishell_core::model::worktree::{Worktree, short_commit};
use multishell_services::CiRun;
use multishell_ui::appearance::MONOSPACED_FAMILY;
use multishell_ui::components::empty_page::empty_page;
use multishell_ui::components::screen_reader::{ScreenReaderText, read_text};
use multishell_ui::icons::Icon;
use multishell_ui::metrics::Metrics;
use multishell_ui::periodic_redraw::redraw_every;
use multishell_ui::sized_text::SizedText;
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};

use super::FilesPanel;
use super::ci_workflow_rows::{WorkflowDrawing, beside_slot};
use super::handoff_slot::HandoffSlots;
use super::service_page::{
    CARD_LINE_GAP, PAGE_GLYPH_GAP, PageLook, corner_link, link_clearance, page_card, page_list,
    page_note, page_over_foot, shown_worktree,
};
use crate::handoff::choices::SendableItem;
use crate::handoff::worktree_choices::{choices_of, to_send_text};
use crate::screenshot::draws_as_front_window;
use crate::services::{self, CiPage, ci_run_glyph};
use crate::words::t;

const SCROLL_BAR: &str = "ci-scroll-bar";
const LATEST_RUN: &str = "ci-latest-run";
const LATEST_RUN_BOX: &str = "ci-latest-run-box";
const RUN_LINK: &str = "ci-run-link";
const HISTORY_NOTE: &str = "ci-history-note";
const COMMIT_GAP: f32 = 6.0;
/// Often enough that a run's "Started 4 minutes ago" is never a minute out.
const AGE_TICK_INTERVAL: Duration = Duration::from_secs(30);

/// Kept while the page shows, and begun anew each time it opens.
#[derive(Default)]
pub(super) struct CiPageState {
    scroll: ScrollHandle,
    is_latest_run_collapsed: bool,
    pub(super) shows_earlier_runs: bool,
    age_ticks: Option<Task<()>>,
}

impl CiPageState {
    pub(super) fn follow(&mut self, is_shown: bool, cx: &mut Context<FilesPanel>) {
        if !is_shown {
            *self = CiPageState::default();
            services::close_ci_runs(cx);
        } else if self.age_ticks.is_none() {
            self.age_ticks = Some(redraw_every(AGE_TICK_INTERVAL, cx));
        }
    }

    pub(super) fn begin_another_worktree(&self, cx: &mut Context<FilesPanel>) {
        self.scroll.set_offset(Point::default());
        services::close_ci_runs(cx);
    }
}

pub(super) fn ci_page(
    panel: &FilesPanel,
    theme: &Theme,
    metrics: Metrics,
    window: &mut Window,
    cx: &mut Context<FilesPanel>,
) -> AnyElement {
    let Some(worktree) = shown_worktree(panel, cx) else {
        return div().flex_1().into_any_element();
    };
    let (id, width) = (worktree.id(), panel.width);
    let foot = panel.ci_foot.clone();
    foot.update(cx, |foot, _| foot.place(id, width));
    let page = services::ci_page(&worktree, cx);
    if let Some((title, detail)) = page.empty_words() {
        let section = InterfaceSection::FilesPanel;
        return empty_page(Icon::RunPassed, title, detail, section, theme, metrics)
            .into_any_element();
    }
    let CiPage::Run(run) = page else {
        return div().flex_1().into_any_element();
    };
    let look = PageLook { theme, metrics };
    let drawing = WorkflowDrawing {
        worktree: &worktree,
        slots: HandoffSlots {
            worktree: id,
            choices: choices_of(id, cx),
            look,
            is_window_active: draws_as_front_window(window),
        },
        look,
    };
    let run = run.clone();
    let failures = services::ci_failures(&run, &worktree, cx);
    let items: Vec<SendableItem> = failures.iter().map(|it| it.item.clone()).collect();
    let is_expanded = !panel.ci_page.is_latest_run_collapsed;
    // Send carries a collapsed run's checked items unseen.
    let to_send = match is_expanded {
        true => None,
        false => to_send_text(&drawing.slots.choices, &items),
    };
    let header = drawing.section_header(
        LATEST_RUN,
        t!("panel-latest-run"),
        to_send,
        is_expanded,
        |panel, _| {
            let is_collapsed = &mut panel.ci_page.is_latest_run_collapsed;
            *is_collapsed = !*is_collapsed;
        },
        cx,
    );
    let send_all = t!("handoff-send-all-failures");
    let list_box = drawing.slots.of_list((LATEST_RUN_BOX, 0), items, send_all);
    let header = beside_slot(header, list_box);
    let card = page_card(summary(&run, &worktree, theme, metrics, cx), theme);
    let rows = is_expanded.then(|| drawing.run_rows(&run, &failures, window, cx));
    let earlier = drawing.earlier_runs(panel.ci_page.shows_earlier_runs, window, cx);
    let problem = services::run_history_problem(&worktree, cx);
    let note = problem.map(|it| page_note(HISTORY_NOTE.to_owned(), it, theme, metrics));
    let list = page_list("ci-page", &panel.ci_page.scroll)
        .child(card)
        .child(header)
        .children(rows)
        .children(earlier)
        .children(note);
    let scrolled = &panel.ci_page.scroll;
    page_over_foot(list, scrolled, SCROLL_BAR, foot, theme, window, cx)
}

/// The outcome, the commit it ran and when, under the link to the branch's runs.
fn summary(
    run: &CiRun,
    worktree: &Worktree,
    theme: &Theme,
    metrics: Metrics,
    cx: &Context<FilesPanel>,
) -> Div {
    let color = |key| theme.interface_color(key, InterfaceSection::Header);
    let side = metrics.service_glyph_size();
    let text_indent = side + PAGE_GLYPH_GAP;
    let local_tip = services::of_worktree(worktree, cx).and_then(|it| it.local_tip.as_deref());
    let started = services::run_start_text(run, local_tip, SystemTime::now());
    let commit = short_commit(&run.commit).to_owned();
    let spoken_commit = match &run.subject {
        Some(subject) => format!("{commit}, {subject}"),
        None => commit.clone(),
    };
    let id = worktree.id().clone();
    let help = t!(
        "action-open-on",
        service = services::service_name(ServiceIntegration::CircleCi)
    );
    div()
        .relative()
        .flex()
        .flex_col()
        .gap(px(CARD_LINE_GAP))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(PAGE_GLYPH_GAP))
                .pr(px(link_clearance(metrics)))
                .child(ci_run_glyph(
                    run.status,
                    InterfaceSection::Header,
                    theme,
                    side,
                ))
                .child(
                    read_text("ci-run-status", services::ci_status_text(run.status))
                        .flex_1()
                        .min_w_0()
                        .sized_text(metrics.secondary())
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(color(InterfaceColorKey::Text)),
                ),
        )
        .child(
            div()
                .id("ci-run-commit")
                .reads_as(spoken_commit)
                .flex()
                .flex_row()
                .items_center()
                .gap(px(COMMIT_GAP))
                .pl(px(text_indent))
                .whitespace_nowrap()
                .sized_text(metrics.caption())
                .text_color(color(InterfaceColorKey::TextSecondary))
                .child(
                    div()
                        .flex_none()
                        .font_family(MONOSPACED_FAMILY)
                        .child(SharedString::from(commit)),
                )
                .children(run.subject.clone().map(|subject| {
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(SharedString::from(subject))
                })),
        )
        .children((!started.is_empty()).then(|| {
            read_text("ci-run-start", started)
                .pl(px(text_indent))
                .sized_text(metrics.caption())
                .text_color(color(InterfaceColorKey::TextTertiary))
        }))
        .child(corner_link(RUN_LINK, help, theme, metrics, move |_, cx| {
            services::open_ci_run(&id, cx);
        }))
}

#[cfg(test)]
mod tests {
    use multishell_core::model::project::ProjectId;
    use multishell_core::model::worktree::WorktreeId;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, UNIX_EPOCH};

    use gpui::{Modifiers, VisualTestContext};
    use multishell_core::shared::files_panel::FilesPanelMode;
    use multishell_git::BranchUpstream;
    use multishell_platform::composited_glyphs_for_test;
    use multishell_services::{
        BranchServices, CiFailureExcerpt, CiFailureReport, CiJob, CiPageReading, CiRunDetails,
        CiRunHistory, CiRunStatus, ProjectServices, ServiceReadFailure, ServiceWebPage,
    };
    use multishell_ui::nodes_for_test::SpokenNodes;

    use super::super::tests::{FEATURE, PanelWindow, REPOSITORY, panel_window};
    use super::super::{PanelPage, saved_page, set_page};
    use super::*;
    use crate::clicks_for_test::click;
    use crate::hosts::Hosts;
    use crate::services::{
        asked_pages_for_test, hear, hear_branch_for_test, hear_ci_page, samples,
    };
    use crate::workspace_state::{change, saved_workspace};

    /// `feat` in view with the panel on its CI page.
    fn page_of(run: Option<CiRun>) -> (PanelWindow, VisualTestContext) {
        let panel = panel_window();
        let services = BranchServices {
            upstream: Some(BranchUpstream {
                remote: "origin".to_owned(),
                branch: "feat-pushed".to_owned(),
                tip: None,
            }),
            local_tip: Some("abc1234def".to_owned()),
            ci_run: run,
            ..BranchServices::default()
        };
        panel.cx.update(|cx| {
            let mut worktrees = saved_workspace(cx).unwrap().worktrees.clone();
            let feature = worktrees
                .iter_mut()
                .find(|it| it.folder() == Path::new(FEATURE));
            let feature = feature.unwrap();
            feature.branch = Some("feat".to_owned());
            hear_branch_for_test(feature, services, cx);
            change(cx, |store| {
                store.replace_worktrees(
                    worktrees,
                    &ProjectId::new(REPOSITORY),
                    &Default::default(),
                );
                store.select_worktree(Some(&WorktreeId::new(FEATURE)));
                store.set_files_panel_mode(FilesPanelMode::CiRuns);
            });
        });
        let visual = VisualTestContext::from_window(panel.window.into(), &panel.cx);
        visual.run_until_parked();
        (panel, visual)
    }

    fn failed_run() -> CiRun {
        samples::ci_run("abc1234", CiRunStatus::Failed)
    }

    fn hear_details(details: CiRunDetails, panel: &PanelWindow, visual: &VisualTestContext) {
        let reading = CiPageReading {
            details: vec![details],
            ..CiPageReading::default()
        };
        hear_reading(reading, panel, visual);
    }

    fn hear_reading(reading: CiPageReading, panel: &PanelWindow, visual: &VisualTestContext) {
        panel.cx.update(|cx| {
            hear_ci_page(WorktreeId::new(FEATURE), reading, cx);
            cx.refresh_windows();
        });
        visual.run_until_parked();
    }

    #[test]
    fn its_tab_and_page_go_with_the_services_tool_and_the_saved_page_stays() {
        let (panel, mut visual) = page_of(Some(failed_run()));
        let has_tab =
            |cx: &mut VisualTestContext| SpokenNodes::of(cx).labels("Tab").contains(&"CI");
        assert!(has_tab(&mut visual));
        assert_eq!(panel.cx.update(|cx| saved_page(cx)), PanelPage::CiRuns);

        panel.cx.update(|cx| {
            hear(ProjectId::new(REPOSITORY), ProjectServices::default(), cx);
        });

        assert!(!has_tab(&mut visual));
        panel.cx.update(|cx| {
            assert_eq!(saved_page(cx), PanelPage::Files);
            let saved = saved_workspace(cx).unwrap().files_panel_mode;
            assert_eq!(saved, FilesPanelMode::CiRuns);
        });
    }

    #[test]
    fn the_card_is_read_out_and_its_link_opens_the_pushed_branchs_runs() {
        let four_minutes_ago = SystemTime::now() - Duration::from_secs(4 * 60);
        let created_at = four_minutes_ago.duration_since(UNIX_EPOCH).unwrap();
        let run = CiRun {
            subject: Some("Guard the read".to_owned()),
            created_at: Some(created_at.as_secs()),
            ..failed_run()
        };
        let (panel, mut visual) = page_of(Some(run));
        panel.cx.update(Hosts::start_for_test);

        let spoken = SpokenNodes::of(&mut visual);
        for text in [
            "CircleCI failed",
            "abc1234, Guard the read",
            "Started 4 minutes ago \u{b7} the local tip",
        ] {
            assert!(spoken.values("Label").contains(&text), "{text}");
        }
        assert_eq!(spoken.labelled("Open on CircleCI").len(), 1);
        click(RUN_LINK, &mut visual);

        let page = ServiceWebPage::CiRun {
            branch: "feat-pushed".to_owned(),
        };
        assert_eq!(
            panel.cx.update(|cx| asked_pages_for_test(cx)),
            [(PathBuf::from(FEATURE), page)]
        );
    }

    #[test]
    fn a_running_job_the_service_gave_no_id_turns_as_dimmed_as_its_row() {
        let (panel, visual) = page_of(Some(failed_run()));
        let unopenable = CiJob {
            id: None,
            ..samples::ci_job("queued", CiRunStatus::Running)
        };
        hear_details(samples::ci_run_details(vec![unopenable]), &panel, &visual);
        visual.executor().advance_clock(Duration::from_millis(250));
        visual.run_until_parked();

        let glyphs = panel.cx.update(|cx| composited_glyphs_for_test(cx));
        let opacities: Vec<f32> = glyphs.iter().map(|it| it.color.a).collect();
        assert_eq!(opacities, [0.5]);
    }

    #[test]
    fn each_job_opens_its_page_but_one_the_service_gave_no_id() {
        let (panel, mut visual) = page_of(Some(failed_run()));
        panel.cx.update(Hosts::start_for_test);
        let unopenable = CiJob {
            id: None,
            ..samples::ci_job("approve", CiRunStatus::OnHold)
        };
        let jobs = vec![samples::ci_job("test", CiRunStatus::Failed), unopenable];
        hear_details(samples::ci_run_details(jobs), &panel, &visual);

        let spoken = SpokenNodes::of(&mut visual);
        assert!(spoken.values("Label").contains(&"ci, failed"));
        let buttons = spoken.labels("Button");
        assert!(buttons.contains(&"test, failed"), "{buttons:?}");
        assert!(
            buttons.iter().any(|it| it.starts_with("approve, ")),
            "{buttons:?}"
        );
        click("ci-job r1 0 0", &mut visual);
        click("ci-job r1 0 1", &mut visual);

        let page = ServiceWebPage::CiJob {
            id: "test-id".to_owned(),
        };
        assert_eq!(
            panel.cx.update(|cx| asked_pages_for_test(cx)),
            [(PathBuf::from(FEATURE), page)]
        );
    }

    #[test]
    fn the_latest_runs_title_collapses_its_workflows_until_the_page_is_opened_again() {
        let (panel, mut visual) = page_of(Some(failed_run()));
        let mut details =
            samples::ci_run_details(vec![samples::ci_job("test", CiRunStatus::Failed)]);
        details.workflows.failure = Some(ServiceReadFailure::TimedOut);
        hear_details(details, &panel, &visual);
        let shown = |cx: &mut VisualTestContext| {
            ["ci-workflow r1 0", "ci-job r1 0 0", "ci-run-note r1 0"]
                .map(|it| cx.debug_bounds(it).is_some())
        };
        assert_eq!(shown(&mut visual), [true; 3]);

        click(LATEST_RUN, &mut visual);
        assert_eq!(shown(&mut visual), [false; 3]);

        for page in [PanelPage::Files, PanelPage::CiRuns] {
            panel.cx.update(|cx| set_page(page, cx));
            visual.run_until_parked();
        }
        assert_eq!(shown(&mut visual), [true; 3]);
    }

    fn excerpt(job: Option<&str>, text: &str, cut_lines: usize) -> CiFailureExcerpt {
        CiFailureExcerpt {
            workflow: None,
            job: job.map(str::to_owned),
            text: text.to_owned(),
            cut_lines,
        }
    }

    /// Of a run that has ended, with `lint` failed and `test` passed.
    fn page_reporting(
        excerpts: Vec<CiFailureExcerpt>,
        is_cut_short: bool,
    ) -> (PanelWindow, VisualTestContext) {
        let ended = CiRun {
            is_finished: true,
            ..failed_run()
        };
        let (panel, visual) = page_of(Some(ended));
        let jobs = vec![
            samples::ci_job("lint", CiRunStatus::Failed),
            samples::ci_job("test", CiRunStatus::Passed),
        ];
        let details = CiRunDetails {
            report: Ok(CiFailureReport {
                excerpts,
                is_cut_short,
            })
            .into(),
            ..samples::ci_run_details(jobs)
        };
        hear_details(details, &panel, &visual);
        (panel, visual)
    }

    #[test]
    fn a_failed_jobs_text_is_under_it_and_text_naming_no_job_is_run_output_until_collapsed() {
        let excerpts = vec![
            excerpt(Some("lint"), "unused import", 0),
            excerpt(None, "config error", 0),
        ];
        let (_panel, mut visual) = page_reporting(excerpts, false);
        let tops = |cx: &mut VisualTestContext| {
            [
                "ci-job r1 0 0",
                "ci-job-text r1 0 0",
                "ci-job r1 0 1",
                "ci-run-output r1",
                "ci-run-output-text r1 0",
            ]
            .map(|it| cx.debug_bounds(it).map(|bounds| bounds.top()))
        };

        let drawn = tops(&mut visual);
        assert!(drawn.iter().all(Option::is_some), "{drawn:?}");
        assert!(drawn.is_sorted(), "{drawn:?}");
        assert!(visual.debug_bounds("ci-job-text r1 0 1").is_none());
        let spoken = SpokenNodes::of(&mut visual);
        for text in ["unused import", "Run output", "config error"] {
            assert!(spoken.values("Label").contains(&text), "{text}");
        }

        click(LATEST_RUN, &mut visual);
        assert_eq!(tops(&mut visual), [None; 5]);
    }

    #[test]
    fn a_failed_jobs_text_is_selected_and_copied_and_never_edited() {
        use multishell_ui::components::text_field;
        let said = "error: linker failed\n  exit 1";
        let (panel, mut visual) = page_reporting(vec![excerpt(Some("lint"), said, 0)], false);
        panel.cx.update(|cx| {
            multishell_ui::key_binding::bind_keys_in(
                text_field::KEY_CONTEXT,
                text_field::shortcuts(),
                cx,
            );
        });
        let copied = |visual: &mut VisualTestContext| {
            visual.simulate_keystrokes("secondary-c");
            visual.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()))
        };
        let text = visual.debug_bounds("ci-job-text r1 0 0").unwrap();
        let (left, none) = (gpui::MouseButton::Left, Modifiers::none());
        let inset = gpui::point(px(1.0), px(1.0));

        visual.simulate_mouse_down(text.origin + inset, left, none);
        visual.simulate_mouse_move(text.bottom_right() - inset, left, none);
        visual.simulate_mouse_up(text.bottom_right() - inset, left, none);
        let dragged_over = copied(&mut visual);
        visual.simulate_keystrokes("secondary-x backspace secondary-v secondary-a");

        assert_eq!(dragged_over.as_deref(), Some(said));
        assert_eq!(copied(&mut visual).as_deref(), Some(said));
    }

    #[test]
    fn text_and_jobs_left_out_of_a_long_report_are_said() {
        let excerpts = vec![
            excerpt(Some("lint"), "end of lint", 12),
            excerpt(None, "end of config", 1),
        ];
        let (_panel, mut visual) = page_reporting(excerpts, true);

        let spoken = SpokenNodes::of(&mut visual);
        for text in [
            "12 earlier lines are not shown.",
            "1 earlier line is not shown.",
            "The report is long, so some of it is not shown.",
        ] {
            assert!(spoken.values("Label").contains(&text), "{text}");
        }
    }

    /// `r1` on the card over `r0` and `r-1`, each run's details read.
    fn page_listing_earlier_runs() -> (PanelWindow, VisualTestContext) {
        let (panel, visual) = page_of(Some(failed_run()));
        hear_reading(reading_listing(&["r1", "r0", "r-1"]), &panel, &visual);
        (panel, visual)
    }

    fn reading_listing(runs: &[&str]) -> CiPageReading {
        let run = |id: &&str| CiRun {
            id: (*id).to_owned(),
            is_finished: true,
            subject: Some(format!("Change {id}")),
            ..failed_run()
        };
        let details = |id: &&str| CiRunDetails {
            run: (*id).to_owned(),
            report: Ok(CiFailureReport {
                excerpts: vec![excerpt(Some("lint"), &format!("broke {id}"), 0)],
                is_cut_short: false,
            })
            .into(),
            ..samples::ci_run_details(vec![samples::ci_job("lint", CiRunStatus::Failed)])
        };
        CiPageReading {
            history: Some(CiRunHistory {
                branch: "feat-pushed".to_owned(),
                runs: Ok(runs.iter().map(run).collect()).into(),
                asked_for_run: Some("r1".to_owned()),
            }),
            details: runs.iter().map(details).collect(),
        }
    }

    fn is_drawn(selector: &'static str, cx: &mut VisualTestContext) -> bool {
        cx.debug_bounds(selector).is_some()
    }

    #[test]
    fn earlier_runs_are_counted_under_a_title_closed_at_first_and_open_to_their_workflows() {
        let (panel, mut visual) = page_listing_earlier_runs();
        assert!(!is_drawn("ci-earlier-run r0", &mut visual));
        let spoken = SpokenNodes::of(&mut visual);
        assert!(spoken.labels("Button").contains(&"Earlier runs \u{b7} 2"));

        click("ci-earlier-runs", &mut visual);
        let tops = ["ci-earlier-run r0", "ci-earlier-run r-1"]
            .map(|it| visual.debug_bounds(it).unwrap().top());
        assert!(tops.is_sorted());
        assert!(!is_drawn("ci-earlier-run r1", &mut visual));
        let (headline_line, start_line) = (14.0, 11.0);
        let row = visual.debug_bounds("ci-earlier-run r0").unwrap();
        assert_eq!(row.size.height, px(12.0 + headline_line + 2.0 + start_line));
        assert!(!is_drawn("ci-workflow r0 0", &mut visual));

        click("ci-earlier-run r0", &mut visual);
        assert!(is_drawn("ci-workflow r0 0", &mut visual));
        assert!(is_drawn("ci-job-text r0 0 0", &mut visual));
        assert!(!is_drawn("ci-workflow r-1 0", &mut visual));
        let boxes = SpokenNodes::of(&mut visual).labelled("Send lint").len();
        assert_eq!(boxes, 1, "the latest run's alone");
        let opened = panel.cx.update(|cx| services::opened_ci_runs(cx));
        assert_eq!(opened, ["r0"]);
    }

    #[test]
    fn an_earlier_runs_row_is_read_out_by_its_subject_whether_it_ran_the_tip_and_its_status() {
        let (_panel, mut visual) = page_listing_earlier_runs();
        click("ci-earlier-runs", &mut visual);

        let spoken = SpokenNodes::of(&mut visual);
        let row = spoken.labelled("Change r0, the local tip")[0];
        assert_eq!(
            (row.role.as_str(), row.value.as_str()),
            ("Button", "failed")
        );
    }

    #[test]
    fn a_run_stays_open_as_a_newer_one_comes_and_goes_with_the_list_or_the_page() {
        let (panel, mut visual) = page_listing_earlier_runs();
        let opens_r0 = |visual: &mut VisualTestContext| {
            click("ci-earlier-runs", visual);
            click("ci-earlier-run r0", visual);
            assert!(is_drawn("ci-workflow r0 0", visual));
        };
        opens_r0(&mut visual);

        hear_reading(reading_listing(&["r2", "r1", "r0"]), &panel, &visual);
        assert!(is_drawn("ci-workflow r0 0", &mut visual));
        assert!(!is_drawn("ci-workflow r1 0", &mut visual));

        click("ci-earlier-runs", &mut visual);
        click("ci-earlier-runs", &mut visual);
        assert!(!is_drawn("ci-workflow r0 0", &mut visual));

        click("ci-earlier-run r0", &mut visual);
        for page in [PanelPage::Files, PanelPage::CiRuns] {
            panel.cx.update(|cx| set_page(page, cx));
            visual.run_until_parked();
        }
        assert!(!is_drawn("ci-earlier-run r0", &mut visual));
        opens_r0(&mut visual);
    }

    #[test]
    fn a_run_opened_is_closed_once_another_worktree_is_in_view() {
        let (panel, mut visual) = page_listing_earlier_runs();
        click("ci-earlier-runs", &mut visual);
        click("ci-earlier-run r0", &mut visual);

        for worktree in [REPOSITORY, FEATURE] {
            panel.cx.update(|cx| {
                change(cx, |store| {
                    store.select_worktree(Some(&WorktreeId::new(worktree)))
                });
            });
            visual.run_until_parked();
        }

        assert!(is_drawn("ci-earlier-run r0", &mut visual));
        assert!(!is_drawn("ci-workflow r0 0", &mut visual));
    }

    #[test]
    fn a_failed_list_says_why_under_the_runs_and_a_failed_run_under_its_own() {
        let (panel, mut visual) = page_listing_earlier_runs();
        let mut reading = reading_listing(&["r1", "r0"]);
        reading.details[1].workflows.failure = Some(ServiceReadFailure::TimedOut);
        if let Some(history) = &mut reading.history {
            history.runs.failure = Some(ServiceReadFailure::LoggedOut);
        }
        hear_reading(reading, &panel, &visual);
        click("ci-earlier-runs", &mut visual);
        click("ci-earlier-run r0", &mut visual);

        let tops = ["ci-workflow r0 0", "ci-run-note r0 0", HISTORY_NOTE]
            .map(|it| visual.debug_bounds(it).unwrap().top());
        assert!(tops.is_sorted());
        assert!(!is_drawn("ci-run-note r1 0", &mut visual));
        let spoken = SpokenNodes::of(&mut visual);
        for text in ["It did not answer in time.", "CircleCI is not logged in"] {
            assert!(spoken.values("Label").contains(&text), "{text}");
        }
    }

    #[test]
    fn a_branch_whose_only_run_is_on_the_card_has_no_earlier_runs() {
        let (panel, mut visual) = page_of(Some(failed_run()));
        hear_reading(reading_listing(&["r1"]), &panel, &visual);

        assert!(is_drawn(LATEST_RUN, &mut visual));
        assert!(!is_drawn("ci-earlier-runs", &mut visual));
    }

    #[test]
    fn a_branch_with_no_run_says_so_in_the_cards_place() {
        let (_panel, mut visual) = page_of(None);

        let spoken = SpokenNodes::of(&mut visual);
        assert!(spoken.values("Label").contains(&"No runs of this branch"));
        assert!(visual.debug_bounds(LATEST_RUN).is_none());
    }
}
