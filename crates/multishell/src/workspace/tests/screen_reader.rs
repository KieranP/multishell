use gpui::{Modifiers, MouseButton, VisualTestContext, point, px};
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_core::shared::layout::{SplitAxis, TabPlacement};
use multishell_daemon::WorkerSummary;
use multishell_ui::nodes_for_test::SpokenNodes;

use super::*;
use crate::agents::sample_worker;
use crate::quick_switcher::{QuickSwitcher, SwitcherScope};
use crate::worktrees::{AutoRenameState, BaseUpdateStep};

struct Opened {
    _folder: TempDir,
    cx: VisualTestContext,
    window: WindowHandle<Workspace>,
}

fn opened(prepare: impl FnOnce(&mut WorkspaceStore)) -> Opened {
    let (folder, mut store) = store_with_one_project();
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
    prepare(&mut store);
    let (cx, window) = window_over(store);
    let cx = VisualTestContext::from_window(window.into(), &cx);
    cx.run_until_parked();
    Opened {
        _folder: folder,
        cx,
        window,
    }
}

impl Opened {
    fn rename(&mut self, worktree: &str) {
        self.window
            .update(&mut self.cx, |workspace, window, cx| {
                workspace.sidebar.update(cx, |sidebar, cx| {
                    sidebar.rename_for_test(&WorktreeId::new(worktree), window, cx)
                });
            })
            .unwrap();
    }

    fn show_board(&mut self) -> SpokenNodes {
        self.cx.update(|_, cx| agents::set_board_shown(true, cx));
        self.window
            .update(&mut self.cx, |workspace, _, cx| workspace.update_board(cx))
            .unwrap();
        SpokenNodes::of(&mut self.cx)
    }

    fn report(&mut self, summary: SessionSummary) {
        self.window
            .update(&mut self.cx, |workspace, _, cx| {
                let pane = saved_workspace(cx).unwrap().sessions[0].id;
                let terminal = workspace.panes().read(cx).pane(pane).unwrap().clone();
                terminal.update(cx, |terminal, cx| {
                    terminal.apply_for_test(vec![SessionUpdate::Changed(summary)], cx);
                });
            })
            .unwrap();
        self.cx.run_until_parked();
    }

    fn open_switcher(&mut self) {
        self.window
            .update(&mut self.cx, |workspace, window, cx| {
                workspace.show_quick_switcher(Some(SwitcherScope::Worktrees), window, cx);
            })
            .unwrap();
    }

    fn in_switcher(&mut self, act: impl FnOnce(&mut QuickSwitcher, &mut Context<QuickSwitcher>)) {
        self.window
            .update(&mut self.cx, |workspace, _, cx| {
                let switcher = workspace.quick_switcher().unwrap().clone();
                switcher.update(cx, act);
            })
            .unwrap();
    }

    fn says(&mut self, text: &str) -> bool {
        SpokenNodes::of(&mut self.cx)
            .values("Label")
            .contains(&text)
    }
}

fn terminal_and_file_tabs(store: &mut WorkspaceStore) {
    store
        .open_tab(&WorktreeId::new(REPOSITORY), None, None)
        .unwrap();
    store
        .open_file_tab("src/main.rs", &WorktreeId::new(REPOSITORY))
        .unwrap();
}

fn two_groups(store: &mut WorkspaceStore) {
    let tab = store
        .open_tab(&WorktreeId::new(REPOSITORY), None, None)
        .unwrap();
    let moved = store
        .open_tab(&WorktreeId::new(REPOSITORY), None, None)
        .unwrap();
    store.move_tab_to_new_group(moved.id, TabPlacement::After, tab.group_id);
}

#[test]
fn a_worktree_of_one_group_says_its_tabs_and_no_group_position() {
    let mut opened = opened(terminal_and_file_tabs);

    let spoken = SpokenNodes::of(&mut opened.cx);

    assert_eq!(spoken.labels("TabList"), [""]);
    assert_eq!(
        spoken.labels("Tab"),
        ["Shell, tab", "file main.rs, selected"]
    );
}

