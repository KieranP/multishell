//! The sheet's keys, and what it takes while a create runs or its project goes.

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;

use gpui::{TestAppContext, VisualTestContext, WindowHandle};
use multishell_core::model::settings::{ShortcutOverrides, ShortcutPlatform};
use multishell_daemon::HostAgents;
use multishell_git::NewWorktreeBranches;
use multishell_platform::turn_keyboard_navigation_on_for_test;
use multishell_ui::components::keyboard_control::keys_for_test::{
    press_and_let_go, reached_by, tab_to,
};
use multishell_ui::nodes_for_test::{SpokenNodes, focused_label};

use super::tests::{GADGETS, WIDGETS, context_with_two_projects};
use super::*;
use crate::dialogs::alert_words::no_port_block;
use crate::dialogs::alerts::alerts_before_window_for_test;
use crate::git_state::{default_branch_for_test, hear_default_branch_for_test};
use crate::test_support::drawn_elements::click;
use crate::test_support::scratch_project::{
    cut_link, git, make_branches_unlistable, scratch, scratch_on_a_host, stall_link,
};
use crate::workspace::SheetClosed;
use crate::workspace_state::change;

const SIDE: &str = "side";

struct Opened {
    cx: VisualTestContext,
    window: WindowHandle<NewWorktreeSheet>,
    closed: Rc<Cell<bool>>,
    _closing: Subscription,
}

fn opened(project: Option<&str>, cx: &mut TestAppContext) -> Opened {
    cx.update(|cx| {
        crate::key_bindings::bind_keys(&ShortcutOverrides::on(ShortcutPlatform::Mac), &[], cx);
    });
    let project = project.map(ProjectId::new);
    let window = cx.add_window(|window, cx| NewWorktreeSheet::new(project, window, cx));
    let closed = Rc::new(Cell::new(false));
    let seen = closed.clone();
    let closing = cx.update(|cx| {
        let sheet = window.entity(cx).unwrap();
        cx.subscribe(&sheet, move |_, _: &SheetClosed, _| {
            seen.set(true);
        })
    });
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    Opened {
        cx,
        window,
        closed,
        _closing: closing,
    }
}

impl Opened {
    fn click(&mut self, selector: &'static str) {
        click(selector, &mut self.cx);
    }

    fn sheet<R>(&mut self, read: impl FnOnce(&mut NewWorktreeSheet) -> R) -> R {
        self.window
            .update(&mut self.cx, |sheet, _, cx| {
                cx.notify();
                read(sheet)
            })
            .unwrap()
    }

    fn has_branches(&mut self, local: &[&str]) {
        let read = NewWorktreeBranches {
            has_commits: true,
            is_list_read: true,
            local: local.iter().map(|it| (*it).to_owned()).collect(),
            remote: Vec::new(),
            suggested_base: "main".to_owned(),
            default_branch: Some("main".to_owned()),
        };
        self.sheet(|sheet| {
            let project = sheet.draft.project().unwrap().clone();
            sheet.draft.finish_loading(&project, read, &BTreeSet::new());
        });
        self.cx.run_until_parked();
    }
}

fn remove(project: &str, cx: &mut VisualTestContext) {
    cx.update(|_, cx| crate::projects::remove_project(&ProjectId::new(project), cx));
    cx.run_until_parked();
}

fn hear_agents(cx: &mut TestAppContext) {
    let agents = HostAgents {
        shell: PathBuf::from("/bin/zsh"),
        installed: vec!["claude".to_owned()],
        fallback_reason: None,
    };
    cx.update(|cx| crate::agent_launch::hear_agents_for_test(None, agents, cx));
}

#[test]
fn a_sheet_whose_projects_branches_cannot_be_read_says_so() {
    let (_folder, mut cx) = context_with_two_projects();
    let mut sheet = opened(Some(WIDGETS), &mut cx);

    let said = SpokenNodes::of(&mut sheet.cx).values("Label").join("\n");

    assert!(said.contains("branches could not be read"), "{said}");
}

