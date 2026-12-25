//! The width a double click on the sidebar's edge gives it: every row it
//! lists whole, on screen or not. See docs/design/files/panel.md.

use gpui::{App, Window};
use multishell_core::model::worktree::Worktree;
use multishell_ui::appearance::Appearance;
use multishell_ui::metrics::{Metrics, SIDEBAR_LIST_SIDE_INSET};
use multishell_ui::text_width::{TextFace, TextWidth, line_width_in};
use multishell_ui::theme::Theme;

use super::agents_row::agents_row_width;
use super::hidden_section_row::hidden_section_row_width;
use super::listing::ListingEntry;
use super::pane_row::pane_row_width;
use super::project_row::{host_label, project_row_width};
use super::worktree_row::{
    RowActivity, RowGitState, badges_width, row_activities, worktree_row_width,
};
use super::{Sidebar, row_git_state, stage_text};
use crate::git_state::{merge_state_of, row_badge_fit};
use crate::hosts::Hosts;
use crate::services::{ServiceMarks, marks_of};
use crate::workspace::uncovered_selected_worktree;
use crate::workspace_state::saved_workspace;
use crate::worktrees;

/// How a row is measured.
#[derive(Clone, Copy)]
struct Measure<'a> {
    theme: &'a Theme,
    metrics: Metrics,
    width_of: TextWidth<'a>,
}

impl Sidebar {
    pub(crate) fn fitted_width(&self, window: &Window, cx: &App) -> f32 {
        let appearance = cx.global::<Appearance>();
        let line_width = line_width_in(window, appearance.ui_font_family.clone());
        // GPUI lays a text out in its width rounded up.
        let width_of = |text: &str, face: TextFace, size: f32| line_width(text, face, size).ceil();
        let measure = Measure {
            theme: appearance.theme,
            metrics: appearance.metrics,
            width_of: &width_of,
        };
        let agents = agents_row_width(
            &self.board_counts,
            measure.theme,
            measure.metrics,
            measure.width_of,
        );
        let entries = saved_workspace(cx)
            .map(|workspace| self.listing.entries(workspace))
            .unwrap_or_default();
        let widest = entries
            .iter()
            .map(|entry| self.widest_row_of(entry, measure, cx))
            .fold(agents, f32::max);
        widest + 2.0 * SIDEBAR_LIST_SIDE_INSET
    }

    fn widest_row_of(&self, entry: &ListingEntry<'_>, measure: Measure, cx: &App) -> f32 {
        let Measure {
            theme,
            metrics,
            width_of,
        } = measure;
        let project = entry.project;
        let host = project
            .host
            .as_deref()
            .map(|host| host_label(host, Hosts::state_of(host, cx).as_ref()));
        let mut widths = vec![project_row_width(
            &project.name(),
            host.as_deref(),
            metrics,
            width_of,
        )];
        if entry.is_expanded {
            let hidden = entry.shows_hidden_worktrees().then_some(&entry.hidden);
            let listed = entry.worktrees.iter().chain(hidden.into_iter().flatten());
            widths.extend(listed.map(|worktree| self.widest_of_worktree(worktree, measure, cx)));
        }
        if entry.shows_hidden_section_row() {
            let shows_dot = !entry.is_hidden_section_expanded
                && entry.hidden.iter().any(|worktree| {
                    let tabs = self.worktree_tabs.get(worktree.id());
                    tabs.is_some_and(|tabs| tabs.state.is_some())
                });
            let count = entry.hidden.len();
            widths.push(hidden_section_row_width(
                count, shows_dot, theme, metrics, width_of,
            ));
        }
        widths.into_iter().fold(0.0, f32::max)
    }

