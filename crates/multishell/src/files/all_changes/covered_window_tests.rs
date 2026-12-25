use gpui::{Entity, WindowVisibility};
use multishell_core::model::tabs::FileTabScroll;

use super::super::covered_window_tests::{EditedFileInAWindow, PAST_ANY_PACE, shows_line};
use super::*;
use crate::workspace_state::{save_at_quit_for_test, saved_workspace};

pub(super) fn opened_in_all_changes() -> (EditedFileInAWindow, Entity<AllChangesTab>) {
    let mut opened = EditedFileInAWindow::with(|store, repository| {
        store.open_all_changes_tab(&WorktreeId::new(repository));
    });
    let (window, repository) = (opened.window(), opened.scratch.repository.clone());
    let view = window
        .update(&mut opened.scratch.cx, |workspace, _, cx| {
            let id = saved_workspace(cx).unwrap().all_changes_tabs[0].id;
            let area = workspace
                .tab_area_of(&WorktreeId::new(&repository), cx)
                .unwrap();
            area.read(cx).all_changes_tab(id).unwrap().clone()
        })
        .unwrap();
    opened.until_shown(&view, "edited");
    (opened, view)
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
fn a_burst_of_saves_starts_no_read_until_it_settles() {
    let (mut opened, view) = opened_in_all_changes();
    opened.scratch.until(|cx| {
        cx.executor().advance_clock(PAST_ANY_PACE);
        cx.run_until_parked();
        cx.read(|cx| view.read(cx).listing.is_none() && view.read(cx).reads.is_empty())
    });

    for line in ["first of the burst", "last of the burst"] {
        opened.save(line);

        assert!(opened.scratch.cx.read(|cx| view.read(cx).reads.is_empty()));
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