#[test]
fn branches_a_host_was_away_for_are_read_once_it_is_back_and_not_for_another_host() {
    let mut scratch = scratch();
    tests::set_appearance(&mut scratch.cx);
    let repository = scratch.repository.clone();
    let mut sheet = opened(repository.to_str(), &mut scratch.cx);
    sheet.sheet(|sheet| {
        sheet.loading = None;
        let project = sheet.draft.project().unwrap().clone();
        sheet.draft.fail_loading(&project, AskFailure::HostAway);
    });
    sheet.cx.run_until_parked();
    let said = SpokenNodes::of(&mut sheet.cx).values("Label").join("\n");
    assert!(said.contains("host is not connected"), "{said}");
    let window = sheet.window;
    let hear_back = |host: Option<&str>, cx: &mut TestAppContext| {
        window
            .update(cx, |sheet, _, cx| {
                sheet.hear_host_back(host, cx);
                sheet.loading.is_some()
            })
            .unwrap()
    };

    assert!(!hear_back(Some("box"), &mut scratch.cx));
    assert!(hear_back(None, &mut scratch.cx));

    scratch.until(|cx| {
        window
            .update(cx, |sheet, _, _| sheet.draft.branches_unread().is_none())
            .unwrap()
    });
}

#[test]
fn the_sheet_is_based_on_the_default_branch_scanned_before_where_git_cannot_list_the_branches() {
    let mut scratch = scratch();
    let repository = ProjectId::new(&scratch.repository);
    git(&repository, &["checkout", "-q", "-b", "other"]);
    make_branches_unlistable(&repository);
    tests::set_appearance(&mut scratch.cx);
    scratch.cx.update(|cx| {
        let scanned = Some(default_branch_for_test("origin/main"));
        hear_default_branch_for_test(repository.clone(), scanned, cx);
    });
    let window = opened(repository.to_str(), &mut scratch.cx).window;
    let based_on = |cx: &mut TestAppContext| {
        window
            .update(cx, |sheet, _, _| sheet.draft.base_branch.clone())
            .unwrap()
    };

    scratch.until(|cx| !based_on(cx).is_empty());

    assert_eq!(based_on(&mut scratch.cx), "origin/main");
}

#[test]
fn return_creates_the_worktree_of_the_existing_branch_picked() {
    let mut scratch = scratch();
    git(&scratch.repository, &["branch", SIDE]);
    tests::set_appearance(&mut scratch.cx);
    let repository = scratch.repository.clone();
    let mut sheet = opened(repository.to_str(), &mut scratch.cx);
    let window = sheet.window;
    scratch.until(|cx| {
        window
            .update(cx, |sheet, _, _| !sheet.draft.local_branches().is_empty())
            .unwrap()
    });
    sheet.click("segment Existing branch");
    assert_eq!(sheet.sheet(|it| it.draft.branch.clone()), SIDE);

    sheet.cx.simulate_keystrokes("enter");

    scratch.until(|cx| {
        cx.update(|cx| {
            let workspace = saved_workspace(cx).unwrap();
            workspace
                .worktrees
                .iter()
                .any(|it| it.branch.as_deref() == Some(SIDE))
        })
    });
}

#[test]
fn a_create_from_the_sheet_that_finds_no_port_block_left_says_so_in_the_window() {
    let mut scratch = scratch();
    let last = multishell_core::model::port_block::HIGHEST_PORT;
    scratch
        .cx
        .update(|cx| change(cx, |store| store.set_port_block_start(last)));
    tests::set_appearance(&mut scratch.cx);
    let repository = scratch.repository.clone();
    let mut sheet = opened(repository.to_str(), &mut scratch.cx);
    sheet.has_branches(&["main"]);
    sheet.cx.simulate_input("feat");

    sheet.cx.simulate_keystrokes("enter");

    let closed = sheet.closed.clone();
    scratch.until(|_| closed.get());
    scratch.cx.run_until_parked();
    let shown = scratch.cx.update(|cx| alerts_before_window_for_test(cx));
    assert_eq!(shown, [no_port_block("feat")]);
}

