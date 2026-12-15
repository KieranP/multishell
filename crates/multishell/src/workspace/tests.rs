use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use gpui::{TestAppContext, WindowHandle};
use multishell_core::model::worktree::Worktree;
use multishell_core::shared::layout::SplitAxis;
use multishell_core::store::{StateFile, WorkspaceStore};
use multishell_daemon::{
    SessionState, SessionSummary, SessionUpdate, StateDetail, StateNews, WorktreeStateEvent,
    WorktreeStatus,
};
use tempfile::TempDir;

use super::*;
use crate::appearance::ui_font_family;
use crate::metrics::{DEFAULT_UI_FONT_SIZE, Metrics};
use crate::platform::count_title_bar_double_clicks_for_test;
use crate::sidebar::sidebar_width_range;
use crate::tabs::PanePlace;
use crate::theme::default_theme;
use crate::worktrees::{answer_folder_checks_for_test, lose_folder_for_test};

const REPOSITORY: &str = "/repos/demo";
const FEATURE: &str = "/repos/feature";

fn listed(with_feature: bool) -> Vec<Worktree> {
    let repository = Path::new(REPOSITORY);
    let mut worktrees = vec![Worktree::new(
        repository,
        repository.to_path_buf(),
        "main".to_owned(),
    )];
    if with_feature {
        worktrees.push(Worktree::new(
            Path::new(FEATURE),
            repository.to_path_buf(),
            "feat".to_owned(),
        ));
    }
    worktrees
}

pub(crate) fn store_with_one_project() -> (TempDir, WorkspaceStore) {
    let folder = tempfile::tempdir().unwrap();
    let (mut store, _) =
        WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
    store.add_project(Path::new(REPOSITORY), None);
    store.replace_worktrees(listed(true), Path::new(REPOSITORY), &BTreeSet::new());
    (folder, store)
}

pub(crate) fn window_over(store: WorkspaceStore) -> (TestAppContext, WindowHandle<Workspace>) {
    let mut cx = TestAppContext::single();
    let terminal_home = tempfile::tempdir().unwrap();
    cx.update(|cx| {
        crate::workspace_state::set_store_for_test(store, cx);
        crate::terminal::init_for_test(terminal_home.path(), cx);
        cx.set_global(Appearance {
            theme: default_theme(),
            metrics: Metrics::new(DEFAULT_UI_FONT_SIZE),
            ui_font_family: ui_font_family(cx),
        });
    });
    let window = cx.add_window(Workspace::new);
    (cx, window)
}

#[test]
fn showing_a_pane_in_a_collapsed_project_expands_it() {
    let (_folder, mut store) = store_with_one_project();
    let pane = store
        .open_tab(Path::new(REPOSITORY), None, None)
        .unwrap()
        .focused_session_id;
    store.set_expanded(&PathBuf::from(REPOSITORY), false);
    let (mut cx, window) = window_over(store);

    window
        .update(&mut cx, |workspace, _, cx| {
            workspace.show_pane(pane.uuid(), cx)
        })
        .unwrap();

    let is_expanded = cx.update(|cx| saved_workspace(cx).unwrap().projects[0].is_expanded);
    assert!(is_expanded);
}

#[test]
fn a_cards_git_counts_follow_a_status_that_arrives_after_the_board_was_built() {
    let (_folder, mut store) = store_with_one_project();
    store.open_tab(Path::new(REPOSITORY), None, None).unwrap();
    store.select_worktree(Some(Path::new(REPOSITORY)));
    store.set_shows_all_terminals(true);
    let (mut cx, window) = window_over(store);
    cx.run_until_parked();
    window
        .update(&mut cx, |workspace, _, cx| workspace.refresh_board(cx))
        .unwrap();
    let status = WorktreeStatus {
        insertions: 12,
        ..Default::default()
    };

    cx.update(|cx| {
        crate::git_state::hear_status_for_test(PathBuf::from(REPOSITORY), status.clone(), cx);
    });
    cx.run_until_parked();

    let shown = window
        .update(&mut cx, |workspace, _, cx| {
            let board = workspace.board.read(cx).board_for_test();
            board
                .columns
                .iter()
                .flat_map(|column| column.cards.clone())
                .next()
                .unwrap()
                .status
        })
        .unwrap();
    assert_eq!(shown, Some(status));
}

