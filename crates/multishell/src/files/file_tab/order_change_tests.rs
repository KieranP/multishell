//! When a shown tab reads its file again as the scope chosen or the base moves,
//! over real git and this machine's daemon.

use std::time::Duration;

use multishell_core::model::project::ProjectId;
use multishell_core::model::settings::ChangeScope;
use multishell_git::ChangesSince;

use super::super::covered_window_tests::opened_in_a_file_tab;
use super::*;
use crate::git_state::{default_branch_for_test, hear_default_branch_for_test};
use crate::test_support::scratch_project::git;
use crate::workspace_state::change;

#[test]
fn a_tab_under_branch_reads_again_once_its_projects_base_is_found() {
    let (mut opened, view) = opened_in_a_file_tab();
    let repository = ProjectId::new(&opened.scratch.repository);
    git(&repository, &["checkout", "-q", "-b", "topic"]);
    git(&repository, &["commit", "-qam", "edit"]);
    let cx = &opened.scratch.cx;
    cx.update(|cx| view.update(cx, |view, cx| view.read_now(cx)));
    opened
        .scratch
        .until(|cx| cx.read(|cx| view.read(cx).change().is_none()));

    let cx = &opened.scratch.cx;
    cx.update(|cx| hear_default_branch_for_test(repository.clone(), None, cx));
    cx.update(|cx| change(cx, |store| store.set_change_scope(ChangeScope::Branch)));
    cx.read(|cx| {
        let key = view.read(cx).read_key.as_ref().unwrap();
        assert_eq!(key.order.since, ChangesSince::Head);
    });

    let main = default_branch_for_test("main");
    cx.update(|cx| hear_default_branch_for_test(repository, Some(main), cx));
    opened
        .scratch
        .until(|cx| cx.read(|cx| view.read(cx).change() == Some(ChangeKind::Modified)));
}

#[test]
fn a_scope_chosen_while_a_read_waits_out_a_slow_ones_pace_is_read_at_once() {
    let (mut opened, view) = opened_in_a_file_tab();
    let repository = ProjectId::new(&opened.scratch.repository);
    let cx = &opened.scratch.cx;
    cx.update(|cx| {
        let main = default_branch_for_test("main");
        hear_default_branch_for_test(repository, Some(main), cx);
        view.update(cx, |view, _| {
            view.read_pace.note_read(Duration::from_secs(60));
        });
    });
    opened.save("saved during the wait");
    cx.run_until_parked();
    cx.read(|cx| assert!(view.read(cx).is_read_owed && view.read(cx).reading.is_some()));

    cx.update(|cx| change(cx, |store| store.set_change_scope(ChangeScope::Branch)));

    opened.until_shown(&view, "saved during the wait");
}
