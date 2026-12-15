use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use gpui::{TestAppContext, WindowHandle};
use multishell_core::model::worktree::Worktree;
use multishell_core::shared::editors::FilePlace;
use multishell_core::store::{StateFile, WorkspaceStore};
use multishell_daemon::{
    EditorRun, EditorRunFailure, SessionExit, SessionState, SessionSummary, SessionUpdate,
    StateDetail, StateNews, WorktreeStateEvent, WorktreeStatus,
};
use tempfile::TempDir;

use super::*;
use crate::appearance::ui_font_family;
use crate::editor_detection::{EditorDetection, set_known_editors_for_test};
use crate::editor_launch::{
    editor_runs_for_test, fail_editor_runs_for_test, open_file_in_editor, open_worktree_in_editor,
};
use crate::metrics::{DEFAULT_UI_FONT_SIZE, Metrics};
use crate::platform::application_opens_for_test;
use crate::tabs::PanePlace;
use crate::theme::default_theme;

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

fn store_with_one_project() -> (TempDir, WorkspaceStore) {
    let folder = tempfile::tempdir().unwrap();
    let (mut store, _) =
        WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
    store.add_project(Path::new(REPOSITORY), None);
    store.replace_worktrees(listed(true), Path::new(REPOSITORY), &BTreeSet::new());
    (folder, store)
}

fn window_over(store: WorkspaceStore) -> (TestAppContext, WindowHandle<Workspace>) {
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

fn window_with_editor(
    editor: Option<&str>,
    on_path: &[&str],
    applications: &'static [&'static str],
) -> (TempDir, TestAppContext) {
    let (folder, mut store) = store_with_one_project();
    store.set_preferred_editor(editor);
    let (cx, _window) = window_over(store);
    let on_path: Vec<String> = on_path.iter().map(|id| (*id).to_owned()).collect();
    cx.update(|cx| {
        let detection = EditorDetection::new(&on_path, |bundle| applications.contains(&bundle));
        set_known_editors_for_test(detection, cx);
    });
    (folder, cx)
}

fn open_the_feature_in_the_editor(cx: &mut TestAppContext) {
    cx.update(|cx| open_worktree_in_editor(&PathBuf::from(FEATURE), cx));
    cx.run_until_parked();
}

#[test]
fn an_installed_application_is_handed_the_worktrees_folder_and_no_tab_opens() {
    let (_folder, mut cx) = window_with_editor(Some("zed"), &["zed"], &["dev.zed.Zed"]);

    open_the_feature_in_the_editor(&mut cx);

    cx.update(|cx| {
        assert_eq!(
            application_opens_for_test(cx),
            [("dev.zed.Zed", PathBuf::from(FEATURE))]
        );
        assert_eq!(editor_runs_for_test(cx), []);
        assert!(saved_workspace(cx).unwrap().tabs.is_empty());
    });
    assert_eq!(cx.pending_prompt(), None);
}

#[test]
fn an_editors_command_runs_in_the_worktree_under_the_projects_shell() {
    let (_folder, mut cx) = window_with_editor(Some("vscode"), &["vscode"], &[]);
    cx.update(|cx| {
        crate::workspace_state::change(cx, |store| {
            store.set_preferred_shell(Some("/bin/bash"));
            let mut settings = store.workspace().projects[0].settings.clone();
            settings.preferred_shell_id = Some("/opt/homebrew/bin/fish".to_owned());
            store.set_project_settings(&PathBuf::from(REPOSITORY), settings);
        });
    });

    open_the_feature_in_the_editor(&mut cx);

    cx.update(|cx| {
        assert_eq!(
            editor_runs_for_test(cx),
            [EditorRun {
                editor: "vscode".to_owned(),
                target: PathBuf::from(FEATURE),
                place: None,
                directory: PathBuf::from(FEATURE),
                shell: Some(PathBuf::from("/opt/homebrew/bin/fish")),
            }]
        );
    });
    assert_eq!(cx.pending_prompt(), None);
}

fn open_a_file_of_the_feature(place: Option<FilePlace>, cx: &mut TestAppContext) -> PathBuf {
    let file = Path::new(FEATURE).join("src/a b.rs");
    cx.update(|cx| open_file_in_editor(&PathBuf::from(FEATURE), &file, place, cx));
    cx.run_until_parked();
    file
}

#[test]
fn a_file_with_no_editor_chosen_opens_as_text_with_no_alert() {
    let (_folder, mut cx) = window_with_editor(None, &["vscode"], &[]);

    let file = open_a_file_of_the_feature(None, &mut cx);

    assert_eq!(
        cx.update(|cx| crate::platform::text_editor_opens_for_test(cx)),
        [file]
    );
    assert_eq!(cx.pending_prompt(), None);
}

#[test]
fn a_files_line_goes_to_the_editors_command_run_in_the_files_worktree() {
    let (_folder, mut cx) = window_with_editor(Some("zed"), &["zed"], &["dev.zed.Zed"]);
    let place = FilePlace {
        line: 12,
        column: Some(5),
    };

    let file = open_a_file_of_the_feature(Some(place), &mut cx);

    cx.update(|cx| {
        assert_eq!(
            editor_runs_for_test(cx),
            [EditorRun {
                editor: "zed".to_owned(),
                target: file,
                place: Some(place),
                directory: PathBuf::from(FEATURE),
                shell: None,
            }]
        );
        assert_eq!(application_opens_for_test(cx), []);
    });
}