#[test]
fn each_of_two_groups_says_its_position_and_which_has_the_keyboard() {
    let mut opened = opened(two_groups);

    let spoken = SpokenNodes::of(&mut opened.cx);

    assert_eq!(
        spoken.labels("TabList"),
        ["Tab group 1 of 2", "Tab group 2 of 2, focused"]
    );
}

#[test]
fn a_tab_held_over_a_group_is_told_of_the_groups_on_either_side_and_of_this_one() {
    let mut opened = opened(terminal_and_file_tabs);
    let tab = opened.cx.debug_bounds("tab Shell").unwrap().center();
    let below = point(tab.x, tab.y + px(200.0));
    let left = Some(MouseButton::Left);

    assert_eq!(spoken_drop_places(&mut opened.cx), [""; 0]);
    opened
        .cx
        .simulate_mouse_down(tab, MouseButton::Left, Modifiers::none());
    for place in [point(tab.x + px(8.0), tab.y), below, below] {
        opened
            .cx
            .simulate_mouse_move(place, left, Modifiers::none());
    }

    assert_eq!(
        spoken_drop_places(&mut opened.cx),
        [
            "Move tab to this group",
            "New tab group left",
            "New tab group right"
        ]
    );
}

fn spoken_drop_places(cx: &mut VisualTestContext) -> Vec<String> {
    let spoken = SpokenNodes::of(cx);
    let places = spoken.labels("Group").into_iter();
    places
        .filter(|label| label.contains("tab"))
        .map(str::to_owned)
        .collect()
}

#[test]
fn a_rename_is_offered_on_every_terminal_tab_and_worktree_and_on_no_file_tab() {
    let mut opened = opened(terminal_and_file_tabs);

    let spoken = SpokenNodes::of(&mut opened.cx);

    let renames = spoken.labelled("Rename");
    assert_eq!(renames.len(), 3);
    for rename in renames {
        assert_eq!(rename.role, "Button");
        assert_eq!(rename.actions, ["Click"]);
    }
}

#[test]
fn a_projects_row_counts_the_worktrees_listed_under_it_and_not_the_hidden_ones() {
    let mut opened = opened(|store| store.set_hidden(&WorktreeId::new(FEATURE), true));

    let spoken = SpokenNodes::of(&mut opened.cx);

    let rows = spoken.labels("Button").into_iter();
    let projects: Vec<&str> = rows.filter(|label| label.contains(", project,")).collect();
    assert_eq!(projects.len(), 1);
    assert!(projects[0].contains("1 worktree"), "{projects:?}");
}

#[test]
fn an_undrawn_button_leaves_a_point_on_its_row_to_the_row() {
    let mut opened = opened(|_| {});
    let row = opened
        .cx
        .debug_bounds("worktree-row /repos/feature")
        .unwrap();
    let button = opened
        .cx
        .debug_bounds("undrawn show-modified-files")
        .unwrap();

    assert_eq!(button.size.width, px(1.0));
    assert_eq!(button.left(), row.left());
}

#[test]
fn a_worktree_being_renamed_offers_no_second_rename() {
    let mut opened = opened(|_| {});
    let offered = |opened: &mut Opened| {
        let spoken = SpokenNodes::of(&mut opened.cx);
        spoken.labelled("Rename").len()
    };
    let before = offered(&mut opened);

    opened.rename(FEATURE);

    assert_eq!(offered(&mut opened), before - 1);
}

#[test]
fn every_worktree_offers_its_modified_files_though_its_row_draws_no_counts() {
    let mut opened = opened(|_| {});
    opened.cx.update(|_, cx| {
        crate::git_state::hear_status_for_test(
            WorktreeId::new(FEATURE),
            status_with_insertions(12),
            cx,
        );
    });

    let spoken = SpokenNodes::of(&mut opened.cx);

    let offered = spoken.labelled("Show Modified Files");
    assert_eq!(offered.len(), 2);
    assert!(offered.iter().all(|node| node.actions == ["Click"]));
}

