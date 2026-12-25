#[cfg(target_os = "macos")]
mod activating_clicks;
mod background_output;
mod board_cards;
mod closing_and_quitting;
mod covered_panes;
mod early_exits;
mod field_colors;
mod find_bars;
mod git_reads_behind;
mod keyboard_navigation;
mod lit_buttons;
mod moving_glyphs;
mod no_selection;
mod notifications;
mod pane_keyboard;
mod presentations;
mod quick_stats;
#[cfg(target_os = "macos")]
mod rendered_pages;
mod screen_reader;
mod splits_and_drags;
mod status_bursts;
mod switcher_files;
mod switcher_panel;
mod tab_drags;
mod tab_renames;
mod tab_strip_drawing;
mod trust_question;
mod turning_to_worktrees;
mod unsafe_paste;
mod window_keybinds;
mod worktree_menu;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{MouseButton, MouseDownEvent, TestAppContext, WindowHandle};
use multishell_core::integrations::editors::FilePlace;
use multishell_core::model::review_comment::{DiffSide, ReviewComment};
use multishell_core::model::settings::ChangeScope;
use multishell_core::model::tabs::FileTab;
use multishell_core::model::worktree::Worktree;
use multishell_core::shared::layout::{SplitAxis, TabPlacement};
use multishell_core::store::{StateFile, WorkspaceStore};
use multishell_daemon::{
    EditorRun, EditorRunFailure, HostAgents, LinkOpening, SessionState, SessionSummary,
    SessionUpdate, StateDetail, StateNews, WorktreeStateEvent,
};
use multishell_git::WorktreeStatus;
use multishell_platform::{
    application_opens_for_test, beeps_for_test, count_title_bar_double_clicks_for_test,
    default_application_opens_for_test,
};
use multishell_subprocess::program_exit::ProgramExit;
use multishell_ui::appearance::set_default_appearance_for_test;
use tempfile::TempDir;

use super::*;
use crate::alert_words::terminal_not_started;
use crate::detail_cover::uncover_detail;
use crate::editor_detection::{EditorDetection, set_known_editors_for_test};
use crate::editor_launch::{
    editor_runs_for_test, fail_editor_runs_for_test, open_file_in_editor, open_worktree_in_editor,
};
use crate::git_state;
use crate::quick_switcher::{QuickSwitcherEvent, SwitcherTarget};
use crate::sidebar::sidebar_width_range;
use crate::tabs::PanePlace;
use crate::terminal::{TerminalPaneEvent, take_asked_links_for_test};
use crate::workspace_state::change;
use crate::worktrees::{answer_folder_checks_for_test, lose_folder_for_test};

const REPOSITORY: &str = "/repos/demo";
const FEATURE: &str = "/repos/feature";

fn listed(with_feature: bool) -> Vec<Worktree> {
    let repository = &ProjectId::new(REPOSITORY);
    let mut worktrees = vec![Worktree::new(
        repository,
        repository.clone(),
        "main".to_owned(),
    )];
    if with_feature {
        worktrees.push(Worktree::new(
            Path::new(FEATURE),
            repository.clone(),
            "feat".to_owned(),
        ));
    }
    worktrees
}

pub(crate) fn store_with_one_project() -> (TempDir, WorkspaceStore) {
    store_with_a_project_on(None)
}

pub(crate) fn store_with_a_project_on(host: Option<&str>) -> (TempDir, WorkspaceStore) {
    let folder = tempfile::tempdir().unwrap();
    let (mut store, _) =
        WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
    store.add_project(Path::new(REPOSITORY), host);
    store.replace_worktrees(listed(true), &ProjectId::new(REPOSITORY), &BTreeSet::new());
    (folder, store)
}

pub(crate) fn window_over(store: WorkspaceStore) -> (TestAppContext, WindowHandle<Workspace>) {
    let mut cx = TestAppContext::single();
    let window = open_window_over(store, &mut cx);
    (cx, window)
}

fn open_window_over(store: WorkspaceStore, cx: &mut TestAppContext) -> WindowHandle<Workspace> {
    cx.update(|cx| crate::workspace_state::set_store_for_test(store, cx));
    show_window_in(cx)
}

/// Over the store `cx` already has.
pub(crate) fn show_window_in(cx: &mut TestAppContext) -> WindowHandle<Workspace> {
    show_window_with_home(tempfile::tempdir().unwrap().path(), cx)
}

/// Its terminals read Ghostty's configuration under `home`.
fn show_window_with_home(home: &Path, cx: &mut TestAppContext) -> WindowHandle<Workspace> {
    cx.update(|cx| {
        crate::terminal::init_for_test(home, cx);
        cx.set_global(crate::app::control_words());
        set_default_appearance_for_test(cx);
    });
    cx.add_window(Workspace::new)
}

#[test]
fn showing_a_pane_in_a_collapsed_project_expands_it() {
    let (_folder, mut store) = store_with_one_project();
    let pane = store
        .open_tab(&WorktreeId::new(REPOSITORY), None, None)
        .unwrap()
        .focused_session_id;
    store.set_expanded(&ProjectId::new(REPOSITORY), false);
    let (mut cx, window) = window_over(store);

    window
        .update(&mut cx, |workspace, _, cx| {
            workspace.show_pane(pane, cx).alert_if_refused(cx);
        })
        .unwrap();

    let is_expanded = cx.update(|cx| saved_workspace(cx).unwrap().projects[0].is_expanded);
    assert!(is_expanded);
}

#[test]
fn a_cards_git_counts_follow_a_status_that_arrives_after_the_board_was_built() {
    let (_folder, mut store) = store_with_one_project();
    store
        .open_tab(&WorktreeId::new(REPOSITORY), None, None)
        .unwrap();
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
    store.set_shows_all_terminals(true);
    let (mut cx, window) = window_over(store);
    cx.run_until_parked();
    window
        .update(&mut cx, |workspace, _, cx| workspace.update_board(cx))
        .unwrap();
    let status = WorktreeStatus {
        insertions: 12,
        ..Default::default()
    };

    cx.update(|cx| {
        crate::git_state::hear_status_for_test(WorktreeId::new(REPOSITORY), status.clone(), cx);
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
            store.replace_worktrees(listed(false), &ProjectId::new(REPOSITORY), &BTreeSet::new());
        });
    });
    cx.run_until_parked();
    cx.update(|cx| {
        change(cx, |store| {
            store.replace_worktrees(listed(true), &ProjectId::new(REPOSITORY), &BTreeSet::new());
        });
    });
    cx.run_until_parked();

    let state = cx.update(|cx| agents::worktree_state(&WorktreeId::new(FEATURE), cx));
    assert_eq!(state, None);
}

#[test]
fn an_auto_rename_failure_goes_with_its_worktree() {
    let (_folder, store) = store_with_one_project();
    let (cx, _window) = window_over(store);

    cx.update(|cx| {
        crate::worktrees::set_auto_rename_state_for_test(
            &WorktreeId::new(FEATURE),
            crate::worktrees::AutoRenameState::Failed("no name".to_owned()),
            cx,
        );
        change(cx, |store| {
            store.replace_worktrees(listed(false), &ProjectId::new(REPOSITORY), &BTreeSet::new());
        });
    });
    cx.run_until_parked();

    let state =
        cx.update(|cx| crate::worktrees::auto_rename_state(&WorktreeId::new(FEATURE), cx).cloned());
    assert_eq!(state, None);
}