#[test]
fn a_worktrees_reported_state_goes_with_the_worktree() {
    let (_folder, store) = store_with_one_project();
    let (cx, _window) = window_over(store);

    cx.update(|cx| {
        agents::take_worktree_event_for_test(
            WorktreeStateEvent::Changed {
                worktree: PathBuf::from(FEATURE),
                state: Some(SessionState::Waiting),
                detail: StateDetail::default(),
            },
            cx,
        );
        change(cx, |store| {
            store.replace_worktrees(listed(false), Path::new(REPOSITORY), &BTreeSet::new());
        });
    });
    cx.run_until_parked();
    cx.update(|cx| {
        change(cx, |store| {
            store.replace_worktrees(listed(true), Path::new(REPOSITORY), &BTreeSet::new());
        });
    });
    cx.run_until_parked();

    let state = cx.update(|cx| agents::worktree_state(Path::new(FEATURE), cx));
    assert_eq!(state, None);
}

#[test]
fn only_the_selected_worktree_of_a_window_looked_at_with_no_board_over_it_is_seen() {
    let selected = PathBuf::from(REPOSITORY);
    assert_eq!(
        looked_at_worktree(Some(&selected), true, false),
        Some(&selected)
    );
    assert_eq!(looked_at_worktree(Some(&selected), false, false), None);
    assert_eq!(looked_at_worktree(Some(&selected), true, true), None);
    assert_eq!(looked_at_worktree(None, true, false), None);
}

#[test]
fn an_auto_rename_failure_goes_with_its_worktree() {
    let (_folder, store) = store_with_one_project();
    let (cx, _window) = window_over(store);

    cx.update(|cx| {
        crate::worktrees::set_auto_rename_state_for_test(
            Path::new(FEATURE),
            crate::worktrees::AutoRenameState::Failed("no name".to_owned()),
            cx,
        );
        change(cx, |store| {
            store.replace_worktrees(listed(false), Path::new(REPOSITORY), &BTreeSet::new());
        });
    });
    cx.run_until_parked();

    let state =
        cx.update(|cx| crate::worktrees::auto_rename_state(Path::new(FEATURE), cx).cloned());
    assert_eq!(state, None);
}

#[test]
fn a_finish_after_a_run_in_one_batch_does_not_keep_the_earlier_finishs_runtime() {
    let (_folder, mut store) = store_with_one_project();
    let pane = store
        .open_tab(Path::new(REPOSITORY), None, None)
        .unwrap()
        .focused_session_id;
    store.set_shows_all_terminals(true);
    store.select_worktree(Some(Path::new(REPOSITORY)));
    let (mut cx, window) = window_over(store);
    cx.run_until_parked();
    let summary = |state| SessionSummary {
        state: Some(state),
        ..SessionSummary::default()
    };
    let apply = |cx: &mut TestAppContext, updates: Vec<SessionUpdate>| {
        window
            .update(cx, |workspace, _, cx| {
                let terminal = workspace.panes().read(cx).pane(pane).unwrap().clone();
                terminal.update(cx, |terminal, cx| terminal.apply_for_test(updates, cx));
            })
            .unwrap();
        cx.run_until_parked();
    };

    apply(
        &mut cx,
        vec![
            SessionUpdate::Changed(summary(SessionState::Done)),
            SessionUpdate::News(StateNews {
                state: SessionState::Done,
                message: None,
                duration: Some(180.0),
                is_silent: false,
                asks_question: false,
            }),
        ],
    );
    apply(
        &mut cx,
        vec![
            SessionUpdate::Changed(summary(SessionState::Running)),
            SessionUpdate::Changed(summary(SessionState::Done)),
        ],
    );

    let runtime = window
        .update(&mut cx, |workspace, _, cx| {
            workspace.refresh_board(cx);
            let board = workspace.board.read(cx).board_for_test();
            board
                .columns
                .iter()
                .flat_map(|column| column.cards.clone())
                .next()
                .unwrap()
                .runtime
        })
        .unwrap();
    assert_eq!(runtime, None);
}

#[test]
fn a_hidden_board_is_not_redrawn_by_its_clock_and_a_shown_one_is() {
    let (_folder, store) = store_with_one_project();
    let (mut cx, window) = window_over(store);
    cx.run_until_parked();
    let board = window
        .update(&mut cx, |workspace, _, _| workspace.board.clone())
        .unwrap();
    let redraws = std::rc::Rc::new(std::cell::Cell::new(0));
    let counted = redraws.clone();
    let _observing = cx.update(|cx| cx.observe(&board, move |_, _| counted.set(counted.get() + 1)));
    let tick = crate::agents::ELAPSED_TICK + std::time::Duration::from_secs(1);

    cx.executor().advance_clock(tick);
    cx.run_until_parked();
    let while_hidden = redraws.get();
    cx.update(|cx| agents::set_board_shown(true, cx));
    cx.run_until_parked();
    let on_showing = redraws.get();
    cx.executor().advance_clock(tick);
    cx.run_until_parked();

    assert_eq!(while_hidden, 0);
    assert!(redraws.get() > on_showing);
}