#[test]
fn a_failed_auto_rename_gives_its_reason_as_the_rows_hint_and_a_button_that_clears_it() {
    let mut opened = opened(|_| {});
    opened.cx.update(|_, cx| {
        crate::worktrees::set_auto_rename_state_for_test(
            &WorktreeId::new(FEATURE),
            AutoRenameState::Failed("no name".to_owned()),
            cx,
        );
    });

    let spoken = SpokenNodes::of(&mut opened.cx);

    let row = "feat, detached at feat, Nothing running, Auto Rename failed";
    assert_eq!(spoken.labelled(row)[0].description, "no name");
    let clear = spoken.labelled("Clear Auto Rename Failure");
    assert_eq!(clear.len(), 1);
    assert_eq!(clear[0].actions, ["Click"]);
}

#[test]
fn an_update_from_the_base_is_the_rows_value_and_leaves_its_label_alone() {
    let mut opened = opened(|_| {});
    let row = "feat, detached at feat, Nothing running";
    assert_eq!(SpokenNodes::of(&mut opened.cx).labelled(row)[0].value, "");

    opened.cx.update(|_, cx| {
        crate::worktrees::set_base_update_step_for_test(
            &WorktreeId::new(FEATURE),
            Some(BaseUpdateStep::Fetching),
            cx,
        );
    });

    let spoken = SpokenNodes::of(&mut opened.cx);
    assert_eq!(spoken.labelled(row)[0].value, "Fetching the base");
}

#[test]
fn the_header_reads_the_project_the_worktrees_name_its_branch_and_its_folder() {
    let mut opened = opened(|store| {
        store.set_custom_name(&WorktreeId::new(FEATURE), Some("API rework"));
        store.select_worktree(Some(&WorktreeId::new(FEATURE)));
        store.set_shows_files_panel(false);
    });

    let spoken = SpokenNodes::of(&mut opened.cx);

    let read = spoken.values("Label");
    for text in ["demo", "API rework", "feat", FEATURE] {
        assert!(read.contains(&text), "{text} in {read:?}");
    }
}

#[test]
fn an_open_menu_says_each_item_and_which_takes_no_press() {
    let mut opened = opened(|_| {});
    let button = opened.cx.debug_bounds("worktree-actions").unwrap().center();
    opened.cx.simulate_click(button, Modifiers::none());

    let spoken = SpokenNodes::of(&mut opened.cx);

    let items = spoken.labels("MenuItem");
    assert!(items.contains(&"Rename…"), "{items:?}");
    assert_eq!(spoken.labelled("Rename…")[0].actions, ["Click"]);
    assert!(spoken.labelled("Auto Rename")[0].actions.is_empty());
}

#[test]
fn a_name_field_is_read_as_a_field_with_its_prompt_and_text() {
    let mut opened = opened(|store| {
        store.set_custom_name(&WorktreeId::new(FEATURE), Some("API rework"));
    });
    opened.rename(FEATURE);

    let spoken = SpokenNodes::of(&mut opened.cx);

    let field = spoken.labelled("Name");
    assert_eq!(field.len(), 1);
    assert_eq!(field[0].role, "TextInput");
    assert_eq!(field[0].value, "API rework");
}

#[test]
fn the_buttons_of_a_worktree_with_no_tab_are_named() {
    let mut opened = opened(|store| {
        store.set_opens_terminal_on_select(false);
    });

    let spoken = SpokenNodes::of(&mut opened.cx);

    let buttons = spoken.labels("Button");
    assert!(buttons.contains(&"New Shell Tab"), "{buttons:?}");
}

#[test]
fn a_row_says_its_pull_request_and_run_and_offers_the_page_of_each_it_has() {
    use multishell_services::{BranchServices, CiRunStatus, PullRequestState};

    use crate::services::samples;

    let mut opened = opened(|_| {});
    let mut spoken_with = |services: BranchServices| {
        opened
            .cx
            .update(|_, cx| hear_feature_services(services, cx));
        SpokenNodes::of(&mut opened.cx)
    };

    let both = spoken_with(BranchServices {
        pull_request: Some(samples::pull_request(44, PullRequestState::Draft)),
        ci_run: Some(samples::ci_run("abc1234", CiRunStatus::Passed)),
        ..BranchServices::default()
    });
    let run_alone = spoken_with(BranchServices {
        ci_run: Some(samples::ci_run("abc1234", CiRunStatus::Passed)),
        ..BranchServices::default()
    });

    let buttons = both.labels("Button");
    assert!(
        buttons
            .iter()
            .any(|it| it.ends_with("pull request 44, Draft, CircleCI passed")),
        "{buttons:?}"
    );
    assert!(buttons.contains(&"pull request 44, Draft"));
    assert_eq!(both.labelled("Show Pull Request").len(), 1);
    assert_eq!(both.labelled("Show CI Runs")[0].actions, ["Click"]);
    assert_eq!(run_alone.labelled("Show Pull Request").len(), 0);
    assert_eq!(run_alone.labelled("Show CI Runs").len(), 1);
}

