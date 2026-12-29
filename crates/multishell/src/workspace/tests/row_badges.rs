use super::*;
use crate::services::samples::put_on_branch_for_test;
use multishell_core::model::settings::ChangeScope;

#[test]
fn clicking_a_rows_git_badge_selects_it_and_opens_the_panel_on_its_modified_files() {
    let (_folder, mut store) = store_with_one_project();
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
    store.set_change_scope(ChangeScope::Branch);
    store.set_shows_files_panel(false);
    let (mut visual, _window) = active_window_over(store);
    visual.update(|_, cx| {
        git_state::hear_status_for_test(WorktreeId::new(FEATURE), status_with_insertions(12), cx);
    });
    visual.run_until_parked();
    let badge = visual
        .debug_bounds("git-badge worktree-/repos/feature")
        .unwrap();

    visual.simulate_click(badge.center(), gpui::Modifiers::none());
    visual.run_until_parked();

    visual.update(|_, cx| {
        let workspace = saved_workspace(cx).unwrap();
        assert_eq!(
            workspace.selected_worktree_id,
            Some(WorktreeId::new(FEATURE))
        );
        assert!(workspace.shows_files_panel);
        assert_eq!(workspace.files_panel_mode, PanelPage::Changes.mode());
        assert_eq!(workspace.change_scope, ChangeScope::Modified);
    });
}

/// The fixture's worktrees have a detached head, and services are a branch's.
pub(super) fn hear_feature_services(services: multishell_services::BranchServices, cx: &mut App) {
    put_on_branch_for_test(&WorktreeId::new(FEATURE), "feature", services, cx);
    cx.refresh_windows();
}

#[test]
fn clicking_a_rows_pull_request_or_ci_run_glyph_selects_it_and_opens_the_panel_on_that_page() {
    use multishell_core::shared::files_panel::FilesPanelMode;
    use multishell_services::{BranchServices, CiRunStatus, PullRequestState};

    use crate::services::samples;

    let (_folder, mut store) = store_with_one_project();
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
    store.set_shows_files_panel(false);
    let (mut visual, _window) = active_window_over(store);
    for (glyph, page) in [
        (
            "pull-request worktree-/repos/feature",
            FilesPanelMode::PullRequest,
        ),
        ("ci-run worktree-/repos/feature", FilesPanelMode::CiRuns),
    ] {
        visual.update(|_, cx| {
            change(cx, |store| {
                store.select_worktree(Some(&WorktreeId::new(REPOSITORY)))
            });
            let services = BranchServices {
                pull_request: Some(samples::pull_request(44, PullRequestState::Closed)),
                ci_run: Some(samples::ci_run("abc1234", CiRunStatus::Failed)),
                ..BranchServices::default()
            };
            hear_feature_services(services, cx);
        });
        visual.run_until_parked();
        let bounds = visual.debug_bounds(glyph).unwrap();

        visual.simulate_click(bounds.center(), gpui::Modifiers::none());
        visual.run_until_parked();

        visual.update(|_, cx| {
            let workspace = saved_workspace(cx).unwrap();
            assert_eq!(
                workspace.selected_worktree_id,
                Some(WorktreeId::new(FEATURE))
            );
            assert!(workspace.shows_files_panel);
            assert_eq!(workspace.files_panel_mode, page);
        });
    }
}

#[test]
fn a_stop_is_drawn_on_its_row_with_nothing_changed_there_but_not_while_the_app_rebases_it() {
    use multishell_git::UpdateMethod;

    let (_folder, store) = store_with_one_project();
    let (cx, window) = window_over(store);
    let mut visual = VisualTestContext::from_window(window.into(), &cx);
    let mut is_drawn_during = |step| {
        visual.update(|_, cx| {
            git_state::hear_status_for_test(
                WorktreeId::new(FEATURE),
                WorktreeStatus {
                    unfinished_update: Some(UpdateMethod::Rebase),
                    ..WorktreeStatus::default()
                },
                cx,
            );
            crate::worktrees::set_base_update_step_for_test(&WorktreeId::new(FEATURE), step, cx);
        });
        visual.run_until_parked();
        visual
            .debug_bounds("git-badge worktree-/repos/feature")
            .is_some()
    };

    assert!(is_drawn_during(None));
    assert!(!is_drawn_during(Some(
        crate::worktrees::BaseUpdateStep::Updating(UpdateMethod::Rebase)
    )));
    assert!(is_drawn_during(None));
}

#[test]
fn clicking_the_git_badge_of_a_worktree_left_filtered_clears_its_filter() {
    let (_folder, mut store) = store_with_one_project();
    store.select_worktree(Some(&WorktreeId::new(FEATURE)));
    store.set_shows_files_panel(true);
    let (mut cx, window) = window_over(store);
    cx.update(|cx| {
        git_state::hear_status_for_test(WorktreeId::new(FEATURE), status_with_insertions(12), cx);
    });
    cx.run_until_parked();
    let filter = |cx: &mut TestAppContext| {
        window
            .update(cx, |workspace, _, cx| {
                workspace.files_panel.read(cx).filter().to_owned()
            })
            .unwrap()
    };
    window
        .update(&mut cx, |workspace, window, cx| {
            window.activate_window();
            workspace
                .files_panel
                .update(cx, |panel, cx| panel.set_filter("widget", cx));
        })
        .unwrap();
    assert_eq!(filter(&mut cx), "widget");
    cx.update(|cx| {
        change(cx, |store| {
            store.select_worktree(Some(&WorktreeId::new(REPOSITORY)))
        })
    });
    let mut visual = VisualTestContext::from_window(window.into(), &cx);
    visual.run_until_parked();
    let badge = visual
        .debug_bounds("git-badge worktree-/repos/feature")
        .unwrap();

    visual.simulate_click(badge.center(), gpui::Modifiers::none());
    visual.run_until_parked();

    assert_eq!(filter(&mut cx), "");
    let shown = window
        .update(&mut cx, |workspace, _, cx| {
            workspace.files_panel.read(cx).worktree().cloned()
        })
        .unwrap();
    assert_eq!(shown, Some(WorktreeId::new(FEATURE)));
}