#[test]
fn a_reconnected_host_is_told_the_seen_worktree_again_and_another_host_is_not() {
    let (_folder, store) = store_with_one_project();
    let (mut cx, window) = window_over(store);
    let worktree = PathBuf::from(REPOSITORY);
    let seen_on = |cx: &mut TestAppContext, host: Option<&str>| {
        window
            .update(cx, |workspace, _, _| {
                workspace.seen_worktree = Some((host.map(str::to_owned), worktree.clone()));
            })
            .unwrap();
    };
    let seen = |cx: &mut TestAppContext| {
        window
            .update(cx, |workspace, _, _| workspace.seen_worktree.clone())
            .unwrap()
    };

    seen_on(&mut cx, Some("box"));
    cx.update(|cx| host_reconnected("box", cx));
    let after_its_reconnect = seen(&mut cx);
    seen_on(&mut cx, Some("other"));
    cx.update(|cx| host_reconnected("box", cx));
    let after_another_reconnect = seen(&mut cx);

    assert_eq!(after_its_reconnect, None);
    assert_eq!(
        after_another_reconnect,
        Some((Some("other".to_owned()), worktree.clone()))
    );
}

#[test]
fn a_project_dropped_over_the_lower_half_of_another_projects_worktree_rows_lands_below_it() {
    const OTHER: &str = "/repos/other";
    let (_folder, mut store) = store_with_one_project();
    store.add_project(Path::new(OTHER), None);
    let other = Path::new(OTHER);
    let other_worktrees = vec![
        Worktree::new(other, other.to_path_buf(), "main".to_owned()),
        Worktree::new(
            Path::new("/repos/other-fix"),
            other.to_path_buf(),
            "fix".to_owned(),
        ),
    ];
    store.replace_worktrees(other_worktrees, other, &BTreeSet::new());
    let (mut cx, window) = window_over(store);
    window
        .update(&mut cx, |_, window, _| window.activate_window())
        .unwrap();
    let mut visual = gpui::VisualTestContext::from_window(window.into(), &cx);
    visual.run_until_parked();
    let dragged = visual.debug_bounds("project-row /repos/demo").unwrap();
    let over = visual
        .debug_bounds("worktree-row /repos/other-fix")
        .unwrap();
    let left = gpui::MouseButton::Left;
    let none = gpui::Modifiers::none();

    visual.simulate_mouse_down(dragged.center(), left, none);
    visual.simulate_mouse_move(
        dragged.center() + gpui::point(px(0.0), px(20.0)),
        left,
        none,
    );
    visual.simulate_mouse_move(over.center(), left, none);
    visual.simulate_mouse_up(over.center(), left, none);
    visual.run_until_parked();

    let order: Vec<PathBuf> = visual.update(|_, cx| {
        saved_workspace(cx)
            .unwrap()
            .projects
            .iter()
            .map(|project| project.id().clone())
            .collect()
    });
    assert_eq!(order, [PathBuf::from(OTHER), PathBuf::from(REPOSITORY)]);
}

#[test]
fn clicking_into_the_rename_field_of_an_unselected_worktree_keeps_it_open() {
    let (_folder, mut store) = store_with_one_project();
    store.select_worktree(Some(Path::new(REPOSITORY)));
    let (mut cx, window) = window_over(store);
    cx.run_until_parked();
    let feature = PathBuf::from(FEATURE);
    let sidebar = window
        .update(&mut cx, |workspace, _, _| workspace.sidebar.clone())
        .unwrap();
    window
        .update(&mut cx, |_, window, cx| {
            window.activate_window();
            sidebar.update(cx, |sidebar, cx| {
                sidebar.rename_for_test(&feature, window, cx)
            });
        })
        .unwrap();
    let mut visual = gpui::VisualTestContext::from_window(window.into(), &cx);
    visual.run_until_parked();
    let field = visual
        .debug_bounds(crate::sidebar::NAME_FIELD_SELECTOR)
        .unwrap();

    visual.simulate_click(field.center(), gpui::Modifiers::none());

    let renaming = sidebar.read_with(&visual, |sidebar, _| sidebar.renaming_for_test().cloned());
    assert_eq!(renaming, Some(feature));
    let selected = visual.update(|_, cx| saved_workspace(cx).unwrap().selected_worktree_id.clone());
    assert_eq!(selected, Some(PathBuf::from(REPOSITORY)));
}