#[test]
fn a_boards_cards_say_where_they_are_and_what_each_pane_is_under_their_columns_count() {
    let mut opened = opened(|store| {
        store.set_shows_all_terminals(true);
        store.set_preferred_shell(Some("/opt/shells/fish"));
        let tab = store
            .open_tab(&WorktreeId::new(REPOSITORY), None, None)
            .unwrap();
        store.split_focused_pane(tab.id, SplitAxis::Horizontal);
    });
    let failed = WorkerSummary {
        has_failed: true,
        ..sample_worker("a")
    };
    opened.report(SessionSummary {
        state: Some(SessionState::Waiting),
        agent: Some("claude".to_owned()),
        detail: StateDetail {
            workers: vec![failed],
            message: Some("Needs Bash".to_owned()),
            ..StateDetail::default()
        },
        ..SessionSummary::default()
    });

    let spoken = opened.show_board();

    let cards = spoken.labels("Button");
    let agent = "Waiting on you, demo, main, Shell, Claude Code, agent, pane 1 of 2, 1 failed";
    let shell = "Nothing running, demo, main, Shell, fish, shell, pane 2 of 2";
    assert!(
        cards
            .iter()
            .any(|it| it.starts_with(agent) && it.ends_with("Needs Bash")),
        "{cards:?}"
    );
    assert!(cards.contains(&shell), "{cards:?}");
    let read = spoken.values("Label");
    for text in [
        "Agents Dashboard",
        "2 terminals · 1 waiting on you",
        "Waiting on you, 1",
        "Idle, 1",
        "1 failed, subagent failed",
    ] {
        assert!(read.contains(&text), "{text} in {read:?}");
    }
}

#[test]
fn an_empty_board_reads_how_a_pane_gets_there() {
    let mut opened = opened(|_| {});

    let spoken = opened.show_board();

    let read = spoken.values("Label");
    assert!(
        read.iter().any(|it| it.starts_with("A pane appears here")),
        "{read:?}"
    );
}

#[test]
fn the_switcher_says_its_name_its_scopes_its_headings_and_its_rows_with_the_one_selected() {
    let mut opened = opened(|_| {});
    opened.open_switcher();

    let spoken = SpokenNodes::of(&mut opened.cx);

    assert!(spoken.labels("Group").contains(&"Quick Switcher"));
    assert_eq!(spoken.labels("Heading"), ["Worktrees"]);
    let buttons = spoken.labels("Button");
    for label in ["All", "Worktrees, selected", "demo, feat, selected"] {
        assert!(buttons.contains(&label), "{label} in {buttons:?}");
    }
    assert_eq!(spoken.labelled("demo, main")[0].actions, ["Click"]);
    let hints = "↑↓  Move, ↩  Open, ⇥  Scope, esc  Close";
    assert!(spoken.values("Label").contains(&hints));
}

#[test]
fn a_row_is_said_as_an_arrow_reaches_it_and_not_once_text_is_typed() {
    let mut opened = opened(|_| {});
    opened.open_switcher();
    assert!(!opened.says("demo, feat"));

    opened.in_switcher(|switcher, cx| switcher.step_selection(CycleDirection::Next, cx));
    assert!(opened.says("demo, main"));

    opened.in_switcher(|switcher, cx| switcher.type_text("demo", cx));
    assert!(!opened.says("demo, main"));
    assert!(!opened.says("demo, feat"));
}

#[test]
fn a_switcher_that_lists_nothing_reads_why() {
    let mut opened = opened(|_| {});
    opened.open_switcher();

    opened.in_switcher(|switcher, cx| switcher.type_text("nonesuch", cx));

    assert!(opened.says("Nothing matches nonesuch."));
}