#[test]
fn a_create_whose_host_has_gone_says_so_and_leaves_the_sheet_as_typed_with_the_keyboard() {
    let (mut scratch, daemon) = scratch_on_a_host();
    tests::set_appearance(&mut scratch.cx);
    let repository = scratch.repository.clone();
    let mut sheet = opened(repository.to_str(), &mut scratch.cx);
    sheet.sheet(|sheet| sheet.loading = None);
    sheet.has_branches(&["main"]);
    sheet.cx.simulate_input("feat");
    let typed = sheet.sheet(|it| it.draft.clone());
    scratch.cx.update(|cx| cut_link(&daemon, cx));

    sheet.cx.simulate_keystrokes("enter");
    sheet.cx.run_until_parked();

    let (title, _) = sheet.cx.pending_prompt().unwrap();
    assert_eq!(title, "Cannot reach box");
    assert!(!sheet.closed.get());
    assert_eq!(sheet.sheet(|it| it.draft.clone()), typed);
    sheet.cx.simulate_prompt_answer("OK");
    sheet.cx.simulate_input("s");
    assert_eq!(sheet.sheet(|it| it.draft.branch.clone()), "feats");
}

#[test]
fn escape_ends_a_create_still_waiting_for_its_hosts_first_answer() {
    let (mut scratch, daemon) = scratch_on_a_host();
    tests::set_appearance(&mut scratch.cx);
    let repository = scratch.repository.clone();
    let mut sheet = opened(repository.to_str(), &mut scratch.cx);
    sheet.sheet(|sheet| sheet.loading = None);
    sheet.has_branches(&["main"]);
    sheet.cx.simulate_input("feat");
    scratch.cx.update(|cx| stall_link(&daemon, cx));
    sheet.cx.simulate_keystrokes("enter");
    assert!(sheet.sheet(|it| it.creating.is_some()));
    assert!(!sheet.closed.get());

    sheet.cx.simulate_keystrokes("escape");

    assert!(sheet.closed.get());
    assert!(!sheet.cx.has_pending_prompt());
}

#[test]
fn escape_closes_the_sheet_while_it_picks_an_existing_branch() {
    let (_folder, mut cx) = context_with_two_projects();
    let mut sheet = opened(Some(WIDGETS), &mut cx);
    sheet.has_branches(&["main", SIDE]);
    sheet.click("segment Existing branch");

    sheet.cx.simulate_keystrokes("escape");

    assert!(sheet.closed.get());
}

#[test]
fn escape_closes_the_sheet_where_there_is_no_project_to_pick() {
    let (_folder, mut cx) = context_with_two_projects();
    cx.update(|cx| {
        change(cx, |store| {
            store.remove_project(&ProjectId::new(WIDGETS));
            store.remove_project(&ProjectId::new(GADGETS));
        });
    });
    let mut sheet = opened(None, &mut cx);

    sheet.cx.simulate_keystrokes("escape");

    assert!(sheet.closed.get());
}

#[test]
fn every_control_ends_at_its_rows_right_edge() {
    let (_folder, mut cx) = context_with_two_projects();
    hear_agents(&mut cx);
    let mut sheet = opened(Some(WIDGETS), &mut cx);
    sheet.has_branches(&["main", SIDE]);
    sheet.sheet(|sheet| sheet.draft.starts_agent = true);
    sheet.cx.run_until_parked();

    let row = sheet.cx.debug_bounds("sheet-branch").unwrap();

    for selector in [
        "sheet-pop-up Project",
        "sheet-pop-up BaseBranch",
        "sheet-start-agent",
        "sheet-pop-up Agent",
    ] {
        let control = sheet.cx.debug_bounds(selector).unwrap();
        assert_eq!(control.right(), row.right(), "{selector}");
    }
    let project = sheet.cx.debug_bounds("sheet-pop-up Project").unwrap();
    assert!(project.left() > row.center().x, "{project:?} in {row:?}");
}