#[test]
fn a_finish_after_a_run_in_one_batch_does_not_keep_the_earlier_finishs_runtime() {
    let (_folder, mut store) = store_with_one_project();
    let pane = store
        .open_tab(&WorktreeId::new(REPOSITORY), None, None)
        .unwrap()
        .focused_session_id;
    store.set_shows_all_terminals(true);
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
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
                duration: Some(Duration::from_secs(180)),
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
            workspace.update_board(cx);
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
    let worktree = WorktreeId::new(REPOSITORY);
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
    let other = &ProjectId::new(OTHER);
    let other_worktrees = vec![
        Worktree::new(other, other.clone(), "main".to_owned()),
        Worktree::new(
            Path::new("/repos/other-fix"),
            other.clone(),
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

    let order: Vec<ProjectId> = visual.update(|_, cx| {
        saved_workspace(cx)
            .unwrap()
            .projects
            .iter()
            .map(|project| project.id().clone())
            .collect()
    });
    assert_eq!(order, [OTHER, REPOSITORY].map(ProjectId::new));
}

#[test]
fn clicking_into_the_rename_field_of_an_unselected_worktree_keeps_it_open() {
    let (_folder, mut store) = store_with_one_project();
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
    let (mut cx, window) = window_over(store);
    cx.run_until_parked();
    let feature = WorktreeId::new(FEATURE);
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

    let renaming = sidebar.read_with(&visual, |sidebar, _| {
        sidebar.worktree_being_named().cloned()
    });
    assert_eq!(renaming, Some(WorktreeId::new(&feature)));
    let selected = visual.update(|_, cx| saved_workspace(cx).unwrap().selected_worktree_id.clone());
    assert_eq!(selected, Some(WorktreeId::new(REPOSITORY)));
}

#[test]
fn the_mouses_back_and_forward_buttons_reach_a_pane() {
    let (_folder, mut store) = store_with_one_project();
    let pane = store
        .open_tab(&WorktreeId::new(REPOSITORY), None, None)
        .unwrap()
        .focused_session_id;
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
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
    session: PaneId,
    position: gpui::Point<gpui::Pixels>,
}

impl PointedLink {
    fn under_the_pointer() -> PointedLink {
        let (folder, mut store) = store_with_one_project();
        let pane = store
            .open_tab(&WorktreeId::new(REPOSITORY), None, None)
            .unwrap()
            .focused_session_id;
        store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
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
        .open_tab(&WorktreeId::new(REPOSITORY), None, None)
        .unwrap()
        .focused_session_id;
    store
        .open_tab(&WorktreeId::new(FEATURE), None, None)
        .unwrap();
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
    let (mut cx, window) = window_over(store);
    cx.run_until_parked();
    let place = |cx: &mut TestAppContext| {
        window
            .update(cx, |workspace, _, cx| workspace.place_of_pane(pane, cx))
            .unwrap()
    };
    assert!(matches!(place(&mut cx), PanePlace::Shown(Some(_))));

    cx.update(|cx| {
        change(cx, |store| {
            store.select_worktree(Some(&WorktreeId::new(FEATURE)))
        })
    });
    cx.run_until_parked();

    assert!(matches!(place(&mut cx), PanePlace::OffScreen));
}

#[test]
fn a_pane_hidden_mid_drag_takes_the_release_when_the_pointer_comes_back() {
    let (_folder, mut store) = store_with_one_project();
    let pane = store
        .open_tab(&WorktreeId::new(REPOSITORY), None, None)
        .unwrap()
        .focused_session_id;
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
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
    visual.update(|_, cx| {
        change(cx, |store| {
            store.select_worktree(Some(&WorktreeId::new(FEATURE)))
        })
    });
    visual.run_until_parked();
    visual.simulate_mouse_up(bounds.center(), left, gpui::Modifiers::none());
    visual.update(|_, cx| {
        change(cx, |store| {
            store.select_worktree(Some(&WorktreeId::new(REPOSITORY)))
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
        .open_tab(&WorktreeId::new(REPOSITORY), None, None)
        .unwrap()
        .focused_session_id;
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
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
fn a_keybind_for_every_pane_acts_in_all_but_opens_one_find_bar() {
    let (_folder, mut store) = store_with_one_project();
    let mut open = || {
        let tab = store
            .open_tab(&WorktreeId::new(REPOSITORY), None, None)
            .unwrap();
        tab.focused_session_id
    };
    let (behind, in_front) = (open(), open());
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
    let (mut cx, window) = window_over(store);
    cx.run_until_parked();
    let panes = window
        .update(&mut cx, |workspace, window, cx| {
            window.activate_window();
            let panes = workspace.panes().read(cx);
            let panes = [behind, in_front].map(|id| panes.pane(id).unwrap().clone());
            window.focus(&panes[1].focus_handle(cx), cx);
            panes
        })
        .unwrap();
    cx.run_until_parked();
    cx.update(|cx| {
        crate::terminal::change_settings_for_test(
            |settings| {
                for keybind in ["all:ctrl+b=toggle_mouse_reporting", "chain=start_search"] {
                    settings.keybinds.apply(keybind).unwrap();
                }
            },
            cx,
        );
    });
    cx.run_until_parked();

    cx.simulate_keystrokes(window.into(), "ctrl-b");

    let reporting = panes
        .each_ref()
        .map(|pane| pane.read_with(&cx, |pane, _| pane.reports_mouse_for_test()));
    assert_eq!(reporting, [false, false]);
    let finding = panes
        .each_ref()
        .map(|pane| pane.update(&mut cx, |pane, _| pane.find_bar_report().is_some()));
    assert_eq!(finding, [false, true]);
}

#[test]
fn showing_a_pane_in_a_hidden_worktree_opens_the_hidden_section() {
    let (_folder, mut store) = store_with_one_project();
    let pane = store
        .open_tab(&WorktreeId::new(FEATURE), None, None)
        .unwrap()
        .focused_session_id;
    store.set_hidden(&WorktreeId::new(FEATURE), true);
    let (mut cx, window) = window_over(store);
    let sidebar = window
        .update(&mut cx, |workspace, _, _| workspace.sidebar.clone())
        .unwrap();
    let listed = sidebar.read_with(&cx, |sidebar, cx| sidebar.listed_for_test(cx));
    assert_eq!(listed, [WorktreeId::new(REPOSITORY)]);

    window
        .update(&mut cx, |workspace, _, cx| {
            workspace.show_pane(pane, cx).alert_if_refused(cx);
        })
        .unwrap();

    let listed = sidebar.read_with(&cx, |sidebar, cx| sidebar.listed_for_test(cx));
    assert_eq!(listed, [REPOSITORY, FEATURE].map(WorktreeId::new));
}

#[test]
fn showing_a_tab_in_a_collapsed_project_expands_it() {
    let (_folder, mut store) = store_with_one_project();
    let tab = store
        .open_tab(&WorktreeId::new(FEATURE), None, None)
        .unwrap()
        .id;
    store.set_expanded(&ProjectId::new(REPOSITORY), false);
    let (mut cx, window) = window_over(store);

    window
        .update(&mut cx, |workspace, _, cx| {
            workspace.show_tab(tab, cx).alert_if_refused(cx);
        })
        .unwrap();

    assert!(cx.read(|cx| saved_workspace(cx).unwrap().projects[0].is_expanded));
}

#[test]
fn going_to_a_row_the_filter_lists_leaves_its_project_collapsed_once_the_filter_goes() {
    let (_folder, mut store) = store_with_one_project();
    let pane = store
        .open_tab(&WorktreeId::new(FEATURE), None, None)
        .unwrap()
        .focused_session_id;
    store.set_expanded(&ProjectId::new(REPOSITORY), false);
    let (mut cx, window) = window_over(store);
    let feature = WorktreeId::new(FEATURE);
    let repository = ProjectId::new(REPOSITORY);

    let sidebar = window
        .update(&mut cx, |workspace, _, _| workspace.sidebar.clone())
        .unwrap();
    let filter = |text: &str, cx: &mut TestAppContext| {
        window
            .update(cx, |_, window, cx| {
                sidebar.update(cx, |it, cx| it.set_filter_text(text, window, cx));
            })
            .unwrap();
    };
    let rows = |cx: &TestAppContext| sidebar.read_with(cx, |it, cx| it.listed_for_test(cx));

    for goes_there in ["pane", "worktree", "rename"] {
        filter("feat", &mut cx);
        sidebar.update(&mut cx, |it, cx| it.set_expanded(&repository, false, cx));
        assert!(rows(&cx).is_empty(), "{goes_there}");

        window
            .update(&mut cx, |workspace, window, cx| match goes_there {
                "pane" => workspace.show_pane(pane, cx).alert_if_refused(cx),
                "worktree" => workspace.show_worktree(&feature, cx).alert_if_refused(cx),
                _ => sidebar.update(cx, |it, cx| it.rename_for_test(&feature, window, cx)),
            })
            .unwrap();
        let text = sidebar.read_with(&cx, |it, _| it.filter_text_for_test().to_owned());
        assert_eq!(text, "feat", "{goes_there}");
        assert_eq!(rows(&cx), std::slice::from_ref(&feature), "{goes_there}");
        filter("", &mut cx);

        assert!(rows(&cx).is_empty(), "{goes_there}");
    }
}

#[test]
fn renaming_a_hidden_worktree_opens_all_that_hides_its_row_and_clears_only_a_filter_missing_it() {
    for (filter, is_expanded, filter_after) in [
        ("", true, ""),
        ("", false, ""),
        ("feat", true, "feat"),
        ("matches-no-row", true, ""),
    ] {
        let (_folder, mut store) = store_with_one_project();
        let (repository, feature) = (PathBuf::from(REPOSITORY), PathBuf::from(FEATURE));
        store.set_hidden(&WorktreeId::new(&feature), true);
        store.set_expanded(&ProjectId::new(&repository), is_expanded);
        let (mut cx, window) = window_over(store);

        let mut in_sidebar = |change: &dyn Fn(&mut Sidebar, &mut Window, &mut Context<Sidebar>)| {
            let sidebar = window
                .update(&mut cx, |workspace, window, cx| {
                    let sidebar = workspace.sidebar.clone();
                    sidebar.update(cx, |sidebar, cx| change(sidebar, window, cx));
                    sidebar
                })
                .unwrap();
            sidebar.read_with(&cx, |sidebar, cx| {
                let is_listed = sidebar
                    .listed_for_test(cx)
                    .contains(&WorktreeId::new(&feature));
                (is_listed, sidebar.filter_text_for_test().to_owned())
            })
        };

        let filtered = in_sidebar(&|sidebar, window, cx| {
            sidebar.set_filter_text(filter, window, cx);
        });
        assert_eq!(filtered, (false, filter.to_owned()));
        let renaming = in_sidebar(&|sidebar, window, cx| {
            sidebar.rename_for_test(&WorktreeId::new(&feature), window, cx);
        });
        assert_eq!(renaming, (true, filter_after.to_owned()), "{is_expanded}");
    }
}

#[test]
fn a_project_removed_and_added_again_comes_back_with_its_hidden_section_collapsed() {
    let (_folder, store) = store_with_one_project();
    let (mut cx, window) = window_over(store);
    let repository = ProjectId::new(REPOSITORY);
    let sidebar = window
        .update(&mut cx, |workspace, _, _| workspace.sidebar.clone())
        .unwrap();
    let add_with_a_hidden_row = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            change(cx, |store| {
                store.add_project(Path::new(REPOSITORY), None);
                store.replace_worktrees(
                    listed(true),
                    &ProjectId::new(REPOSITORY),
                    &BTreeSet::new(),
                );
                store.set_hidden(&WorktreeId::new(FEATURE), true);
            });
        });
    };
    add_with_a_hidden_row(&mut cx);
    sidebar.update(&mut cx, |sidebar, cx| {
        sidebar.set_hidden_section_expanded(&repository, true, cx);
        assert_eq!(sidebar.listed_for_test(cx).len(), 2);
    });

    cx.update(|cx| crate::projects::remove_project(&repository, cx));
    add_with_a_hidden_row(&mut cx);

    let rows = sidebar.read_with(&cx, |sidebar, cx| sidebar.listed_for_test(cx));
    assert_eq!(rows, [WorktreeId::new(REPOSITORY)]);
}

#[test]
fn hiding_a_projects_first_worktree_collapses_its_hidden_section_and_ends_that_rows_rename() {
    let (_folder, mut store) = store_with_one_project();
    store.set_hidden(&WorktreeId::new(FEATURE), true);
    let (mut cx, window) = window_over(store);
    let feature = WorktreeId::new(FEATURE);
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
            let renamed = sidebar.worktree_being_named().cloned();
            (renamed, sidebar.listed_for_test(cx))
        })
    };
    let both = vec![WorktreeId::new(REPOSITORY), feature.clone()];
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
    assert_eq!(set_hidden(true), (None, vec![WorktreeId::new(REPOSITORY)]));
}

#[test]
fn typing_in_the_filter_narrows_the_rows_and_showing_a_pane_it_left_out_clears_it() {
    let (_folder, mut store) = store_with_one_project();
    let pane = store
        .open_tab(&WorktreeId::new(FEATURE), None, None)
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
    assert_eq!(listed, [WorktreeId::new(REPOSITORY)]);
    window
        .update(&mut visual, |workspace, _, cx| {
            workspace.show_pane(pane, cx).alert_if_refused(cx);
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
    store
        .open_tab(&WorktreeId::new(REPOSITORY), None, None)
        .unwrap();
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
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
        sidebar.show_worktree_row(&WorktreeId::new(REPOSITORY), cx);
    });
    visual.run_until_parked();

    let has_keyboard = window
        .update(&mut visual, |workspace, window, cx| {
            let area = workspace
                .tab_areas
                .get(&WorktreeId::new(REPOSITORY))
                .unwrap();
            area.focus_handle(cx).contains_focused(window, cx)
        })
        .unwrap();
    assert!(has_keyboard);
}

#[test]
fn a_helper_search_answers_for_the_worktree_it_asked_after_another_comes_into_view() {
    let (_folder, mut store) = store_with_one_project();
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
    let (mut cx, window) = window_over(store);
    cx.run_until_parked();
    let query = multishell_git::TextSearchQuery {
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
    cx.update(|cx| {
        change(cx, |store| {
            store.select_worktree(Some(&WorktreeId::new(FEATURE)))
        })
    });
    cx.run_until_parked();

    let in_view = window
        .update(&mut cx, |workspace, _, cx| {
            workspace.files_panel.read(cx).worktree().cloned()
        })
        .unwrap();
    assert_eq!(in_view, Some(WorktreeId::new(FEATURE)));
    assert_eq!(asked, WorktreeId::new(REPOSITORY));
    assert!(waiting.try_recv().is_ok());
}

fn status_with_insertions(insertions: usize) -> WorktreeStatus {
    WorktreeStatus {
        insertions,
        changed_files: 1,
        ..Default::default()
    }
}

#[test]
fn clicking_a_rows_git_badge_selects_it_and_opens_the_panel_on_its_modified_files() {
    let (_folder, mut store) = store_with_one_project();
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
    store.set_change_scope(ChangeScope::Branch);
    store.set_shows_files_panel(false);
    let (mut cx, window) = window_over(store);
    cx.update(|cx| {
        crate::git_state::hear_status_for_test(
            WorktreeId::new(FEATURE),
            status_with_insertions(12),
            cx,
        );
    });
    window
        .update(&mut cx, |_, window, _| window.activate_window())
        .unwrap();
    let mut visual = gpui::VisualTestContext::from_window(window.into(), &cx);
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
fn hear_feature_services(services: multishell_services::BranchServices, cx: &mut App) {
    let mut worktrees = saved_workspace(cx).unwrap().worktrees.clone();
    let feature = worktrees
        .iter_mut()
        .find(|it| it.folder() == Path::new(FEATURE))
        .unwrap();
    feature.branch = Some("feature".to_owned());
    crate::services::hear_branch_for_test(feature, services, cx);
    change(cx, |store| {
        store.replace_worktrees(worktrees, &ProjectId::new(REPOSITORY), &BTreeSet::new());
    });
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
    let (mut cx, window) = window_over(store);
    window
        .update(&mut cx, |_, window, _| window.activate_window())
        .unwrap();
    let mut visual = gpui::VisualTestContext::from_window(window.into(), &cx);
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
    let mut visual = gpui::VisualTestContext::from_window(window.into(), &cx);
    let mut is_drawn_during = |step| {
        visual.update(|_, cx| {
            crate::git_state::hear_status_for_test(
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
fn the_header_carries_the_panels_toggle_only_where_the_panel_could_show() {
    let (_folder, mut store) = store_with_one_project();
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
    store.set_shows_files_panel(false);
    let (cx, window) = window_over(store);
    let mut visual = gpui::VisualTestContext::from_window(window.into(), &cx);
    visual.run_until_parked();
    assert!(
        visual
            .debug_bounds(crate::files_panel::PANEL_TOGGLE_SELECTOR)
            .is_some()
    );

    visual.update(|_, cx| {
        crate::worktrees::begin_stage_for_test(
            &WorktreeId::new(REPOSITORY),
            &ProjectId::new(REPOSITORY),
            "main",
            crate::worktrees::Stage::PreDeleteHook,
            cx,
        );
    });
    visual.run_until_parked();

    assert_eq!(
        visual.debug_bounds(crate::files_panel::PANEL_TOGGLE_SELECTOR),
        None
    );
}

#[test]
fn clicking_the_git_badge_of_a_worktree_left_filtered_clears_its_filter() {
    let (_folder, mut store) = store_with_one_project();
    store.select_worktree(Some(&WorktreeId::new(FEATURE)));
    store.set_shows_files_panel(true);
    let (mut cx, window) = window_over(store);
    cx.update(|cx| {
        crate::git_state::hear_status_for_test(
            WorktreeId::new(FEATURE),
            status_with_insertions(12),
            cx,
        );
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
    let mut visual = gpui::VisualTestContext::from_window(window.into(), &cx);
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

#[test]
fn a_searched_files_find_bar_takes_the_keyboard_only_in_the_worktree_in_view() {
    let (_folder, mut store) = store_with_one_project();
    store
        .open_tab(&WorktreeId::new(REPOSITORY), None, None)
        .unwrap();
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
    let (mut cx, window) = window_over(store);
    cx.run_until_parked();
    let open_searched_file_then_type = |worktree: &str, cx: &mut TestAppContext| {
        let worktree = WorktreeId::new(worktree);
        let go_to = crate::files::GoTo {
            line: 3,
            found: Some(crate::files::LineMatch {
                text: "foo".to_owned(),
                column: 0,
            }),
        };
        window
            .update(cx, |workspace, window, cx| {
                window.activate_window();
                workspace.show_file_tab(&worktree, "b.txt", Some(go_to), window, cx);
            })
            .unwrap();
        cx.run_until_parked();
        let had_keyboard = window
            .update(cx, |workspace, window, cx| {
                let area = workspace
                    .tab_areas
                    .get(&WorktreeId::new(REPOSITORY))
                    .unwrap();
                area.focus_handle(cx).contains_focused(window, cx)
            })
            .unwrap();
        gpui::VisualTestContext::from_window(window.into(), cx).simulate_input("x");
        let find_text = window
            .update(cx, |workspace, _, cx| {
                let file_tabs = &saved_workspace(cx).unwrap().file_tabs;
                let is_searched = |tab: &&FileTab| tab.worktree_id == worktree;
                let tab = file_tabs.iter().find(is_searched).unwrap().id;
                let area = workspace.tab_areas.get(&worktree).unwrap().read(cx);
                let view = area.file_tab(tab).unwrap().read(cx);
                view.find_bar_report(cx).unwrap().text
            })
            .unwrap();
        (had_keyboard, find_text)
    };

    assert_eq!(
        open_searched_file_then_type(FEATURE, &mut cx),
        (true, "foo".to_owned())
    );
    assert_eq!(
        open_searched_file_then_type(REPOSITORY, &mut cx),
        (true, "foox".to_owned())
    );
}

#[test]
fn a_switcher_row_leading_nowhere_beeps_and_one_leading_to_a_worktree_does_not() {
    let (_folder, store) = store_with_one_project();
    let (mut cx, window) = window_over(store);
    let mut beeps_choosing = |target: SwitcherTarget| {
        let before = cx.read(beeps_for_test);
        window
            .update(&mut cx, |workspace, window, cx| {
                workspace.open_quick_switcher(SwitcherScope::All, window, cx);
                let (switcher, _) = workspace.quick_switcher.as_ref().unwrap();
                switcher.clone().update(cx, |_, cx| {
                    cx.emit(QuickSwitcherEvent::Chose(target));
                });
            })
            .unwrap();
        cx.run_until_parked();
        cx.read(beeps_for_test) - before
    };

    assert_eq!(
        beeps_choosing(SwitcherTarget::Worktree(WorktreeId::new("/gone"))),
        1
    );
    assert_eq!(
        beeps_choosing(SwitcherTarget::File {
            path: "a.txt".to_owned(),
            worktree: WorktreeId::new(FEATURE),
        }),
        1
    );
    assert_eq!(
        beeps_choosing(SwitcherTarget::Worktree(WorktreeId::new(FEATURE))),
        0
    );
}

#[test]
fn a_split_tabs_dot_shows_its_most_urgent_pane_and_not_only_the_focused_one() {
    let (_folder, mut store) = store_with_one_project();
    let tab = store
        .open_tab(&WorktreeId::new(REPOSITORY), None, None)
        .unwrap();
    let unfocused = store
        .split_pane(tab.focused_session_id, SplitAxis::Horizontal, None, false)
        .unwrap();
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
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
            })
            .unwrap();
        window
            .read_with(&cx, |workspace, cx| {
                workspace.panes().read(cx).state_of_tab(&tab)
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

fn window_with_no_tabs() -> (TempDir, TestAppContext, WindowHandle<Workspace>) {
    let (folder, mut store) = store_with_one_project();
    store.set_opens_terminal_on_select(false);
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
    let (cx, window) = window_over(store);
    cx.run_until_parked();
    (folder, cx, window)
}

fn hear_agents(installed: &[&str], cx: &mut App) {
    let agents = HostAgents {
        shell: PathBuf::from("/bin/zsh"),
        installed: installed.iter().map(|it| (*it).to_owned()).collect(),
        fallback_reason: None,
    };
    crate::agent_launch::hear_agents_for_test(None, agents, cx);
}

#[test]
fn a_worktree_with_no_tab_offers_each_agent_as_its_host_answers() {
    let (_folder, cx, window) = window_with_no_tabs();
    let mut visual = gpui::VisualTestContext::from_window(window.into(), &cx);
    assert!(visual.debug_bounds("new-shell-tab").is_some());
    assert_eq!(visual.debug_bounds("new-agent-tab-codex"), None);

    visual.update(|_, cx| hear_agents(&["claude", "codex"], cx));
    visual.run_until_parked();

    let claude = visual.debug_bounds("new-agent-tab-claude").unwrap();
    let codex = visual.debug_bounds("new-agent-tab-codex").unwrap();
    assert!(claude.right() < codex.left());
    visual.simulate_click(codex.center(), gpui::Modifiers::none());
    visual.run_until_parked();

    let agents = visual.update(|_, cx| {
        let workspace = saved_workspace(cx).unwrap();
        let worktree = WorktreeId::new(REPOSITORY);
        let sessions = workspace.sessions_in(&worktree);
        sessions.map(|it| it.agent_id.clone()).collect::<Vec<_>>()
    });
    assert_eq!(agents, [Some("codex".to_owned())]);
    assert_eq!(visual.debug_bounds("new-shell-tab"), None);
}

#[test]
fn a_worktree_with_no_tab_wraps_its_buttons_onto_more_lines() {
    let (_folder, cx, window) = window_with_no_tabs();
    let mut visual = gpui::VisualTestContext::from_window(window.into(), &cx);
    let offered = ["claude", "codex", "copilot", "gemini", "opencode"];
    visual.update(|_, cx| hear_agents(&offered, cx));
    visual.run_until_parked();

    let shell = visual.debug_bounds("new-shell-tab").unwrap();
    let last = visual.debug_bounds("new-agent-tab-opencode").unwrap();

    assert!(last.top() > shell.bottom(), "{last:?} under {shell:?}");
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
    cx.update(|cx| open_worktree_in_editor(&WorktreeId::new(FEATURE), cx));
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
            store.set_project_settings(&ProjectId::new(REPOSITORY), settings);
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
    cx.update(|cx| open_file_in_editor(&WorktreeId::new(FEATURE), &file, place, cx));
    cx.run_until_parked();
    file
}

#[test]
fn a_file_with_no_editor_chosen_opens_as_text_with_no_alert() {
    let (_folder, mut cx) = window_with_editor(None, &["vscode"], &[]);

    let file = open_a_file_of_the_feature(None, &mut cx);

    assert_eq!(
        cx.update(|cx| multishell_platform::text_editor_opens_for_test(cx)),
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
fn a_terminal_editor_opens_no_tab_where_the_worktrees_folder_went_missing() {
    let (_folder, mut cx) = window_with_editor(Some("helix"), &["helix"], &[]);
    cx.update(|cx| crate::worktrees::lose_folder_for_test(FEATURE, cx));

    open_the_feature_in_the_editor(&mut cx);

    assert!(cx.has_pending_prompt());
    assert!(cx.update(|cx| saved_workspace(cx).unwrap().sessions.is_empty()));
}

#[test]
fn no_editor_opens_a_worktree_whose_folder_went_missing() {
    let editors: [(&str, &[&str], &'static [&'static str]); 3] = [
        ("zed", &[], &["dev.zed.Zed"]),
        ("vscode", &["vscode"], &[]),
        ("sublime", &[], &[]),
    ];
    for (editor, on_path, applications) in editors {
        let (_folder, mut cx) = window_with_editor(Some(editor), on_path, applications);
        cx.update(|cx| crate::worktrees::lose_folder_for_test(FEATURE, cx));

        open_the_feature_in_the_editor(&mut cx);

        let (title, _message) = cx.pending_prompt().unwrap_or_else(|| panic!("{editor}"));
        assert_eq!(title, "Worktree directory is missing", "{editor}");
        cx.update(|cx| {
            assert_eq!(editor_runs_for_test(cx), [], "{editor}");
            assert_eq!(application_opens_for_test(cx), [], "{editor}");
        });
    }
}

#[test]
fn a_file_goes_to_an_application_but_to_no_editors_command_where_the_folder_went_missing() {
    let (_folder, mut cx) = window_with_editor(Some("zed"), &[], &["dev.zed.Zed"]);
    cx.update(|cx| crate::worktrees::lose_folder_for_test(FEATURE, cx));
    open_a_file_of_the_feature(None, &mut cx);
    assert!(!cx.has_pending_prompt());
    assert_eq!(cx.update(|cx| application_opens_for_test(cx).len()), 1);

    let (_folder, mut cx) = window_with_editor(Some("vscode"), &["vscode"], &[]);
    cx.update(|cx| crate::worktrees::lose_folder_for_test(FEATURE, cx));
    open_a_file_of_the_feature(None, &mut cx);
    assert!(cx.has_pending_prompt());
    assert_eq!(cx.update(|cx| editor_runs_for_test(cx)), []);
}

#[test]
fn a_terminal_editors_file_is_a_tab_of_its_worktree_brought_into_view() {
    let (_folder, mut cx) = window_with_editor(Some("helix"), &["helix"], &[]);

    let file = open_a_file_of_the_feature(None, &mut cx);

    cx.update(|cx| {
        let workspace = saved_workspace(cx).unwrap();
        let worktree = WorktreeId::new(FEATURE);
        let tab = workspace.tabs_in(&worktree).next().unwrap();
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
            store.select_worktree(Some(&WorktreeId::new(REPOSITORY)))
        });
        agents::set_board_shown(true, cx);
    });

    open_the_feature_in_the_editor(&mut cx);

    cx.update(|cx| {
        let workspace = saved_workspace(cx).unwrap();
        assert_eq!(workspace.tabs_in(&WorktreeId::new(FEATURE)).count(), 1);
        let worktree = WorktreeId::new(FEATURE);
        let tab = workspace.tabs_in(&worktree).next().unwrap();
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
        let worktree = WorktreeId::new(FEATURE);
        let tab = workspace.tabs_in(&worktree).next().unwrap();
        let session = workspace.session(tab.focused_session_id).unwrap();
        assert_eq!(session.title, "my-editor");
        assert_eq!(
            session.command,
            Some(vec![
                "eval".to_owned(),
                r#"my-editor "$MULTISHELL_WORKTREE_PATH""#.to_owned()
            ])
        );
        let worktree = workspace.worktree(&WorktreeId::new(FEATURE)).unwrap();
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
        fail_editor_runs_for_test(EditorRunFailure::Ended(ProgramExit::Code(127)), cx);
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
        crate::worktrees::begin_stage_for_test(
            &WorktreeId::new(FEATURE),
            &ProjectId::new(REPOSITORY),
            "feat",
            crate::worktrees::Stage::PreDeleteHook,
            cx,
        );
    });

    open_the_feature_in_the_editor(&mut cx);

    cx.update(|cx| assert_eq!(application_opens_for_test(cx), []));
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
    store.replace_worktrees(worktrees, &ProjectId::new(REPOSITORY), &BTreeSet::new());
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
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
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

const SMALLEST_WINDOW: gpui::Size<gpui::Pixels> = gpui::size(px(720.0), px(420.0));

fn assert_buttons_in_window(
    window_size: gpui::Size<gpui::Pixels>,
    buttons: [&'static str; 2],
    visual: &mut gpui::VisualTestContext,
) {
    for button in buttons {
        let bounds = visual.debug_bounds(button).unwrap();
        assert!(bounds.bottom() < window_size.height, "{button} {bounds:?}");
    }
}

fn new_worktree_sheet_shrunk_to_the_smallest_window(
    starts_agent: bool,
) -> (TempDir, gpui::VisualTestContext) {
    let (folder, mut store) = store_with_one_project();
    store.set_opens_terminal_on_select(false);
    store.set_preferred_agent(Some("codex"));
    store.set_auto_starts_agent_on_create(starts_agent);
    let (mut cx, window) = window_over(store);
    cx.update(|cx| hear_agents(&["claude", "codex"], cx));
    window
        .update(&mut cx, |workspace, window, cx| {
            workspace.open_new_worktree_sheet(Some(ProjectId::new(REPOSITORY)), window, cx);
        })
        .unwrap();
    let mut visual = gpui::VisualTestContext::from_window(window.into(), &cx);
    visual.simulate_resize(gpui::size(SMALLEST_WINDOW.width, px(900.0)));
    visual.run_until_parked();
    assert_eq!(visual.debug_bounds("sheet-task").is_some(), starts_agent);
    visual.simulate_resize(SMALLEST_WINDOW);
    visual.run_until_parked();
    (folder, visual)
}

#[test]
fn a_sheet_stands_in_the_middle_of_its_window() {
    let (_folder, mut visual) = new_worktree_sheet_shrunk_to_the_smallest_window(false);
    let window = gpui::size(px(1000.0), px(900.0));
    visual.simulate_resize(window);
    visual.run_until_parked();

    let middle = visual.debug_bounds("sheet").unwrap().center();

    assert!(
        (middle.x - window.width / 2.0).abs() <= px(0.5),
        "{middle:?}"
    );
    assert!(
        (middle.y - window.height / 2.0).abs() <= px(0.5),
        "{middle:?}"
    );
}

#[test]
fn the_new_worktree_sheet_keeps_its_buttons_in_the_smallest_window() {
    for starts_agent in [false, true] {
        let (_folder, mut visual) = new_worktree_sheet_shrunk_to_the_smallest_window(starts_agent);

        assert_buttons_in_window(
            SMALLEST_WINDOW,
            ["sheet-cancel", "sheet-create"],
            &mut visual,
        );
    }
}

#[test]
fn the_new_worktree_sheets_last_row_scrolls_into_view_above_its_buttons() {
    let (_folder, mut visual) = new_worktree_sheet_shrunk_to_the_smallest_window(true);
    let buttons_top = visual.debug_bounds("sheet-create").unwrap().top();
    assert!(visual.debug_bounds("sheet-task").unwrap().bottom() > buttons_top);

    visual.simulate_event(gpui::ScrollEvent {
        position: gpui::point(px(360.0), buttons_top - px(40.0)),
        delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.0), px(-1000.0))),
        ..Default::default()
    });
    visual.run_until_parked();

    let task = visual.debug_bounds("sheet-task").unwrap();
    assert!(task.bottom() <= buttons_top, "{task:?}");
    let create = visual.debug_bounds("sheet-create").unwrap();
    assert_eq!(create.top(), buttons_top);
}

#[test]
fn the_remote_project_sheet_keeps_its_buttons_in_a_window_shorter_than_it() {
    let (_folder, store) = store_with_one_project();
    let (mut cx, window) = window_over(store);
    window
        .update(&mut cx, |workspace, window, cx| {
            workspace.open_remote_project_sheet(window, cx);
        })
        .unwrap();
    let mut visual = gpui::VisualTestContext::from_window(window.into(), &cx);
    for window_size in [SMALLEST_WINDOW, gpui::size(px(720.0), px(280.0))] {
        visual.simulate_resize(window_size);
        visual.run_until_parked();

        assert_buttons_in_window(window_size, ["sheet-cancel", "sheet-add"], &mut visual);
    }
}

#[test]
fn tab_into_a_sheets_field_below_the_rows_shown_scrolls_it_into_view() {
    use multishell_ui::components::text_field::{
        KEY_CONTEXT, MULTI_LINE_KEY_CONTEXT, multi_line_shortcuts, shortcuts,
    };
    let (_folder, mut visual) = new_worktree_sheet_shrunk_to_the_smallest_window(true);
    visual.update(|_, cx| {
        multishell_ui::key_binding::bind_keys_in(KEY_CONTEXT, shortcuts(), cx);
        multishell_ui::key_binding::bind_keys_in(
            MULTI_LINE_KEY_CONTEXT,
            multi_line_shortcuts(),
            cx,
        );
    });

    visual.simulate_keystrokes("tab");
    visual.run_until_parked();

    let buttons_top = visual.debug_bounds("sheet-create").unwrap().top();
    let task = visual.debug_bounds("sheet-task").unwrap();
    assert!(task.bottom() <= buttons_top, "{task:?}");

    visual.simulate_keystrokes(&["alt-enter"; 7].join(" "));
    visual.run_until_parked();
    let grown = visual.debug_bounds("sheet-task").unwrap();
    assert!(grown.size.height > task.size.height);
    assert!(grown.bottom() <= buttons_top, "{grown:?}");
}

#[test]
fn a_sheet_whose_rows_do_not_fit_has_a_scroll_bar_that_reaches_the_last() {
    use multishell_ui::components::scroll_bar::{drag_thumb_for_test, is_thumb_drawn_for_test};
    const BAR: &str = "sheet-rows-scroll-bar";
    let (_folder, mut visual) = new_worktree_sheet_shrunk_to_the_smallest_window(true);
    assert!(is_thumb_drawn_for_test(BAR, &mut visual));

    drag_thumb_for_test(BAR, 600.0, &mut visual);

    let buttons_top = visual.debug_bounds("sheet-create").unwrap().top();
    assert!(visual.debug_bounds("sheet-task").unwrap().bottom() <= buttons_top);
    visual.simulate_resize(gpui::size(SMALLEST_WINDOW.width, px(900.0)));
    visual.run_until_parked();
    assert!(!is_thumb_drawn_for_test(BAR, &mut visual));
}

#[test]
fn a_sheets_list_of_more_projects_than_its_window_holds_stays_in_it() {
    let (_folder, mut store) = store_with_one_project();
    for number in 0..60 {
        store.add_project(Path::new(&format!("/repos/demo-{number}")), None);
    }
    let (mut cx, window) = window_over(store);
    window
        .update(&mut cx, |workspace, window, cx| {
            workspace.open_new_worktree_sheet(Some(ProjectId::new(REPOSITORY)), window, cx);
        })
        .unwrap();
    let mut visual = gpui::VisualTestContext::from_window(window.into(), &cx);
    visual.simulate_resize(SMALLEST_WINDOW);
    visual.run_until_parked();
    let project = visual.debug_bounds("sheet-pop-up Project").unwrap();

    visual.simulate_click(project.center(), gpui::Modifiers::none());
    visual.run_until_parked();

    let list = visual.debug_bounds("context-menu").unwrap();
    assert!(list.top() >= px(0.0) && list.bottom() <= SMALLEST_WINDOW.height);
}

#[test]
fn scrolling_a_sheets_rows_closes_its_open_pop_up_list() {
    let (_folder, mut visual) = new_worktree_sheet_shrunk_to_the_smallest_window(true);
    let project = visual
        .debug_bounds("sheet-pop-up Project")
        .unwrap()
        .center();
    visual.simulate_click(project, gpui::Modifiers::none());
    visual.run_until_parked();
    assert!(visual.debug_bounds("sheet-pop-up-list").is_some());

    let create = visual.debug_bounds("sheet-create").unwrap();
    visual.simulate_event(gpui::ScrollEvent {
        position: gpui::point(px(200.0), create.top() - px(30.0)),
        delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.0), px(-60.0))),
        ..Default::default()
    });
    visual.run_until_parked();

    assert!(visual.debug_bounds("sheet-pop-up-list").is_none());
}

#[test]
fn a_click_in_a_file_or_past_a_strips_last_tab_focuses_that_group() {
    let (_folder, mut store) = store_with_one_project();
    let repository = &WorktreeId::new(REPOSITORY);
    let pane_tab = store.open_tab(repository, None, None).unwrap();
    let panes = pane_tab.group_id;
    let file = store.open_file_tab("a.txt", repository).unwrap().id;
    let files = store
        .move_tab_to_new_group(file, TabPlacement::After, panes)
        .unwrap();
    store.open_all_changes_tab(repository).unwrap();
    store.select_worktree(Some(repository));
    let (mut cx, window) = window_over(store);
    window
        .update(&mut cx, |_, window, _| window.activate_window())
        .unwrap();
    let mut visual = gpui::VisualTestContext::from_window(window.into(), &cx);
    visual.simulate_resize(gpui::size(px(1400.0), px(800.0)));
    let focused = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            saved_workspace(cx)
                .unwrap()
                .focused_group(repository)
                .unwrap()
                .id
        })
    };

    for shown in ["a file", "all changes"] {
        if shown == "a file" {
            cx.update(|cx| change(cx, |store| store.activate_tab(file)));
        }
        for (target, expected) in [
            (format!("strip-end {panes}"), panes),
            (format!("group-body {files}"), files),
            (format!("strip-end {panes}"), panes),
            (format!("strip-end {files}"), files),
        ] {
            visual.run_until_parked();
            let bounds = visual
                .debug_bounds(Box::leak(target.clone().into_boxed_str()))
                .unwrap();
            visual.simulate_click(bounds.center(), gpui::Modifiers::none());
            visual.run_until_parked();
            assert_eq!(focused(&mut cx), expected, "{shown}, {target}");
        }
        cx.update(|cx| change(cx, |store| store.open_all_changes_tab(repository)));
    }
    let pane = pane_tab.focused_session_id;
    for (target, is_in_pane) in [
        (format!("strip-end {panes}"), true),
        (format!("group-body {files}"), false),
    ] {
        let bounds = visual.debug_bounds(target.clone().leak()).unwrap();
        visual.simulate_click(bounds.center(), gpui::Modifiers::none());
        visual.run_until_parked();
        let (pane_has_it, area_has_it) = window
            .update(&mut cx, |workspace, window, cx| {
                let pane = workspace.panes().read(cx).pane(pane).unwrap();
                let pane_has_it = pane.focus_handle(cx).is_focused(window);
                let area = workspace.tab_areas.get(repository).unwrap();
                let area_has_it = area.focus_handle(cx).contains_focused(window, cx);
                (pane_has_it, area_has_it)
            })
            .unwrap();
        assert_eq!(pane_has_it, is_in_pane, "{target}");
        assert!(area_has_it, "{target}");
    }
}

fn clicked_file_on_the_box(path: &str, line: Option<usize>) -> ClickedFile {
    ClickedFile {
        pane: PaneId::new(),
        host: Some("box".to_owned()),
        path: PathBuf::from("/printed/name"),
        resolved_path: PathBuf::from(path),
        line,
        column: None,
    }
}

#[test]
fn a_clicked_file_on_another_host_opens_in_a_tab_at_its_line_in_the_worktree_holding_it() {
    let (_folder, mut store) = store_with_a_project_on(Some("box"));
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
    let (mut cx, window) = window_over(store);
    cx.run_until_parked();

    let file = clicked_file_on_the_box("/repos/feature/src/a.rs", Some(12));
    assert!(cx.update(|cx| open_clicked_file(file, cx)));

    let feature = WorktreeId::new(FEATURE);
    let (selected, tab) = cx.update(|cx| {
        let saved = saved_workspace(cx).unwrap();
        (
            saved.selected_worktree_id.clone(),
            saved.file_tabs[0].clone(),
        )
    });
    assert_eq!(selected.as_ref(), Some(&WorktreeId::new(&feature)));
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
fn a_clicked_file_on_another_host_in_no_worktree_opens_no_tab() {
    let (_folder, store) = store_with_a_project_on(Some("box"));
    let (cx, _window) = window_over(store);

    let file = clicked_file_on_the_box("/etc/hosts", None);
    assert!(!cx.update(|cx| open_clicked_file(file, cx)));

    assert!(cx.update(|cx| saved_workspace(cx).unwrap().file_tabs.is_empty()));
}

#[test]
fn a_clicked_file_opens_in_the_editor_at_its_place_from_the_panes_worktree_wherever_it_is() {
    let (_folder, mut store) = store_with_one_project();
    store.set_preferred_editor(Some("zed"));
    let tab = store
        .open_tab(&WorktreeId::new(FEATURE), None, None)
        .unwrap();
    let (cx, _window) = window_over(store);
    let file = ClickedFile {
        pane: tab.focused_session_id,
        host: None,
        path: PathBuf::from("/printed/name.rs"),
        resolved_path: PathBuf::from("/private/printed/name.rs"),
        line: Some(12),
        column: Some(5),
    };
    let opened = cx.update(|cx| {
        set_known_editors_for_test(EditorDetection::new(&["zed".to_owned()], |_| false), cx);
        open_clicked_file(file.clone(), cx)
    });
    cx.run_until_parked();

    assert!(opened);
    let run = EditorRun {
        editor: "zed".to_owned(),
        target: file.path.clone(),
        place: Some(FilePlace {
            line: 12,
            column: Some(5),
        }),
        directory: PathBuf::from(FEATURE),
        shell: None,
    };
    cx.update(|cx| {
        assert_eq!(editor_runs_for_test(cx), [run]);
        assert!(saved_workspace(cx).unwrap().file_tabs.is_empty());
    });
}

#[test]
fn an_alert_from_a_handler_that_holds_the_window_is_shown() {
    let (_folder, store) = store_with_one_project();
    let (mut cx, window) = window_over(store);
    window
        .update(&mut cx, |_, _, cx| {
            crate::agent_launch::open_preferred_agent_tab(&WorktreeId::new(FEATURE), cx);
        })
        .unwrap();
    cx.run_until_parked();

    let (title, _) = cx.pending_prompt().unwrap();
    assert_eq!(title, "No agent chosen");
}

#[test]
fn a_copy_beside_the_running_one_starts_no_shell_for_its_saved_tabs() {
    let (_folder, mut store) = store_with_one_project();
    let worktree = &WorktreeId::new(REPOSITORY);
    let tab = store.open_tab(worktree, None, None).unwrap();
    let session = tab.focused_session_id;
    store.select_worktree(Some(worktree));
    let mut cx = TestAppContext::single();
    cx.update(crate::workspace_state::yield_to_running_copy);

    let window = open_window_over(store, &mut cx);
    cx.run_until_parked();

    let pane = window
        .update(&mut cx, |workspace, _, cx| {
            workspace.panes().read(cx).pane(session).cloned()
        })
        .unwrap();
    assert!(pane.is_none());
    let left = cx.update(|cx| saved_workspace(cx).unwrap().sessions.len());
    assert_eq!(left, 1);
}

#[test]
fn panes_that_cannot_start_close_and_the_first_one_says_why() {
    let (_folder, mut store) = store_with_one_project();
    let worktree = &WorktreeId::new(REPOSITORY);
    let sessions: Vec<PaneId> = (0..2)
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
    let cannot_start = |cx: &mut TestAppContext, session: PaneId, reason: &str| {
        let pane = window
            .update(cx, |workspace, _, cx| {
                workspace.panes().read(cx).pane(session).unwrap().clone()
            })
            .unwrap();
        let event = TerminalPaneEvent::CouldNotStart(terminal_not_started(reason));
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

fn selected_worktree_of(cx: &mut TestAppContext) -> Option<WorktreeId> {
    cx.update(|cx| saved_workspace(cx).unwrap().selected_worktree_id.clone())
}

#[test]
fn every_way_to_a_worktree_whose_folder_is_missing_is_refused_with_an_alert() {
    let (_folder, mut store) = store_with_one_project();
    let there = store
        .open_tab(&WorktreeId::new(FEATURE), None, None)
        .unwrap()
        .clone();
    store
        .open_tab(&WorktreeId::new(REPOSITORY), None, None)
        .unwrap();
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
    let (mut cx, window) = window_over(store);
    cx.update(|cx| lose_folder_for_test(FEATURE, cx));
    let feature = WorktreeId::new(FEATURE);
    type Way = (
        &'static str,
        Box<dyn Fn(&mut Workspace, &mut Window, &mut Context<Workspace>)>,
    );
    let row = feature.clone();
    let (notified, switched) = (feature.clone(), feature.clone());
    let (tab, pane) = (there.id, there.focused_session_id);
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
                workspace.show_worktree(&notified, cx).alert_if_refused(cx);
            }),
        ),
        (
            "tab",
            Box::new(move |workspace, _, cx| {
                workspace.show_tab(tab, cx).alert_if_refused(cx);
            }),
        ),
        (
            "pane",
            Box::new(move |workspace, _, cx| {
                workspace.show_pane(pane, cx).alert_if_refused(cx);
            }),
        ),
        (
            "switcher",
            Box::new(move |workspace, window, cx| {
                let target = SwitcherTarget::Worktree(switched.clone());
                workspace.show_quick_switcher(None, window, cx);
                let switcher = workspace.quick_switcher().unwrap().clone();
                switcher.update(cx, |_, cx| cx.emit(QuickSwitcherEvent::Chose(target)));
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
            Some(WorktreeId::new(REPOSITORY)),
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
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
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
                    sidebar.show_worktree_row(&WorktreeId::new(FEATURE), cx);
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
    assert_eq!(
        selected_worktree_of(&mut cx),
        Some(WorktreeId::new(FEATURE))
    );
}

fn comment_on(path: &str) -> ReviewComment {
    ReviewComment::new(
        path.to_owned(),
        DiffSide::OnDisk,
        ChangeScope::Modified,
        1..=1,
        vec!["a".to_owned()],
        "Guard it.".to_owned(),
    )
}

#[test]
fn a_review_row_shows_its_card_in_all_changes_where_that_is_in_front_and_else_in_its_files_tab() {
    let (folder, mut store) = store_with_one_project();
    let repository = WorktreeId::new(REPOSITORY);
    store.select_worktree(Some(&repository));
    let all_changes = store.open_all_changes_tab(&repository).unwrap().id;
    let (mut cx, window) = window_over(store);
    cx.run_until_parked();
    let view = window
        .update(&mut cx, |workspace, _, cx| {
            let area = workspace.tab_areas.get(&repository).unwrap().read(cx);
            area.all_changes_tab(all_changes).unwrap().clone()
        })
        .unwrap();
    let mut visual = gpui::VisualTestContext::from_window(window.into(), &cx);
    crate::files::open_all_changes_composer_for_test(&view, &mut visual);
    let (listed, unlisted) = (comment_on("f000.rs"), comment_on("gone.rs"));
    let (listed_id, unlisted_id) = (listed.id, unlisted.id);
    cx.update(|cx| {
        crate::review_comments::set_comments_for_test(folder.path().join("reviews"), cx);
        crate::review_comments::change_comments(&repository, cx, |it| {
            it.extend([listed, unlisted]);
        });
    });
    let show = |comment, cx: &mut TestAppContext| {
        window
            .update(cx, |workspace, _, cx| {
                workspace.show_review_comment(&repository, comment, cx);
                let selected = crate::review_comments::selected_comment(&repository, cx);
                assert_eq!(selected, Some(comment));
            })
            .unwrap();
        cx.run_until_parked();
        cx.update(|cx| {
            let saved = saved_workspace(cx).unwrap();
            let shown = saved.focused_group(&repository).unwrap().shown_tab_id;
            let file = saved.file_tabs.iter().find(|tab| Some(tab.id) == shown);
            file.map(|tab| tab.path.clone())
        })
    };

    assert_eq!(show(listed_id, &mut cx), None);
    assert_eq!(show(unlisted_id, &mut cx).as_deref(), Some("gone.rs"));
    assert_eq!(show(listed_id, &mut cx).as_deref(), Some("f000.rs"));
}

#[test]
fn a_tabs_title_counts_the_comments_to_send_on_what_it_shows() {
    let (folder, mut store) = store_with_one_project();
    let repository = WorktreeId::new(REPOSITORY);
    store.select_worktree(Some(&repository));
    store.open_all_changes_tab(&repository).unwrap();
    store.open_file_tab("a.rs", &repository).unwrap();
    let (cx, window) = window_over(store);
    cx.update(|cx| {
        crate::review_comments::set_comments_for_test(folder.path().join("reviews"), cx);
        crate::review_comments::change_comments(&repository, cx, |it| {
            it.extend([comment_on("a.rs"), comment_on("b.rs"), comment_on("b.rs")]);
        });
    });
    let mut visual = gpui::VisualTestContext::from_window(window.into(), &cx);
    visual.run_until_parked();

    for (tab, count) in [
        ("tab a.rs", "review-count 1"),
        ("tab All Changes", "review-count 3"),
    ] {
        let tab = visual.debug_bounds(tab).unwrap();
        let count = visual.debug_bounds(count).unwrap();
        assert!(tab.contains(&count.center()));
    }
}
