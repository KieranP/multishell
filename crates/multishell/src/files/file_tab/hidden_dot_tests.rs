//! Whether a tab out of front changes its dot with Modified and Branch, over
//! real git and this machine's daemon.

use gpui::{Entity, WindowVisibility};
use multishell_core::model::project::ProjectId;
use multishell_core::model::settings::ChangeScope;

use super::super::covered_window_tests::{EditedFileInAWindow, opened_in_a_file_tab};
use super::*;
use crate::git_state::{default_branch_for_test, hear_default_branch_for_test};
use crate::test_support::scratch_project::git;
use crate::workspace_state::change;

/// `a.rs`, changed since `main` and not since the last commit, under Modified
/// and behind another tab.
fn hidden_behind_another_tab() -> (EditedFileInAWindow, Entity<FileTab>) {
    let (mut opened, view) = opened_in_a_file_tab();
    let repository = opened.scratch.repository.clone();
    git(&repository, &["checkout", "-q", "-b", "topic"]);
    git(&repository, &["commit", "-qam", "edit"]);
    opened.scratch.cx.update(|cx| {
        let main = default_branch_for_test("main");
        hear_default_branch_for_test(ProjectId::new(&repository), Some(main), cx);
        view.update(cx, |view, cx| view.read_now(cx));
    });
    opened
        .scratch
        .until(|cx| cx.read(|cx| view.read(cx).change().is_none()));
    opened.scratch.cx.update(|cx| {
        change(cx, |store| {
            store.open_file_tab("b.rs", &WorktreeId::new(&repository))
        });
    });
    opened
        .scratch
        .until(|cx| cx.read(|cx| !view.read(cx).is_in_front));
    (opened, view)
}

fn choose(scope: ChangeScope, opened: &EditedFileInAWindow) {
    let cx = &opened.scratch.cx;
    cx.update(|cx| change(cx, |store| store.set_change_scope(scope)));
    cx.run_until_parked();
}

fn until_dotted(
    change: Option<ChangeKind>,
    view: &Entity<FileTab>,
    opened: &mut EditedFileInAWindow,
) {
    opened
        .scratch
        .until(|cx| cx.read(|cx| view.read(cx).change() == change));
}

#[test]
fn a_hidden_tabs_dot_changes_with_modified_and_branch_and_its_rows_stay_away() {
    let (mut opened, view) = hidden_behind_another_tab();

    choose(ChangeScope::Branch, &opened);
    until_dotted(Some(ChangeKind::Modified), &view, &mut opened);
    opened.scratch.cx.read(|cx| {
        let view = view.read(cx);
        assert!(view.is_read_owed && matches!(view.shown, Shown::Nothing));
    });

    choose(ChangeScope::Modified, &opened);
    until_dotted(None, &view, &mut opened);
}

#[test]
fn a_hidden_tab_in_a_covered_window_waits_for_the_window_to_change_its_dot() {
    let (mut opened, view) = hidden_behind_another_tab();

    opened.set_visibility(WindowVisibility::Hidden);
    choose(ChangeScope::Branch, &opened);
    opened.wait_out_the_pace();
    opened.scratch.cx.read(|cx| {
        assert!(view.read(cx).recounting.is_none());
        assert_eq!(view.read(cx).change(), None);
    });

    opened.set_visibility(WindowVisibility::Visible);
    until_dotted(Some(ChangeKind::Modified), &view, &mut opened);
}

#[test]
fn a_hidden_tab_of_a_deleted_file_keeps_its_dot_under_branch() {
    let (mut opened, view) = hidden_behind_another_tab();
    opened.delete();
    until_dotted(Some(ChangeKind::Deleted), &view, &mut opened);

    choose(ChangeScope::Branch, &opened);
    opened.wait_out_the_pace();

    let change = opened.scratch.cx.read(|cx| view.read(cx).change());
    assert_eq!(change, Some(ChangeKind::Deleted));
}