#[test]
fn the_mouses_back_and_forward_buttons_reach_a_pane() {
    let (_folder, mut store) = store_with_one_project();
    let pane = store
        .open_tab(Path::new(REPOSITORY), None, None)
        .unwrap()
        .focused_session_id;
    store.select_worktree(Some(Path::new(REPOSITORY)));
    let (mut cx, window) = window_over(store);
    cx.run_until_parked();
    let terminal = window
        .update(&mut cx, |workspace, window, cx| {
            window.activate_window();
            workspace.panes().read(cx).pane(pane).unwrap().clone()
        })
        .unwrap();
    let mut visual = gpui::VisualTestContext::from_window(window.into(), &cx);
    visual.run_until_parked();
    let bounds = visual.debug_bounds(crate::terminal::PANE_SELECTOR).unwrap();

    for direction in [
        gpui::NavigationDirection::Back,
        gpui::NavigationDirection::Forward,
    ] {
        let button = gpui::MouseButton::Navigate(direction);
        visual.simulate_mouse_down(bounds.center(), button, gpui::Modifiers::none());
        let is_held = terminal.read_with(&visual, |pane, _| pane.holds_a_button_for_test());
        visual.simulate_mouse_up(bounds.center(), button, gpui::Modifiers::none());
        assert!(is_held, "{direction:?}");
    }
}

#[test]
fn a_pane_of_a_worktree_no_longer_in_view_has_nothing_to_capture() {
    let (_folder, mut store) = store_with_one_project();
    let pane = store
        .open_tab(Path::new(REPOSITORY), None, None)
        .unwrap()
        .focused_session_id;
    store.open_tab(Path::new(FEATURE), None, None).unwrap();
    store.select_worktree(Some(Path::new(REPOSITORY)));
    let (mut cx, window) = window_over(store);
    cx.run_until_parked();
    let place = |cx: &mut TestAppContext| {
        window
            .update(cx, |workspace, _, cx| {
                workspace.place_of_pane(pane.uuid(), cx)
            })
            .unwrap()
    };
    assert!(matches!(place(&mut cx), PanePlace::Shown(Some(_))));

    cx.update(|cx| change(cx, |store| store.select_worktree(Some(Path::new(FEATURE)))));
    cx.run_until_parked();

    assert!(matches!(place(&mut cx), PanePlace::OffScreen));
}

#[test]
fn a_pane_hidden_mid_drag_takes_the_release_when_the_pointer_comes_back() {
    let (_folder, mut store) = store_with_one_project();
    let pane = store
        .open_tab(Path::new(REPOSITORY), None, None)
        .unwrap()
        .focused_session_id;
    store.select_worktree(Some(Path::new(REPOSITORY)));
    let (mut cx, window) = window_over(store);
    cx.run_until_parked();
    let terminal = window
        .update(&mut cx, |workspace, window, cx| {
            window.activate_window();
            workspace.panes().read(cx).pane(pane).unwrap().clone()
        })
        .unwrap();
    let mut visual = gpui::VisualTestContext::from_window(window.into(), &cx);
    visual.run_until_parked();
    let bounds = visual.debug_bounds(crate::terminal::PANE_SELECTOR).unwrap();
    let left = gpui::MouseButton::Left;

    visual.simulate_mouse_down(bounds.center(), left, gpui::Modifiers::none());
    visual.update(|_, cx| change(cx, |store| store.select_worktree(Some(Path::new(FEATURE)))));
    visual.run_until_parked();
    visual.simulate_mouse_up(bounds.center(), left, gpui::Modifiers::none());
    visual.update(|_, cx| {
        change(cx, |store| {
            store.select_worktree(Some(Path::new(REPOSITORY)))
        })
    });
    visual.run_until_parked();
    visual.simulate_mouse_move(bounds.center(), None, gpui::Modifiers::none());

    let is_held = terminal.read_with(&visual, |pane, _| pane.holds_a_button_for_test());
    assert!(!is_held);
}

#[test]
fn a_panes_mouse_reporting_toggle_outlasts_a_settings_reread() {
    let (_folder, mut store) = store_with_one_project();
    let pane = store
        .open_tab(Path::new(REPOSITORY), None, None)
        .unwrap()
        .focused_session_id;
    store.select_worktree(Some(Path::new(REPOSITORY)));
    let (mut cx, window) = window_over(store);
    cx.run_until_parked();
    let terminal = window
        .update(&mut cx, |workspace, _, cx| {
            workspace.panes().read(cx).pane(pane).unwrap().clone()
        })
        .unwrap();

    terminal.update(&mut cx, |pane, cx| pane.toggle_mouse_reporting_for_test(cx));
    cx.update(|cx| {
        crate::terminal::change_settings_for_test(
            |settings| settings.cursor_blinks = Some(false),
            cx,
        );
    });
    cx.run_until_parked();

    let reports = terminal.read_with(&cx, |pane, _| pane.reports_mouse_for_test());
    assert!(!reports);
}