#[test]
fn tab_goes_from_the_existing_branch_picker_to_the_task() {
    let (_folder, mut cx) = context_with_two_projects();
    hear_agents(&mut cx);
    let mut sheet = opened(Some(WIDGETS), &mut cx);
    sheet.has_branches(&["main", SIDE]);
    sheet.sheet(|sheet| sheet.draft.starts_agent = true);
    sheet.click("segment Existing branch");

    sheet.cx.simulate_keystrokes("tab");
    sheet.cx.simulate_input("fix it");

    assert_eq!(sheet.sheet(|it| it.draft.task.clone()), "fix it");
}

#[test]
fn escape_still_closes_the_sheet_once_the_task_field_with_the_keyboard_goes() {
    let (_folder, mut cx) = context_with_two_projects();
    hear_agents(&mut cx);
    let mut sheet = opened(Some(WIDGETS), &mut cx);
    sheet.sheet(|sheet| sheet.draft.starts_agent = true);
    sheet.cx.run_until_parked();
    sheet.click("sheet-task");
    sheet.click("sheet-start-agent");

    sheet.cx.simulate_keystrokes("escape");

    assert!(sheet.closed.get());
}

#[cfg(target_os = "macos")]
#[test]
fn cmd_period_closes_the_sheet_from_a_field_and_from_none() {
    for has_field in [true, false] {
        let (_folder, mut cx) = context_with_two_projects();
        let mut sheet = opened(Some(WIDGETS), &mut cx);
        if !has_field {
            sheet.has_branches(&["main", SIDE]);
            sheet.click("segment Existing branch");
        }

        sheet.cx.simulate_keystrokes("cmd-.");

        assert!(sheet.closed.get(), "from a field: {has_field}");
    }
}

#[test]
fn nothing_in_the_sheet_takes_input_while_its_worktree_is_being_created() {
    let (_folder, mut cx) = context_with_two_projects();
    hear_agents(&mut cx);
    let mut sheet = opened(Some(WIDGETS), &mut cx);
    sheet.has_branches(&["main", SIDE]);
    sheet.sheet(|sheet| sheet.draft.starts_agent = true);
    sheet.cx.run_until_parked();
    sheet.cx.simulate_input("feat");
    sheet
        .window
        .update(&mut sheet.cx, |sheet, window, cx| {
            sheet.begin_creating(WorktreeId::new("/repos/feat"), window, cx);
        })
        .unwrap();
    sheet.cx.run_until_parked();
    let before = sheet.sheet(|it| it.draft.clone());

    sheet.cx.simulate_input("more");
    for selector in ["sheet-branch", "sheet-task"] {
        sheet.click(selector);
        sheet.cx.simulate_input("more");
    }
    for selector in [
        "sheet-start-agent",
        "segment Existing branch",
        "sheet-pop-up Project",
    ] {
        sheet.click(selector);
    }

    assert_eq!(sheet.sheet(|it| it.draft.clone()), before);
    assert_eq!(sheet.sheet(|it| it.menu), None);
}

#[test]
fn tab_reaches_cancel_alone_while_the_worktree_is_being_created() {
    turn_keyboard_navigation_on_for_test();
    let (_folder, mut cx) = context_with_two_projects();
    hear_agents(&mut cx);
    let mut sheet = opened(Some(WIDGETS), &mut cx);
    sheet.has_branches(&["main", SIDE]);
    sheet
        .window
        .update(&mut sheet.cx, |sheet, window, cx| {
            sheet.begin_creating(WorktreeId::new("/repos/feat"), window, cx);
        })
        .unwrap();
    sheet.cx.run_until_parked();

    for key in ["tab", "tab", "shift-tab"] {
        let reached = reached_by(key, 1, &mut sheet.cx);
        assert_eq!(reached, [t!("action-cancel")], "{key}");
    }
}

