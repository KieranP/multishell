use multishell_core::shared::files_panel::FilesPanelMode;

use super::*;
use crate::detail_cover::{DetailCover, cover_detail};
use crate::files_panel::show_panel_page_of;
use crate::quick_switcher::{SwitcherChoice, SwitcherTarget, recent_worktrees};
use crate::worktrees::{
    Stage, StageFailure, begin_stage_for_test, dismiss_stage_for_test, fail_stage_for_test,
    lose_folder_for_test,
};

const OTHER_REPOSITORY: &str = "/repos/other";

struct Turning {
    _folder: TempDir,
    cx: TestAppContext,
    window: WindowHandle<Workspace>,
}

impl Turning {
    fn new(prepare: impl FnOnce(&mut WorkspaceStore)) -> Turning {
        let (folder, mut store) = store_with_one_project();
        prepare(&mut store);
        let (cx, window) = window_over(store);
        cx.run_until_parked();
        Turning {
            _folder: folder,
            cx,
            window,
        }
    }

    fn click_feature(&mut self) {
        self.window
            .update(&mut self.cx, |workspace, _, cx| {
                workspace.sidebar.update(cx, |sidebar, cx| {
                    sidebar.show_worktree_row(&WorktreeId::new(FEATURE), cx);
                });
            })
            .unwrap();
        self.cx.run_until_parked();
    }

    fn click_git_badge_of_feature(&mut self) {
        self.window
            .update(&mut self.cx, |workspace, _, cx| {
                workspace.sidebar.update(cx, |sidebar, cx| {
                    sidebar.show_modified_files_of(&WorktreeId::new(FEATURE), cx);
                });
            })
            .unwrap();
        self.cx.run_until_parked();
    }

    fn close_every_tab(&mut self) {
        self.cx.update(|cx| {
            let tabs: Vec<_> = saved_workspace(cx)
                .unwrap()
                .tabs_in(&WorktreeId::new(FEATURE))
                .map(|it| it.id)
                .collect();
            change(cx, |store| {
                for tab in tabs {
                    store.close_tab(tab);
                }
            });
        });
        self.cx.run_until_parked();
    }

    fn tab_count(&self) -> usize {
        self.cx.read(|cx| {
            let workspace = saved_workspace(cx).unwrap();
            workspace.tabs_in(&WorktreeId::new(FEATURE)).count()
        })
    }

    fn list(&mut self, with_feature: bool) {
        self.cx.update(|cx| {
            change(cx, |store| {
                let listed = listed(with_feature);
                store.replace_worktrees(listed, &ProjectId::new(REPOSITORY), &BTreeSet::new());
            });
        });
        self.cx.run_until_parked();
    }
}

#[test]
fn a_click_on_the_selected_worktree_opens_a_first_tab_again_once_its_last_has_closed() {
    let mut turning = Turning::new(|_| {});
    turning.click_feature();
    assert_eq!(turning.tab_count(), 1);
    turning.close_every_tab();
    assert_eq!(turning.tab_count(), 0);

    turning.click_feature();

    assert_eq!(turning.tab_count(), 1);
}

#[test]
fn a_click_on_the_selected_worktree_opens_no_tab_where_the_setting_is_off() {
    let mut turning = Turning::new(|store| store.set_opens_terminal_on_select(false));

    turning.click_feature();
    turning.click_feature();

    assert_eq!(turning.tab_count(), 0);
}

#[test]
fn a_panel_page_asked_for_in_the_worktree_already_in_view_opens_no_first_tab() {
    let mut turning = Turning::new(|_| {});
    turning.click_feature();
    turning.close_every_tab();

    turning.cx.update(|cx| {
        assert!(show_panel_page_of(
            &WorktreeId::new(FEATURE),
            FilesPanelMode::Changes,
            cx
        ));
    });
    turning.cx.run_until_parked();

    assert_eq!(turning.tab_count(), 0);
}

#[test]
fn the_git_badge_of_the_worktree_in_view_opens_its_panel_and_no_first_tab() {
    let mut turning = Turning::new(|store| store.set_shows_files_panel(false));
    turning.click_feature();
    turning.close_every_tab();

    turning.click_git_badge_of_feature();

    assert_eq!(turning.tab_count(), 0);
    assert!(
        turning
            .cx
            .read(|cx| saved_workspace(cx).unwrap().shows_files_panel)
    );
}