#[test]
fn showing_a_pane_in_a_hidden_worktree_opens_the_hidden_section() {
    let (_folder, mut store) = store_with_one_project();
    let pane = store
        .open_tab(Path::new(FEATURE), None, None)
        .unwrap()
        .focused_session_id;
    store.set_hidden(Path::new(FEATURE), true);
    let (mut cx, window) = window_over(store);
    let sidebar = window
        .update(&mut cx, |workspace, _, _| workspace.sidebar.clone())
        .unwrap();
    let listed = sidebar.read_with(&cx, |sidebar, cx| sidebar.listed_for_test(cx));
    assert_eq!(listed, [PathBuf::from(REPOSITORY)]);

    window
        .update(&mut cx, |workspace, _, cx| {
            workspace.show_pane(pane.uuid(), cx)
        })
        .unwrap();

    let listed = sidebar.read_with(&cx, |sidebar, cx| sidebar.listed_for_test(cx));
    assert_eq!(listed, [PathBuf::from(REPOSITORY), PathBuf::from(FEATURE)]);
}

#[test]
fn hiding_a_projects_first_worktree_collapses_its_hidden_section_and_ends_that_rows_rename() {
    let (_folder, mut store) = store_with_one_project();
    store.set_hidden(Path::new(FEATURE), true);
    let (mut cx, window) = window_over(store);
    let feature = PathBuf::from(FEATURE);
    let sidebar = window
        .update(&mut cx, |workspace, window, cx| {
            let sidebar = workspace.sidebar.clone();
            sidebar.update(cx, |sidebar, cx| {
                sidebar.reveal(&feature, cx);
                sidebar.rename_for_test(&feature, window, cx);
            });
            workspace.set_worktree_hidden(&feature, true, cx);
            sidebar
        })
        .unwrap();
    let rename_and_rows = |cx: &TestAppContext| {
        sidebar.read_with(cx, |sidebar, cx| {
            let renamed = sidebar.renaming_for_test().cloned();
            (renamed, sidebar.listed_for_test(cx))
        })
    };
    let both = vec![PathBuf::from(REPOSITORY), feature.clone()];
    assert_eq!(rename_and_rows(&cx), (Some(feature.clone()), both.clone()));

    let mut set_hidden = |is_hidden| {
        window
            .update(&mut cx, |workspace, _, cx| {
                workspace.set_worktree_hidden(&feature, is_hidden, cx)
            })
            .unwrap();
        rename_and_rows(&cx)
    };
    assert_eq!(set_hidden(false), (Some(feature.clone()), both));
    assert_eq!(set_hidden(true), (None, vec![PathBuf::from(REPOSITORY)]));
}

#[test]
fn typing_in_the_filter_narrows_the_rows_and_showing_a_pane_it_left_out_clears_it() {
    let (_folder, mut store) = store_with_one_project();
    let pane = store
        .open_tab(Path::new(FEATURE), None, None)
        .unwrap()
        .focused_session_id;
    let (mut cx, window) = window_over(store);
    let sidebar = window
        .update(&mut cx, |workspace, _, _| workspace.sidebar.clone())
        .unwrap();
    window
        .update(&mut cx, |_, window, cx| {
            window.activate_window();
            sidebar.update(cx, |sidebar, cx| sidebar.open_filter_for_test(window, cx));
        })
        .unwrap();
    let mut visual = gpui::VisualTestContext::from_window(window.into(), &cx);
    visual.run_until_parked();

    visual.simulate_input("main");

    let listed = sidebar.read_with(&visual, |sidebar, cx| sidebar.listed_for_test(cx));
    assert_eq!(listed, [PathBuf::from(REPOSITORY)]);
    window
        .update(&mut visual, |workspace, _, cx| {
            workspace.show_pane(pane.uuid(), cx)
        })
        .unwrap();
    let text = sidebar.read_with(&visual, |sidebar, _| {
        sidebar.filter_text_for_test().to_owned()
    });
    assert_eq!(text, "");
}

#[test]
fn clicking_the_selected_row_with_the_filter_open_gives_the_keyboard_back_to_its_tabs() {
    let (_folder, mut store) = store_with_one_project();
    store.open_tab(Path::new(REPOSITORY), None, None).unwrap();
    store.select_worktree(Some(Path::new(REPOSITORY)));
    let (mut cx, window) = window_over(store);
    let sidebar = window
        .update(&mut cx, |workspace, _, _| workspace.sidebar.clone())
        .unwrap();
    let mut visual = gpui::VisualTestContext::from_window(window.into(), &cx);
    visual.run_until_parked();
    window
        .update(&mut visual, |_, window, cx| {
            window.activate_window();
            sidebar.update(cx, |sidebar, cx| sidebar.open_filter_for_test(window, cx));
        })
        .unwrap();
    visual.run_until_parked();

    sidebar.update(&mut visual, |sidebar, cx| {
        sidebar.show_worktree_row(&PathBuf::from(REPOSITORY), cx);
    });
    visual.run_until_parked();

    let has_keyboard = window
        .update(&mut visual, |workspace, window, cx| {
            let area = workspace.tab_areas.get(Path::new(REPOSITORY)).unwrap();
            area.focus_handle(cx).contains_focused(window, cx)
        })
        .unwrap();
    assert!(has_keyboard);
}

