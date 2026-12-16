//! The sheet's keys, and what it takes while a create runs or its project goes.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::{Modifiers, TestAppContext, VisualTestContext, WindowHandle};
use multishell_core::model::settings::{ShortcutOverrides, ShortcutPlatform};
use multishell_daemon::{HostAgents, NewWorktreeBranches};

use super::tests::{GADGETS, WIDGETS, context_with_two_projects};
use super::*;
use crate::alert_words::no_port_block;
use crate::scratch_project::{git, scratch};
use crate::workspace::alerts_before_window_for_test;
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
        crate::app::bind_keys(&ShortcutOverrides::on(ShortcutPlatform::Mac), &[], cx);
    });
    let project = project.map(ProjectId::from);
    let window = cx.add_window(|window, cx| NewWorktreeSheet::new(project, window, cx));
    let closed = Rc::new(Cell::new(false));
    let seen = closed.clone();
    let closing = cx.update(|cx| {
        let sheet = window.entity(cx).unwrap();
        cx.subscribe(&sheet, move |_, NewWorktreeSheetEvent::Closed, _| {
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
        let place = self.cx.debug_bounds(selector).unwrap().center();
        self.cx.simulate_click(place, Modifiers::none());
        self.cx.run_until_parked();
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
    cx.update(|_, cx| crate::projects::remove_project(&ProjectId::from(project), cx));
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
fn return_creates_the_worktree_of_the_existing_branch_picked() {
    let mut scratch = scratch();
    git(&scratch.repository, &["branch", SIDE]);
    super::tests::set_appearance(&mut scratch.cx);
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
    super::tests::set_appearance(&mut scratch.cx);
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
            store.remove_project(Path::new(WIDGETS));
            store.remove_project(Path::new(GADGETS));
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
            sheet.begin_creating(PathBuf::from("/repos/feat"), window, cx);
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
fn removing_the_project_the_sheet_was_opened_for_closes_it_whatever_is_picked_since() {
    let (_folder, mut cx) = context_with_two_projects();
    let mut sheet = opened(Some(WIDGETS), &mut cx);
    sheet
        .window
        .update(&mut sheet.cx, |sheet, _, cx| {
            sheet.pick_project(ProjectId::from(GADGETS), cx);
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
            sheet.pick_project(ProjectId::from(GADGETS), cx);
        })
        .unwrap();

    remove(GADGETS, &mut sheet.cx);

    assert!(!sheet.closed.get());
    assert_eq!(sheet.sheet(|it| it.draft.project().cloned()), None);
}

#[test]
fn a_create_past_the_stages_the_sheet_names_says_it_is_creating_the_worktree() {
    let stage = |stage| {
        let project = ProjectId::from(WIDGETS);
        super::stages::WorktreeStage::new(project, "feat", stage, None)
    };

    assert_eq!(progress_text(None), "Creating the worktree…");
    assert_eq!(
        progress_text(Some(&stage(super::stages::Stage::AddingWorktree))),
        "Running git worktree add…"
    );
    assert_eq!(
        progress_text(Some(&stage(super::stages::Stage::LinkingFiles))),
        "Creating the worktree…"
    );
}