#[test]
fn the_git_badge_of_a_worktree_with_no_folder_leaves_the_panel_and_the_selection_as_they_were() {
    let mut turning = Turning::new(|store| {
        store.set_shows_files_panel(false);
        store.set_files_panel_mode(FilesPanelMode::Files);
        store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
    });
    turning.cx.update(|cx| lose_folder_for_test(FEATURE, cx));

    turning.click_git_badge_of_feature();

    turning.cx.read(|cx| {
        let workspace = saved_workspace(cx).unwrap();
        let selected = workspace.selected_worktree_id.as_deref();
        assert_eq!(selected, Some(Path::new(REPOSITORY)));
        assert!(!workspace.shows_files_panel);
        assert_eq!(workspace.files_panel_mode, FilesPanelMode::Files);
    });
}

#[test]
fn a_switcher_row_goes_to_a_worktree_while_its_stage_runs_and_once_it_has_failed() {
    let mut pane = None;
    let mut turning = Turning::new(|store| {
        let feature = &WorktreeId::new(FEATURE);
        pane = Some(store.open_tab(feature, None, None).unwrap());
        store.open_tab(feature, None, None).unwrap();
        store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
    });
    let tab = pane.unwrap();
    let project = ProjectId::new(REPOSITORY);
    for has_failed in [false, true] {
        for target in [
            SwitcherTarget::Worktree(WorktreeId::new(FEATURE)),
            SwitcherTarget::Pane(tab.focused_session_id),
        ] {
            let choice = turning
                .window
                .update(&mut turning.cx, |workspace, window, cx| {
                    let feature = &WorktreeId::new(FEATURE);
                    change(cx, |store| {
                        store.select_worktree(Some(&WorktreeId::new(REPOSITORY)))
                    });
                    begin_stage_for_test(feature, &project, "feat", Stage::PreDeleteHook, cx);
                    if has_failed {
                        let failure = StageFailure::PreDeleteHook {
                            did_finish: true,
                            said: "exit 1".to_owned(),
                        };
                        fail_stage_for_test(feature, failure, cx);
                    }
                    workspace.choose_switcher_row_as_asked(target.clone(), window, cx)
                })
                .unwrap();
            turning.cx.run_until_parked();

            assert_eq!(choice, SwitcherChoice::Done, "{target:?} {has_failed}");
            turning.cx.read(|cx| {
                let workspace = saved_workspace(cx).unwrap();
                let selected = workspace.selected_worktree_id.as_deref();
                assert_eq!(
                    selected,
                    Some(Path::new(FEATURE)),
                    "{target:?} {has_failed}"
                );
                if matches!(target, SwitcherTarget::Pane(_)) {
                    let shown = workspace.group(tab.group_id).unwrap().shown_tab_id;
                    assert_eq!(shown, Some(tab.id), "{has_failed}");
                }
            });
        }
    }
    assert_eq!(turning.tab_count(), 2);
}

#[test]
fn a_row_menus_new_tab_opens_alone_and_none_opens_where_its_agent_is_chosen_no_longer() {
    for (label, agent_by_the_click, opened) in [
        ("New Shell Tab", Some("claude"), 1),
        ("New Agent Tab", Some("claude"), 1),
        ("New Agent Tab", None, 0),
    ] {
        let mut turning = Turning::new(|store| store.set_preferred_agent(Some("claude")));
        let items = turning
            .window
            .read_with(&turning.cx, |workspace, cx| {
                let (sidebar, feature) = (&workspace.sidebar, PathBuf::from(FEATURE));
                sidebar
                    .read(cx)
                    .worktree_menu_items(sidebar, &WorktreeId::new(&feature), cx)
            })
            .unwrap()
            .unwrap();
        let item = items.iter().find(|it| it.label_for_test() == Some(label));
        turning
            .window
            .update(&mut turning.cx, |_, window, cx| {
                change(cx, |store| store.set_preferred_agent(agent_by_the_click));
                item.unwrap().click_for_test(window, cx);
            })
            .unwrap();
        turning.cx.run_until_parked();

        assert_eq!(
            turning.tab_count(),
            opened,
            "{label} {agent_by_the_click:?}"
        );
    }
}