#[test]
fn a_helper_search_answers_for_the_worktree_it_asked_after_another_comes_into_view() {
    let (_folder, mut store) = store_with_one_project();
    store.select_worktree(Some(Path::new(REPOSITORY)));
    let (mut cx, window) = window_over(store);
    cx.run_until_parked();
    let query = multishell_daemon::TextSearchQuery {
        text: "widget".to_owned(),
        ..Default::default()
    };

    let (asked, mut waiting) = window
        .update(&mut cx, |workspace, _, cx| {
            workspace
                .files_panel
                .update(cx, |panel, cx| panel.search_now(query, cx))
        })
        .unwrap()
        .unwrap();
    cx.update(|cx| change(cx, |store| store.select_worktree(Some(Path::new(FEATURE)))));
    cx.run_until_parked();

    let in_view = window
        .update(&mut cx, |workspace, _, cx| {
            workspace.files_panel.read(cx).worktree().cloned()
        })
        .unwrap();
    assert_eq!(in_view, Some(PathBuf::from(FEATURE)));
    assert_eq!(asked, PathBuf::from(REPOSITORY));
    assert!(waiting.try_recv().is_ok());
}

#[test]
fn a_split_tabs_dot_shows_its_most_urgent_pane_and_not_only_the_focused_one() {
    let (_folder, mut store) = store_with_one_project();
    let tab = store.open_tab(Path::new(REPOSITORY), None, None).unwrap();
    let unfocused = store
        .split_pane(tab.focused_session_id, SplitAxis::Horizontal, None, false)
        .unwrap();
    store.select_worktree(Some(Path::new(REPOSITORY)));
    let tab = store.workspace().tab(tab.id).unwrap().clone();
    let (mut cx, window) = window_over(store);
    cx.run_until_parked();

    let mut dot_once = |pane, state| {
        let summary = SessionSummary {
            state: Some(state),
            ..SessionSummary::default()
        };
        window
            .update(&mut cx, |workspace, _, cx| {
                let terminal = workspace.panes().read(cx).pane(pane).unwrap().clone();
                terminal.update(cx, |terminal, cx| {
                    terminal.apply_for_test(vec![SessionUpdate::Changed(summary)], cx);
                });
                workspace.panes().read(cx).state_of_tab(&tab, cx)
            })
            .unwrap()
    };

    let waiting = Some(SessionState::Waiting);
    assert_eq!(dot_once(unfocused, SessionState::Waiting), waiting);
    assert_eq!(
        dot_once(tab.focused_session_id, SessionState::Running),
        waiting
    );
}

pub(crate) fn double_click(position: gpui::Point<gpui::Pixels>, cx: &mut gpui::VisualTestContext) {
    for click_count in [1, 2] {
        cx.simulate_event(MouseDownEvent {
            position,
            button: MouseButton::Left,
            modifiers: gpui::Modifiers::none(),
            click_count,
            first_mouse: false,
        });
        cx.simulate_event(gpui::MouseUpEvent {
            position,
            button: MouseButton::Left,
            modifiers: gpui::Modifiers::none(),
            click_count,
        });
    }
    cx.run_until_parked();
}

fn sidebar_width_after_double_clicking_its_edge(longest_branch: &str) -> f32 {
    let (_folder, mut store) = store_with_one_project();
    let mut worktrees = listed(true);
    worktrees[1].branch = Some(longest_branch.to_owned());
    store.replace_worktrees(worktrees, Path::new(REPOSITORY), &BTreeSet::new());
    let (cx, window) = window_over(store);
    let mut visual = gpui::VisualTestContext::from_window(window.into(), &cx);
    visual.simulate_resize(gpui::size(px(1600.0), px(900.0)));
    visual.run_until_parked();
    let edge = gpui::point(
        px(crate::sidebar::INITIAL_SIDEBAR_WIDTH + HAIRLINE_THICKNESS / 2.0),
        px(400.0),
    );

    double_click(edge, &mut visual);

    cx.read(|cx| window.read(cx).unwrap().sidebar_width)
}