#[test]
fn space_flips_the_sheets_agent_switch_and_return_there_creates() {
    turn_keyboard_navigation_on_for_test();
    let (_folder, mut cx) = context_with_two_projects();
    hear_agents(&mut cx);
    let mut sheet = opened(Some(WIDGETS), &mut cx);
    sheet.has_branches(&["main", SIDE]);
    sheet.cx.simulate_input("feat");
    let before = sheet.sheet(|it| it.draft.starts_agent);

    tab_to(&t!("sheet-start-agent"), &mut sheet.cx);
    press_and_let_go("space", &mut sheet.cx);
    assert_eq!(sheet.sheet(|it| it.draft.starts_agent), !before);
    assert!(!sheet.closed.get());
    press_and_let_go("enter", &mut sheet.cx);

    assert_eq!(sheet.sheet(|it| it.draft.starts_agent), !before);
    let no_daemon = t!("error-something-went-wrong");
    assert_eq!(sheet.cx.pending_prompt().unwrap().0, no_daemon);
}

#[test]
fn space_opens_a_sheets_pop_up_and_return_picks_from_it_without_creating() {
    turn_keyboard_navigation_on_for_test();
    let (_folder, mut cx) = context_with_two_projects();
    let mut sheet = opened(Some(WIDGETS), &mut cx);
    sheet.has_branches(&["main", SIDE]);
    sheet.cx.simulate_input("feat");
    tab_to(&t!("sheet-based-on"), &mut sheet.cx);

    press_and_let_go("space", &mut sheet.cx);
    assert!(sheet.cx.debug_bounds("sheet-pop-up-list").is_some());
    press_and_let_go("down", &mut sheet.cx);
    press_and_let_go("enter", &mut sheet.cx);

    assert!(sheet.cx.debug_bounds("sheet-pop-up-list").is_none());
    assert!(!sheet.closed.get());
    assert_eq!(focused_label(&mut sheet.cx), Some(t!("sheet-based-on")));
}

#[test]
fn removing_the_project_the_sheet_was_opened_for_closes_it_whatever_is_picked_since() {
    let (_folder, mut cx) = context_with_two_projects();
    let mut sheet = opened(Some(WIDGETS), &mut cx);
    sheet
        .window
        .update(&mut sheet.cx, |sheet, _, cx| {
            sheet.pick_project(ProjectId::new(GADGETS), cx);
        })
        .unwrap();

    remove(WIDGETS, &mut sheet.cx);

    assert!(sheet.closed.get());
}

#[test]
fn removing_a_project_only_picked_in_the_sheet_blanks_its_picker() {
    let (_folder, mut cx) = context_with_two_projects();
    let mut sheet = opened(Some(WIDGETS), &mut cx);
    sheet
        .window
        .update(&mut sheet.cx, |sheet, _, cx| {
            sheet.pick_project(ProjectId::new(GADGETS), cx);
        })
        .unwrap();

    remove(GADGETS, &mut sheet.cx);

    assert!(!sheet.closed.get());
    assert_eq!(sheet.sheet(|it| it.draft.project().cloned()), None);
}

#[test]
fn a_create_past_the_stages_the_sheet_names_says_it_is_creating_the_worktree() {
    let stage = |stage| {
        let project = ProjectId::new(WIDGETS);
        stages::WorktreeStage::new(project, stage, None)
    };

    assert_eq!(progress_text(None), "Creating the worktree…");
    assert_eq!(
        progress_text(Some(&stage(stages::Stage::AddingWorktree))),
        "Running git worktree add…"
    );
    assert_eq!(
        progress_text(Some(&stage(stages::Stage::LinkingFiles))),
        "Creating the worktree…"
    );
}
