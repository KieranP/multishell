use std::path::Path;
use std::time::Duration;

use gpui::{Entity, WindowVisibility};
use multishell_core::model::tabs::FileTabScroll;
use multishell_core::store::WorkspaceStore;

use super::super::covered_window_tests::{EditedFileInAWindow, PAST_ANY_PACE, shows_line};
use super::*;
use crate::test_support::scratch_project::{cut_link, git};
use crate::workspace_state::{save_at_quit_for_test, saved_workspace};

pub(super) fn opened_in_all_changes() -> (EditedFileInAWindow, Entity<AllChangesTab>) {
    let mut opened = EditedFileInAWindow::with(open_all_changes);
    let view = all_changes_in(&mut opened);
    opened.until_shown(&view, "edited");
    (opened, view)
}

fn open_all_changes(store: &mut WorkspaceStore, repository: &Path) {
    store.open_all_changes_tab(&WorktreeId::new(repository));
}

fn all_changes_in(opened: &mut EditedFileInAWindow) -> Entity<AllChangesTab> {
    let (window, repository) = (opened.window(), opened.scratch.repository.clone());
    window
        .update(&mut opened.scratch.cx, |workspace, _, cx| {
            let id = saved_workspace(cx).unwrap().all_changes_tabs[0].id;
            let area = workspace
                .tab_area_of(&WorktreeId::new(&repository), cx)
                .unwrap();
            area.read(cx).all_changes_tab(id).unwrap().clone()
        })
        .unwrap()
}

#[test]
fn all_changes_in_a_covered_window_is_owed_its_list_and_reads_until_the_window_shows() {
    let (mut opened, view) = opened_in_all_changes();

    opened.set_visibility(WindowVisibility::Hidden);
    opened.scratch.until(|cx| {
        cx.read(|cx| view.read(cx).listing.is_none() && view.read(cx).reads.is_empty())
    });
    opened.save("saved behind");
    opened.wait_out_the_pace();
    opened.scratch.cx.read(|cx| {
        let view = view.read(cx);
        assert!(view.is_list_owed && view.listing.is_none() && view.reads.is_empty());
    });
    assert!(opened.scratch.cx.read(|cx| shows_line(&view, "edited", cx)));

    opened.set_visibility(WindowVisibility::Visible);
    opened.until_shown(&view, "saved behind");
}

#[test]
fn a_window_shown_again_has_its_all_changes_tab_read_though_nothing_else_changed() {
    let mut opened = EditedFileInAWindow::with_no_git_watch(open_all_changes);
    let view = all_changes_in(&mut opened);
    opened.until_shown(&view, "edited");

    opened.set_visibility(WindowVisibility::Hidden);
    opened.save("saved behind");
    opened.wait_out_the_pace();
    opened.set_visibility(WindowVisibility::Visible);

    opened.until_shown(&view, "saved behind");
}

#[test]
fn a_changes_row_gone_from_the_list_or_from_the_next_opens_the_files_own_tab() {
    for is_list_owed in [false, true] {
        let mut opened = EditedFileInAWindow::with(|store, repository| {
            std::fs::write(repository.join("committed.rs"), "one\n").unwrap();
            git(repository, &["add", "committed.rs"]);
            git(repository, &["commit", "-q", "-m", "committed"]);
            open_all_changes(store, repository);
        });
        let view = all_changes_in(&mut opened);
        opened.until_shown(&view, "edited");
        if is_list_owed {
            opened.set_visibility(WindowVisibility::Hidden);
            opened.save("saved behind");
            opened.wait_out_the_pace();
        }
        assert_eq!(
            opened.scratch.cx.read(|cx| view.read(cx).is_list_owed),
            is_list_owed
        );

        opened
            .scratch
            .cx
            .update(|cx| view.update(cx, |view, cx| view.reveal("committed.rs", cx)));
        opened.set_visibility(WindowVisibility::Visible);

        opened.scratch.until(|cx| {
            cx.executor().advance_clock(PAST_ANY_PACE);
            cx.run_until_parked();
            cx.read(|cx| {
                let tabs = &saved_workspace(cx).unwrap().file_tabs;
                tabs.iter().any(|tab| tab.path == "committed.rs")
            })
        });
        assert!(opened.scratch.cx.read(|cx| view.read(cx).reveal.is_none()));
    }
}

#[test]
fn a_burst_of_saves_asks_for_no_list_until_it_settles() {
    let (mut opened, view) = opened_in_all_changes();
    opened.scratch.until(|cx| {
        cx.executor().advance_clock(PAST_ANY_PACE);
        cx.run_until_parked();
        cx.read(|cx| view.read(cx).listing.is_none() && view.read(cx).reads.is_empty())
    });

    for line in ["first of the burst", "last of the burst"] {
        opened.save(line);
        opened.scratch.cx.run_until_parked();

        let is_waiting = opened.scratch.cx.read(|cx| {
            let listing = view.read(cx).listing.as_ref();
            listing.map(Listing::is_waiting)
        });
        assert_eq!(is_waiting, Some(true), "{line}");
    }

    opened.until_shown(&view, "last of the burst");
}

#[test]
fn a_tab_not_shown_since_launch_is_left_at_its_saved_scroll_which_the_quit_writes_again() {
    let saved = AllChangesScroll {
        path: "a.rs".to_owned(),
        scroll: FileTabScroll {
            line: 3,
            is_committed_line: false,
            rows_from_line: 0.0,
            x: 0.0,
        },
    };
    let opened = EditedFileInAWindow::with(|store, repository| {
        store.open_all_changes_tab(&WorktreeId::new(repository));
        let scrolls = HashMap::from([(WorktreeId::new(repository), saved.clone())]);
        store.set_all_changes_scrolls(&scrolls);
        store.open_file_tab("a.rs", &WorktreeId::new(repository));
    });

    let scrolls = opened.scratch.cx.read(all_changes_scrolls);

    assert_eq!(
        scrolls.get(&WorktreeId::new(&opened.scratch.repository)),
        Some(&saved)
    );
}

#[test]
fn the_quit_saves_the_file_at_the_top_of_an_all_changes_tab() {
    let (opened, _view) = opened_in_all_changes();

    opened.scratch.cx.update(save_at_quit_for_test);

    let saved = opened.scratch.cx.read(|cx| {
        let tabs = &saved_workspace(cx).unwrap().all_changes_tabs;
        tabs[0].scroll.as_ref().map(|scroll| scroll.path.clone())
    });
    assert_eq!(saved.as_deref(), Some("a.rs"));
}

#[test]
fn a_list_the_connection_cut_off_sets_no_pace_for_the_next() {
    let (mut opened, daemon) = EditedFileInAWindow::stalled_on_a_host(open_all_changes);
    let view = all_changes_in(&mut opened);
    assert!(opened.scratch.cx.read(|cx| view.read(cx).listing.is_some()));

    opened.scratch.cx.update(|cx| cut_link(&daemon, cx));
    opened
        .scratch
        .until(|cx| cx.read(|cx| view.read(cx).listing.is_none()));

    let cost = opened
        .scratch
        .cx
        .read(|cx| view.read(cx).list_pace.last_cost);
    assert_eq!(cost, Duration::ZERO);
}