#[test]
fn a_double_click_on_the_sidebars_edge_widens_it_to_a_long_name_and_narrows_it_to_short_ones() {
    let initial = crate::sidebar::INITIAL_SIDEBAR_WIDTH;

    let long = sidebar_width_after_double_clicking_its_edge("feature/a-branch-name-of-some-length");
    let short = sidebar_width_after_double_clicking_its_edge("a");

    assert!(long > initial, "{long}");
    assert!(short < initial, "{short}");
}

#[test]
fn a_name_too_long_for_the_window_leaves_the_sidebar_at_its_widest() {
    let width = sidebar_width_after_double_clicking_its_edge(&"long-name-".repeat(40));

    assert_eq!(width, *sidebar_width_range(1600.0, 0.0).end());
}

fn wide_window_on_the_repository(
    prepare: impl FnOnce(&mut WorkspaceStore),
) -> (TempDir, gpui::VisualTestContext) {
    let (folder, mut store) = store_with_one_project();
    store.select_worktree(Some(Path::new(REPOSITORY)));
    prepare(&mut store);
    let (cx, window) = window_over(store);
    let visual = gpui::VisualTestContext::from_window(window.into(), &cx);
    visual.simulate_resize(gpui::size(px(1600.0), px(900.0)));
    visual.run_until_parked();
    (folder, visual)
}

fn in_header_band(x: f32) -> gpui::Point<gpui::Pixels> {
    gpui::point(px(x), px(HEADER_HEIGHT / 2.0))
}

const IN_SIDEBAR: f32 = 120.0;
const IN_DETAIL: f32 = 800.0;

#[test]
fn a_double_click_on_each_header_band_of_the_window_acts_as_one_on_a_title_bar() {
    let (_folder, mut visual) =
        wide_window_on_the_repository(|store| store.set_shows_files_panel(true));
    let count = visual.update(|_, cx| count_title_bar_double_clicks_for_test(cx));
    let left_of_the_panels_toggle = visual.debug_bounds("files-panel-toggle").unwrap().left();

    double_click(in_header_band(IN_SIDEBAR), &mut visual);
    assert_eq!(count.take(), 1, "the sidebar's");
    double_click(in_header_band(IN_DETAIL), &mut visual);
    assert_eq!(count.take(), 1, "the worktree's");
    double_click(
        in_header_band(f32::from(left_of_the_panels_toggle) - 10.0),
        &mut visual,
    );
    assert_eq!(count.take(), 1, "the Files panel's");
    visual.update(|_, cx| change(cx, |store| store.select_worktree(None)));
    visual.run_until_parked();
    double_click(in_header_band(IN_DETAIL), &mut visual);
    assert_eq!(count.take(), 1, "the clear band with no worktree selected");
    visual.update(|_, cx| agents::set_board_shown(true, cx));
    visual.run_until_parked();
    double_click(in_header_band(IN_DETAIL), &mut visual);
    assert_eq!(count.take(), 1, "the Agents Dashboard's");
}

#[test]
fn a_single_click_on_a_header_band_and_a_double_click_under_it_leave_the_window_alone() {
    let (_folder, mut visual) = wide_window_on_the_repository(|_| ());
    let count = visual.update(|_, cx| count_title_bar_double_clicks_for_test(cx));

    visual.simulate_click(in_header_band(IN_DETAIL), gpui::Modifiers::none());
    double_click(
        gpui::point(px(IN_DETAIL), px(HEADER_HEIGHT + 5.0)),
        &mut visual,
    );

    assert_eq!(count.get(), 0);
}

#[test]
fn a_double_click_on_a_button_in_a_header_band_leaves_the_window_alone() {
    for (shows_files_panel, shows_board, button) in [
        (false, false, "filter-projects"),
        (false, false, "files-panel-toggle"),
        (true, false, "files-panel-toggle"),
        (true, false, "files-panel-page-1"),
        (false, true, "show-all-terminals"),
    ] {
        let (_folder, mut visual) =
            wide_window_on_the_repository(|store| store.set_shows_files_panel(shows_files_panel));
        visual.update(|_, cx| agents::set_board_shown(shows_board, cx));
        visual.run_until_parked();
        let count = visual.update(|_, cx| count_title_bar_double_clicks_for_test(cx));
        let bounds = visual.debug_bounds(button).unwrap();

        double_click(bounds.center(), &mut visual);

        assert_eq!(count.get(), 0, "{button}");
    }
}

#[test]
fn a_double_click_on_a_panels_edge_in_a_header_band_leaves_the_window_alone() {
    let files_panel_edge = 1600.0 - INITIAL_PANEL_WIDTH;
    for beside_an_edge in [
        INITIAL_SIDEBAR_WIDTH - 2.0,
        INITIAL_SIDEBAR_WIDTH + 2.0,
        files_panel_edge - 2.0,
        files_panel_edge + 2.0,
    ] {
        let (_folder, mut visual) =
            wide_window_on_the_repository(|store| store.set_shows_files_panel(true));
        let count = visual.update(|_, cx| count_title_bar_double_clicks_for_test(cx));

        double_click(in_header_band(beside_an_edge), &mut visual);

        assert_eq!(count.get(), 0, "{beside_an_edge}");
    }
}