#[test]
fn a_terminal_editors_file_is_a_tab_of_its_worktree_brought_into_view() {
    let (_folder, mut cx) = window_with_editor(Some("helix"), &["helix"], &[]);

    let file = open_a_file_of_the_feature(None, &mut cx);

    cx.update(|cx| {
        let workspace = saved_workspace(cx).unwrap();
        let tab = workspace.tabs_in(Path::new(FEATURE)).next().unwrap();
        let session = workspace.session(tab.focused_session_id).unwrap();
        assert_eq!(session.title, "Helix");
        assert_eq!(
            session.command,
            Some(vec!["hx".to_owned(), file.display().to_string()])
        );
        assert_eq!(
            workspace.selected_worktree_id.as_deref(),
            Some(Path::new(FEATURE))
        );
    });
}

#[test]
fn a_terminal_editor_opens_as_a_tab_of_its_worktree_brought_into_view_past_the_board() {
    let (_folder, mut cx) = window_with_editor(Some("nvim"), &["nvim"], &[]);
    cx.update(|cx| {
        change(cx, |store| {
            store.select_worktree(Some(Path::new(REPOSITORY)))
        });
        agents::set_board_shown(true, cx);
    });

    open_the_feature_in_the_editor(&mut cx);

    cx.update(|cx| {
        let workspace = saved_workspace(cx).unwrap();
        assert_eq!(workspace.tabs_in(Path::new(FEATURE)).count(), 1);
        let tab = workspace.tabs_in(Path::new(FEATURE)).next().unwrap();
        let session = workspace.session(tab.focused_session_id).unwrap();
        assert_eq!(session.title, "Neovim");
        assert_eq!(
            session.command,
            Some(vec!["nvim".to_owned(), ".".to_owned()])
        );
        assert_eq!(
            workspace.selected_worktree_id.as_deref(),
            Some(Path::new(FEATURE))
        );
        assert!(!agents::is_board_shown(cx));
        assert_eq!(editor_runs_for_test(cx), []);
    });
    assert_eq!(cx.pending_prompt(), None);
}

#[test]
fn the_custom_commands_tab_reads_the_path_from_a_variable_its_pane_is_given() {
    let (_folder, mut cx) = window_with_editor(Some("custom"), &[], &[]);
    cx.update(|cx| change(cx, |store| store.set_custom_editor_command("my-editor")));

    open_the_feature_in_the_editor(&mut cx);

    cx.update(|cx| {
        let workspace = saved_workspace(cx).unwrap();
        let tab = workspace.tabs_in(Path::new(FEATURE)).next().unwrap();
        let session = workspace.session(tab.focused_session_id).unwrap();
        assert_eq!(session.title, "my-editor");
        assert_eq!(
            session.command,
            Some(vec![
                "eval".to_owned(),
                r#"my-editor "$MULTISHELL_WORKTREE_PATH""#.to_owned()
            ])
        );
        let worktree = workspace.worktree(Path::new(FEATURE)).unwrap();
        let home = crate::worktrees::shell_home(workspace, worktree);
        assert!(
            home.environment
                .contains(&("MULTISHELL_WORKTREE_PATH".to_owned(), FEATURE.to_owned()))
        );
    });
}

#[test]
fn a_custom_editor_with_no_command_written_says_where_to_type_one() {
    let (_folder, mut cx) = window_with_editor(Some("custom"), &[], &[]);

    open_the_feature_in_the_editor(&mut cx);

    assert_eq!(
        cx.pending_prompt(),
        Some((
            "No editor command".to_owned(),
            "Type the command in Settings > General, with {path} for the worktree.".to_owned()
        ))
    );
    cx.update(|cx| assert!(saved_workspace(cx).unwrap().tabs.is_empty()));
}

#[test]
fn a_worktree_opened_with_no_editor_chosen_or_installed_says_so() {
    let (_folder, mut cx) = window_with_editor(None, &["vscode"], &[]);
    open_the_feature_in_the_editor(&mut cx);
    let none_chosen = cx.pending_prompt().unwrap();

    let (_folder, mut cx) = window_with_editor(Some("vscode"), &[], &[]);
    open_the_feature_in_the_editor(&mut cx);
    let not_installed = cx.pending_prompt().unwrap();

    assert_eq!(
        none_chosen,
        (
            "No editor chosen".to_owned(),
            "Pick a preferred editor in Settings > General.".to_owned()
        )
    );
    assert_eq!(not_installed.0, "Visual Studio Code is not installed");
    assert!(
        not_installed
            .1
            .starts_with("Install Visual Studio Code, or")
    );
}

#[test]
fn an_editors_command_that_fails_is_named_in_an_alert_with_how_it_ended() {
    let (_folder, mut cx) = window_with_editor(Some("vscode"), &["vscode"], &[]);
    cx.update(|cx| {
        fail_editor_runs_for_test(EditorRunFailure::Ended(SessionExit::Code(127)), cx);
    });

    open_the_feature_in_the_editor(&mut cx);

    assert_eq!(
        cx.pending_prompt(),
        Some((
            "Visual Studio Code failed".to_owned(),
            "Exit status 127.".to_owned()
        ))
    );
}

#[test]
fn a_worktree_being_removed_is_not_opened_in_the_editor() {
    let (_folder, mut cx) = window_with_editor(Some("zed"), &[], &["dev.zed.Zed"]);
    cx.update(|cx| {
        crate::worktrees::begin_removal_for_test(
            Path::new(FEATURE),
            &PathBuf::from(REPOSITORY),
            cx,
        );
    });

    open_the_feature_in_the_editor(&mut cx);

    cx.update(|cx| assert_eq!(application_opens_for_test(cx), []));
}