    /// The worktree's own row and, under the lit one, its panes'.
    fn widest_of_worktree(&self, worktree: &Worktree, measure: Measure, cx: &App) -> f32 {
        let Measure {
            theme,
            metrics,
            width_of,
        } = measure;
        let id = worktree.id();
        let tabs = self.worktree_tabs.get(id).copied().unwrap_or_default();
        let activities = row_activities(
            worktrees::stage_of(id, cx).map(stage_text),
            worktrees::base_update_step(id, cx),
            None,
            worktrees::auto_rename_state(id, cx),
        );
        let services = marks_of(worktree, cx);
        let merge_state = merge_state_of(worktree, cx);
        let badges = whole_badges_width(
            &row_git_state(worktree, services, merge_state.as_deref(), cx),
            services,
            tabs.terminal_count,
            &activities,
            measure,
        );
        let custom_name =
            saved_workspace(cx).and_then(|workspace| workspace.custom_worktree_names.get(id));
        let own = worktree_row_width(
            &worktree.name(),
            custom_name.map(String::as_str),
            badges,
            metrics,
            width_of,
        );
        let panes: &[_] = if uncovered_selected_worktree(cx) == Some(id) {
            &self.selected_rows
        } else {
            &[]
        };
        panes
            .iter()
            .map(|row| pane_row_width(row, theme, metrics, width_of))
            .fold(own, f32::max)
    }
}

fn whole_badges_width(
    git: &RowGitState,
    services: ServiceMarks,
    terminal_count: usize,
    activities: &[RowActivity],
    measure: Measure,
) -> f32 {
    let Measure {
        metrics, width_of, ..
    } = measure;
    let at_fit = |fit| {
        badges_width(
            git,
            services,
            terminal_count,
            activities,
            fit,
            metrics,
            width_of,
        )
    };
    row_badge_fit(f32::INFINITY, at_fit).1
}

#[cfg(test)]
mod tests {
    use multishell_core::model::project::ProjectId;
    use std::path::Path;

    use gpui::{
        AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Pixels, Render, Size,
        Styled, TestAppContext, VisualTestContext, div,
    };
    use multishell_core::shared::continuous_instant::ContinuousInstant;
    use multishell_core::shared::id::PaneId;
    use multishell_daemon::SessionState;
    use multishell_git::WorktreeStatus;
    use multishell_services::{BranchServices, CiRunStatus, PullRequest, PullRequestState};
    use multishell_ui::components::branch_name::branch_name_form;
    use multishell_ui::components::disclosure_chevron::CHEVRON_SELECTOR;
    use multishell_ui::picker_glyphs::FOLDER;

    use super::super::agents_row::agents_row;
    use super::super::hidden_section_row::hidden_section_row;
    use super::super::pane_row::pane_row;
    use super::super::project_row::ProjectRowSlot;
    use super::super::project_row::{
        HostLabel, ToggleFacts, project_row, project_row_look, toggle_area,
    };
    use super::super::worktree_row::{StageText, WorktreeRowLook, worktree_row};
    use super::*;
    use crate::agents::{BoardLane, sample_worker};
    use crate::services::{ServiceWords, samples, words_of};
    use crate::tabs::PaneRow;
    use crate::workspace::tests::{store_with_one_project, window_over};

    const ROOMY: f32 = 2000.0;

    struct RowView<R, M> {
        row: R,
        measured: M,
        measured_width: f32,
    }

