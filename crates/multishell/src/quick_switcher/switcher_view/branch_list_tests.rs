//! The switcher opened while the Files panel holds a list counted from the base branch.

use std::time::Duration;

use gpui::{TestAppContext, WindowHandle};
use multishell_core::model::settings::ChangeScope;

use super::*;
use crate::files_panel::PanelPage;
use crate::git_state;
use crate::test_support::scratch_project::{Scratch, git, scratch};
use crate::workspace::tests::show_window_in;
use crate::workspace::{Workspace, always_read_as_in_front};
use crate::workspace_state::change;

/// Changes under Branch, listing `committed.txt` and `new.txt`, of which `HEAD` lacks the second.
fn over_changes_under_branch() -> (Scratch, WindowHandle<Workspace>) {
    let mut scratch = scratch();
    let repository = WorktreeId::new(&scratch.repository);
    git(&repository, &["checkout", "-q", "-b", "feature"]);
    std::fs::write(repository.join("committed.txt"), "a\n").unwrap();
    git(&repository, &["add", "committed.txt"]);
    git(&repository, &["commit", "-q", "-m", "second"]);
    std::fs::write(repository.join("new.txt"), "a\n").unwrap();
    let window = show_window_in(&mut scratch.cx);
    scratch.cx.update(|cx| {
        change(cx, |store| {
            store.select_worktree(Some(&repository));
            store.set_shows_files_panel(true);
            store.set_change_scope(ChangeScope::Branch);
            store.set_files_panel_mode(PanelPage::Changes.mode());
        });
        always_read_as_in_front(cx);
        git_state::start(cx);
    });
    scratch.until(|cx| {
        cx.executor().advance_clock(Duration::from_secs(5));
        window
            .update(cx, |workspace, _, cx| {
                let panel = workspace.files_panel().read(cx);
                let held = panel.last_listing(&repository, cx);
                held.is_some_and(|it| it.files.changes.len() == 2)
            })
            .unwrap()
    });
    (scratch, window)
}

fn listed(
    window: WindowHandle<Workspace>,
    cx: &mut TestAppContext,
) -> (Vec<String>, Option<EmptyReason>) {
    window
        .update(cx, |workspace, _, cx| {
            let switcher = workspace.quick_switcher().unwrap().clone();
            let results = switcher.update(cx, |switcher, cx| switcher.results(cx));
            (results.listed_titles(), results.empty_reason)
        })
        .unwrap()
}

#[test]
fn a_file_the_branch_committed_is_searched_at_once_and_never_listed_as_changed() {
    let (mut scratch, window) = over_changes_under_branch();
    let type_text = |text: &'static str, cx: &mut TestAppContext| {
        window
            .update(cx, |workspace, _, cx| {
                let switcher = workspace.quick_switcher().unwrap().clone();
                switcher.update(cx, |switcher, cx| switcher.type_text(text, cx));
            })
            .unwrap();
    };
    window
        .update(&mut scratch.cx, |workspace, window, cx| {
            workspace.show_quick_switcher(Some(SwitcherScope::Files), window, cx);
        })
        .unwrap();

    let reading = (Vec::new(), Some(EmptyReason::ReadingFiles));
    assert_eq!(listed(window, &mut scratch.cx), reading);
    type_text("committed", &mut scratch.cx);
    assert_eq!(listed(window, &mut scratch.cx).0, ["committed.txt"]);
    type_text("", &mut scratch.cx);

    scratch.until(|cx| listed(window, cx).0 == ["new.txt"]);
}
