use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use gpui::{TestAppContext, WindowHandle};
use multishell_core::model::worktree::Worktree;
use multishell_core::store::{StateFile, WorkspaceStore};
use multishell_daemon::{
    LinkOpening, SessionState, SessionSummary, SessionUpdate, StateDetail, StateNews,
    WorktreeStateEvent, WorktreeStatus,
};
use tempfile::TempDir;

use super::*;
use crate::appearance::ui_font_family;
use crate::metrics::{DEFAULT_UI_FONT_SIZE, Metrics};
use crate::platform::default_application_opens_for_test;
use crate::tabs::PanePlace;
use crate::terminal::{TerminalPaneEvent, take_asked_links_for_test};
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

struct PointedLink {
    _state_folder: TempDir,
    window: WindowHandle<Workspace>,
    visual: gpui::VisualTestContext,
    terminal: gpui::Entity<crate::terminal::TerminalPane>,
    session: SessionId,
    position: gpui::Point<gpui::Pixels>,
}

impl PointedLink {
    fn under_the_pointer() -> PointedLink {
        let (folder, mut store) = store_with_one_project();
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
        let first_rows = "https://example.com\r\n".repeat(3);
        terminal.update(&mut visual, |pane, cx| pane.print_for_test(&first_rows, cx));
        visual.run_until_parked();
        let bounds = visual.debug_bounds(crate::terminal::PANE_SELECTOR).unwrap();
        let in_second_row = bounds.origin + gpui::point(px(40.0), px(24.0));
        visual.simulate_mouse_move(in_second_row, None, gpui::Modifiers::none());
        PointedLink {
            _state_folder: folder,
            window,
            visual,
            terminal,
            session: pane,
            position: in_second_row,
        }
    }

    fn hold_link_key(&mut self) {
        let link_key = self
            .visual
            .update(|_, cx| gpui::Modifiers::secondary_key(cx));
        self.visual.simulate_modifiers_change(link_key);
    }

    fn is_shown(&self) -> bool {
        self.terminal
            .read_with(&self.visual, |pane, _| pane.shows_link_for_test())
    }
}

#[test]
fn the_link_key_held_while_the_keyboard_is_elsewhere_shows_the_link_under_a_still_pointer() {
    let mut link = PointedLink::under_the_pointer();
    link.window
        .update(&mut link.visual.cx, |workspace, window, cx| {
            let sidebar = workspace.sidebar.clone();
            sidebar.update(cx, |sidebar, cx| sidebar.filter_projects(window, cx));
        })
        .unwrap();
    link.visual.simulate_input("a");

    link.hold_link_key();
    let while_held = link.is_shown();
    link.visual
        .simulate_modifiers_change(gpui::Modifiers::none());

    assert_eq!((while_held, link.is_shown()), (true, false));
}

#[test]
fn a_link_answered_after_its_pane_closed_opens_nothing() {
    let mut link = PointedLink::under_the_pointer();
    let folders = "/srv/docs\r\n".repeat(3);
    link.terminal.update(&mut link.visual, |pane, cx| {
        pane.print_for_test(&folders, cx);
    });
    link.hold_link_key();
    let link_key = link
        .visual
        .update(|_, cx| gpui::Modifiers::secondary_key(cx));
    link.visual.simulate_click(link.position, link_key);
    let PointedLink {
        _state_folder,
        mut visual,
        terminal,
        session,
        ..
    } = link;
    let asked = visual.update(|_, cx| take_asked_links_for_test(cx).remove(0));

    drop(terminal);
    visual.update(|_, cx| change(cx, |store| store.close_session(session)));
    visual.run_until_parked();
    let opening = LinkOpening::DefaultApplication {
        target: PathBuf::from("/srv/docs"),
    };
    asked.answer.send(opening).unwrap();
    visual.run_until_parked();

    assert!(visual.read(default_application_opens_for_test).is_empty());
}

#[test]
fn a_link_beneath_an_open_sheet_is_not_shown_though_the_last_input_was_typing() {
    let mut link = PointedLink::under_the_pointer();
    link.window
        .update(&mut link.visual.cx, |workspace, window, cx| {
            workspace.open_remote_project_sheet(window, cx);
        })
        .unwrap();
    link.visual.simulate_input("a");

    link.hold_link_key();

    assert!(!link.is_shown());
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

fn clicked_file(path: &str, line: Option<usize>) -> ClickedFile {
    ClickedFile {
        host: None,
        path: PathBuf::from("/printed/name"),
        resolved_path: PathBuf::from(path),
        line,
        column: None,
    }
}

#[test]
fn a_clicked_file_opens_in_a_tab_at_its_line_in_the_worktree_holding_it() {
    let (_folder, mut store) = store_with_one_project();
    store.select_worktree(Some(Path::new(REPOSITORY)));
    let (mut cx, window) = window_over(store);
    cx.run_until_parked();

    let file = clicked_file("/repos/feature/src/a.rs", Some(12));
    assert!(cx.update(|cx| open_clicked_file(file, cx)));

    let feature = PathBuf::from(FEATURE);
    let (selected, tab) = cx.update(|cx| {
        let saved = saved_workspace(cx).unwrap();
        (
            saved.selected_worktree_id.clone(),
            saved.file_tabs[0].clone(),
        )
    });
    assert_eq!(selected.as_ref(), Some(&feature));
    assert_eq!(
        (tab.worktree_id, tab.path.as_str()),
        (feature.clone(), "src/a.rs")
    );
    let line = window
        .update(&mut cx, |workspace, _, cx| {
            let area = workspace.tab_area_of(&feature, cx).unwrap();
            let view = area.read(cx).file_tab(tab.id).unwrap();
            view.read(cx).line_to_show_for_test()
        })
        .unwrap();
    assert_eq!(line, Some(12));
}

#[test]
fn a_clicked_file_in_no_worktree_opens_no_tab() {
    let (_folder, store) = store_with_one_project();
    let (cx, _window) = window_over(store);

    assert!(!cx.update(|cx| open_clicked_file(clicked_file("/etc/hosts", None), cx)));

    assert!(cx.update(|cx| saved_workspace(cx).unwrap().file_tabs.is_empty()));
}

#[test]
fn panes_that_cannot_start_close_and_the_first_one_says_why() {
    let (_folder, mut store) = store_with_one_project();
    let worktree = Path::new(REPOSITORY);
    let sessions: Vec<SessionId> = (0..2)
        .map(|_| {
            store
                .open_tab(worktree, None, None)
                .unwrap()
                .focused_session_id
        })
        .collect();
    store.select_worktree(Some(worktree));
    let (mut cx, window) = window_over(store);
    cx.run_until_parked();
    let cannot_start = |cx: &mut TestAppContext, session: SessionId, reason: &str| {
        let pane = window
            .update(cx, |workspace, _, cx| {
                workspace.panes().read(cx).pane(session).unwrap().clone()
            })
            .unwrap();
        let event = TerminalPaneEvent::CouldNotStart(reason.to_owned());
        pane.update(cx, |_, cx| cx.emit(event));
    };

    cannot_start(&mut cx, sessions[0], "no ptys left");
    cannot_start(&mut cx, sessions[1], "none again");
    cx.run_until_parked();

    let left = cx.update(|cx| saved_workspace(cx).unwrap().sessions.len());
    assert_eq!(left, 0);
    let (_, message) = cx.pending_prompt().unwrap();
    assert!(message.contains("no ptys left"), "{message}");
    cx.simulate_prompt_answer("OK");
    cx.run_until_parked();
    assert!(!cx.has_pending_prompt());
}