#[test]
fn a_worktree_turned_to_during_a_stage_gets_its_area_and_no_first_tab_as_the_stage_ends() {
    let mut turning = Turning::new(|_| {});
    let feature = WorktreeId::new(FEATURE);
    turning.cx.update(|cx| {
        let project = ProjectId::new(REPOSITORY);
        begin_stage_for_test(&feature, &project, "feat", Stage::PreDeleteHook, cx);
    });
    turning.click_feature();

    turning.cx.update(|cx| dismiss_stage_for_test(&feature, cx));
    turning.cx.run_until_parked();

    assert_eq!(turning.tab_count(), 0);
    let has_area = turning
        .window
        .read_with(&turning.cx, |workspace, _| {
            workspace.tab_areas.contains_key(&feature)
        })
        .unwrap();
    assert!(has_area);
}

#[test]
fn the_empty_switchers_recent_leaves_out_the_selected_worktree_mid_stage_but_not_under_a_cover() {
    let mut turning = Turning::new(|_| {});
    for worktree in [REPOSITORY, FEATURE] {
        turning.cx.update(|cx| {
            change(cx, |store| {
                store.select_worktree(Some(&WorktreeId::new(worktree)))
            });
        });
        turning.cx.run_until_parked();
    }
    let recent = |turning: &mut Turning| {
        turning
            .window
            .update(&mut turning.cx, |workspace, window, cx| {
                workspace.show_quick_switcher(None, window, cx);
                let switcher = workspace.quick_switcher().unwrap().clone();
                let results = switcher.update(cx, |switcher, cx| switcher.results(cx));
                let mut sections = results.sections.iter();
                let recent = sections.find(|it| it.kind.command_name() == "recent");
                let rows = recent.unwrap().rows.iter();
                rows.map(|it| it.target.clone()).collect::<Vec<_>>()
            })
            .unwrap()
    };
    let row = |worktree: &str| SwitcherTarget::Worktree(WorktreeId::new(worktree));
    assert_eq!(recent(&mut turning), [row(REPOSITORY)]);

    turning.cx.update(|cx| {
        let project = ProjectId::new(REPOSITORY);
        begin_stage_for_test(
            &WorktreeId::new(FEATURE),
            &project,
            "feat",
            Stage::PreDeleteHook,
            cx,
        );
    });
    assert_eq!(recent(&mut turning), [row(REPOSITORY)]);

    turning
        .cx
        .update(|cx| cover_detail(DetailCover::AgentsDashboard, cx));
    assert_eq!(recent(&mut turning), [row(FEATURE), row(REPOSITORY)]);
}

#[test]
fn recent_forgets_a_worktree_that_went_and_came_back() {
    let mut turning = Turning::new(|_| {});
    turning.click_feature();
    let is_recent = |turning: &Turning| {
        let recent = |cx: &App| recent_worktrees(cx).contains(&WorktreeId::new(FEATURE));
        turning.cx.read(recent)
    };
    assert!(is_recent(&turning));

    turning.list(false);
    turning.list(true);

    assert!(!is_recent(&turning));
}

#[test]
fn new_worktree_starts_from_the_selected_worktrees_project_mid_stage_but_not_under_a_cover() {
    let turning = Turning::new(|store| {
        store.add_project(Path::new(OTHER_REPOSITORY), None);
        store.select_worktree(Some(&WorktreeId::new(FEATURE)));
    });
    let project = ProjectId::new(REPOSITORY);
    turning.cx.update(|cx| {
        assert_eq!(project_in_view_or_only(cx), Some(project.clone()));
        let stage = Stage::RemovingWorktree {
            moves_to_trash: false,
        };
        begin_stage_for_test(&WorktreeId::new(FEATURE), &project, "feat", stage, cx);
        assert_eq!(project_in_view_or_only(cx), Some(project.clone()));

        cover_detail(DetailCover::AgentsDashboard, cx);
        assert_eq!(project_in_view_or_only(cx), None);
    });
}