fn selected_worktree_of(cx: &mut TestAppContext) -> Option<PathBuf> {
    cx.update(|cx| saved_workspace(cx).unwrap().selected_worktree_id.clone())
}

#[test]
fn every_way_to_a_worktree_whose_folder_is_missing_is_refused_with_an_alert() {
    let (_folder, mut store) = store_with_one_project();
    let there = store
        .open_tab(Path::new(FEATURE), None, None)
        .unwrap()
        .clone();
    store.open_tab(Path::new(REPOSITORY), None, None).unwrap();
    store.select_worktree(Some(Path::new(REPOSITORY)));
    let (mut cx, window) = window_over(store);
    cx.update(|cx| lose_folder_for_test(FEATURE, cx));
    let feature = PathBuf::from(FEATURE);
    type Way = (
        &'static str,
        Box<dyn Fn(&mut Workspace, &mut Window, &mut Context<Workspace>)>,
    );
    let row = feature.clone();
    let (notified, switched) = (feature.clone(), feature.clone());
    let (tab, pane) = (there.id.uuid(), there.focused_session_id.uuid());
    let ways: [Way; 5] = [
        (
            "row",
            Box::new(move |workspace, _, cx| {
                workspace
                    .sidebar
                    .update(cx, |sidebar, cx| sidebar.show_worktree_row(&row, cx));
            }),
        ),
        (
            "notification",
            Box::new(move |workspace, _, cx| {
                workspace.show_worktree(&notified, cx);
            }),
        ),
        (
            "tab",
            Box::new(move |workspace, _, cx| {
                workspace.show_tab(tab, cx);
            }),
        ),
        (
            "pane",
            Box::new(move |workspace, _, cx| {
                workspace.show_pane(pane, cx);
            }),
        ),
        (
            "switcher",
            Box::new(move |workspace, window, cx| {
                let target = quick_switcher::SwitcherTarget::Worktree(switched.clone());
                assert_eq!(
                    workspace.choose_switcher_row(target, window, cx),
                    SwitcherChoice::WorktreeNotReady(switched.clone())
                );
            }),
        ),
    ];

    for (way, go) in ways {
        window
            .update(&mut cx, |workspace, window, cx| go(workspace, window, cx))
            .unwrap();
        cx.run_until_parked();

        assert_eq!(
            selected_worktree_of(&mut cx),
            Some(PathBuf::from(REPOSITORY)),
            "{way}"
        );
        let (title, message) = cx.pending_prompt().unwrap_or_else(|| panic!("{way}"));
        assert_eq!(title, "Worktree directory is missing", "{way}");
        assert!(message.contains(FEATURE), "{way}: {message}");
        cx.simulate_prompt_answer("OK");
        cx.run_until_parked();
    }
}

#[test]
fn a_folder_that_does_not_answer_in_a_second_is_refused_and_not_asked_again_until_it_does() {
    let (_folder, mut store) = store_with_one_project();
    store.select_worktree(Some(Path::new(REPOSITORY)));
    let (mut cx, window) = window_over(store);
    let (wake, waking) = tokio::sync::watch::channel(false);
    let asked = std::rc::Rc::new(std::cell::Cell::new(0));
    let counted = asked.clone();
    cx.update(|cx| {
        answer_folder_checks_for_test(
            move |_| {
                counted.set(counted.get() + 1);
                let mut waking = waking.clone();
                Box::pin(async move { waking.wait_for(|is_awake| *is_awake).await.is_ok() })
            },
            cx,
        );
    });
    let click = |cx: &mut TestAppContext| {
        window
            .update(cx, |workspace, _, cx| {
                workspace.sidebar.update(cx, |sidebar, cx| {
                    sidebar.show_worktree_row(&PathBuf::from(FEATURE), cx);
                });
            })
            .unwrap();
        cx.run_until_parked();
    };

    for _ in 0..2 {
        click(&mut cx);
        let (title, _) = cx.pending_prompt().unwrap();
        assert_eq!(title, "Worktree directory is not answering");
        cx.simulate_prompt_answer("OK");
        cx.run_until_parked();
    }
    assert_eq!(asked.get(), 1);

    wake.send(true).unwrap();
    cx.run_until_parked();
    click(&mut cx);

    assert_eq!(asked.get(), 2);
    assert_eq!(selected_worktree_of(&mut cx), Some(PathBuf::from(FEATURE)));
}