    impl<R, M> Render for RowView<R, M>
    where
        R: Fn(Measure, &App) -> AnyElement + 'static,
        M: Fn(Measure) -> f32 + 'static,
    {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let appearance = cx.global::<Appearance>();
            let line_width = line_width_in(window, appearance.ui_font_family.clone());
            let width_of =
                |text: &str, face: TextFace, size: f32| line_width(text, face, size).ceil();
            let measure = Measure {
                theme: appearance.theme,
                metrics: appearance.metrics,
                width_of: &width_of,
            };
            self.measured_width = (self.measured)(measure);
            div()
                .flex()
                .font_family(appearance.ui_font_family.clone())
                .child(
                    div()
                        .flex_none()
                        .debug_selector(|| "measured-row".to_owned())
                        .child((self.row)(measure, cx)),
                )
        }
    }

    /// What GPUI gives the row with nothing holding it, and what it was measured at.
    fn laid_out_and_measured(
        row: impl Fn(Measure, &App) -> AnyElement + 'static,
        measured: impl Fn(Measure) -> f32 + 'static,
    ) -> (f32, f32) {
        let (width, measured, _) = laid_out_with_chevron(row, measured);
        (width, measured)
    }

    fn laid_out_with_chevron(
        row: impl Fn(Measure, &App) -> AnyElement + 'static,
        measured: impl Fn(Measure) -> f32 + 'static,
    ) -> (f32, f32, Option<Size<Pixels>>) {
        let (_folder, store) = store_with_one_project();
        let (mut cx, _) = window_over(store);
        let window = cx.add_window(|_, _| RowView {
            row,
            measured,
            measured_width: 0.0,
        });
        let mut visual = VisualTestContext::from_window(window.into(), &cx);
        visual.run_until_parked();
        let drawn = visual.debug_bounds("measured-row").unwrap();
        let measured = cx.read(|cx| window.read(cx).unwrap().measured_width);
        let chevron = visual.debug_bounds(CHEVRON_SELECTOR);
        let chevron = chevron.map(|bounds| bounds.size);
        (f32::from(drawn.size.width), measured, chevron)
    }

    fn service_look(
        worktree: &Worktree,
        has_pull_request: bool,
    ) -> (ServiceMarks, Option<ServiceWords>) {
        let services = BranchServices {
            pull_request: has_pull_request.then(|| PullRequest {
                auto_merges_when_ready: true,
                ..samples::pull_request(44, PullRequestState::Open)
            }),
            ci_run: Some(samples::ci_run("abc1234", CiRunStatus::Running)),
            ..BranchServices::default()
        };
        TestAppContext::single().update(|cx| {
            crate::services::hear_branch_for_test(worktree, services, cx);
            (marks_of(worktree, cx), words_of(worktree, cx))
        })
    }

    fn assert_measured_as_laid_out((laid_out, measured): (f32, f32)) {
        assert!(
            (laid_out - measured).abs() < 1.0,
            "laid out at {laid_out}, measured at {measured}"
        );
    }

    fn running() -> Vec<RowActivity> {
        row_activities(
            Some(StageText::Running("Removing".to_owned())),
            None,
            None,
            None,
        )
    }

    #[test]
    fn a_worktree_row_is_measured_as_it_is_laid_out_with_its_lock_counts_glyphs_and_activity() {
        let branch = "feature/a-long-branch";
        let counted = RowGitState {
            is_locked: true,
            shows_merged: true,
            stop: None,
            status: Some(WorktreeStatus {
                changed_files: 1,
                insertions: 120,
                deletions: 4,
                ..WorktreeStatus::default()
            }),
        };
        let stopped = RowGitState {
            stop: Some(worktrees::UpdateStop {
                method: multishell_git::UpdateMethod::Rebase,
                conflicts: 12,
            }),
            ..counted.clone()
        };
        let worktree = {
            let mut worktree =
                Worktree::new(Path::new("/w/feat"), ProjectId::new("/w"), "abc".to_owned());
            worktree.branch = Some("feat".to_owned());
            worktree
        };
        let (both, run_alone, neither) = (
            service_look(&worktree, true),
            service_look(&worktree, false),
            (ServiceMarks::default(), None),
        );
        for (git, custom_name, (services, service_words)) in [
            (&counted, None, &neither),
            (&counted, Some("A name the user gave it"), &both),
            (&counted, Some("Short"), &run_alone),
            (&stopped, None, &both),
        ] {
            let services = *services;
            let look = {
                let (git, service_words) = (git.clone(), service_words.clone());
                move || WorktreeRowLook {
                    name: branch_name_form(branch, ROOMY, &|_| 0.0),
                    custom_name: custom_name.map(str::to_owned),
                    name_field: None,
                    branch: branch.to_owned(),
                    kind: String::new(),
                    state: None,
                    activities: running(),
                    merged_tooltip: None,
                    spoken: String::new(),
                    spoken_hint: None,
                    spoken_value: None,
                    tab_count: 12,
                    is_selected: false,
                    git: git.clone(),
                    services,
                    service_words: service_words.clone(),
                    fit: row_badge_fit(ROOMY, |_| 0.0).0,
                }
            };
            let git = git.clone();
            assert_measured_as_laid_out(laid_out_and_measured(
                move |measure, _| {
                    let Measure { theme, metrics, .. } = measure;
                    let ignored = |_, _: &mut Window, _: &mut App| {};
                    worktree_row("row", look(), |_| {}, |_, _, _| {}, ignored, theme, metrics)
                        .into_any_element()
                },
                move |measure| {
                    let badges = whole_badges_width(&git, services, 12, &running(), measure);
                    let Measure {
                        metrics, width_of, ..
                    } = measure;
                    worktree_row_width(branch, custom_name, badges, metrics, width_of)
                },
            ));
        }
    }

    #[test]
    fn a_pane_row_is_measured_as_it_is_laid_out_with_its_number_workers_and_state() {
        let busy = PaneRow {
            pane: PaneId::new(),
            number: Some(2),
            pane_count: 3,
            title: "Request authentication".to_owned(),
            state: Some(SessionState::Running),
            is_focused: true,
            agent: Some("claude".to_owned()),
            is_action: false,
            since: Some(ContinuousInstant::now()),
            workers: vec![sample_worker("a"), sample_worker("b")],
        };
        let plain = PaneRow {
            number: None,
            state: None,
            is_focused: false,
            agent: None,
            since: None,
            workers: Vec::new(),
            ..busy.clone()
        };
        let action = PaneRow {
            is_action: true,
            ..plain.clone()
        };
        for row in [busy, plain, action] {
            let drawn = row.clone();
            assert_measured_as_laid_out(laid_out_and_measured(
                move |measure, cx| {
                    let Measure {
                        theme,
                        metrics,
                        width_of,
                    } = measure;
                    pane_row("row", &drawn, ROOMY, theme, metrics, width_of, cx).into_any_element()
                },
                move |measure| {
                    pane_row_width(&row, measure.theme, measure.metrics, measure.width_of)
                },
            ));
        }
    }

    fn sample_project_row(host: Option<&str>, measure: Measure) -> AnyElement {
        let facts = ToggleFacts {
            is_expanded: true,
            folder: String::new(),
            is_missing: false,
            glyph: FOLDER,
            tint: None,
            slot: ProjectRowSlot::Icon,
        };
        let host = host.map(|text| HostLabel {
            text: text.to_owned(),
            on_click: None,
        });
        let look = project_row_look(false, true);
        let Measure { theme, metrics, .. } = measure;
        let name = "A project's name".to_owned();
        let toggle = toggle_area("toggle", name, host, look, facts, theme, metrics);
        project_row(toggle, "new", |_, _, _| {}, theme, metrics).into_any_element()
    }

    #[test]
    fn the_hidden_rows_chevron_is_as_large_as_a_projects() {
        let (.., of_project) =
            laid_out_with_chevron(|measure, _| sample_project_row(None, measure), |_| 0.0);
        let (.., of_hidden) = laid_out_with_chevron(
            |measure, _| {
                let Measure { theme, metrics, .. } = measure;
                hidden_section_row("row", false, 2, None, theme, metrics).into_any_element()
            },
            |_| 0.0,
        );

        assert!(of_project.is_some());
        assert_eq!(of_hidden, of_project);
    }

    #[test]
    fn a_project_row_is_measured_as_it_is_laid_out_with_and_without_a_host() {
        for host in [None, Some("build-box · connecting…")] {
            assert_measured_as_laid_out(laid_out_and_measured(
                move |measure, _| sample_project_row(host, measure),
                move |measure| {
                    let Measure {
                        metrics, width_of, ..
                    } = measure;
                    project_row_width("A project's name", host, metrics, width_of)
                },
            ));
        }
    }

    #[test]
    fn the_agents_and_hidden_rows_are_measured_as_they_are_laid_out() {
        let counts = [
            (BoardLane::Waiting, 3),
            (BoardLane::Idle, 7),
            (BoardLane::Done, 12),
        ];
        assert_measured_as_laid_out(laid_out_and_measured(
            move |measure, _| {
                agents_row(&counts, false, measure.theme, measure.metrics).into_any_element()
            },
            move |measure| {
                agents_row_width(&counts, measure.theme, measure.metrics, measure.width_of)
            },
        ));
        let state = Some(SessionState::Waiting);
        assert_measured_as_laid_out(laid_out_and_measured(
            move |measure, _| {
                let Measure { theme, metrics, .. } = measure;
                hidden_section_row("row", false, 14, state, theme, metrics).into_any_element()
            },
            move |measure| {
                let Measure {
                    theme,
                    metrics,
                    width_of,
                } = measure;
                hidden_section_row_width(14, true, theme, metrics, width_of)
            },
        ));
    }
}
