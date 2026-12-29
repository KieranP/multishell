use std::sync::Arc;

use multishell_git::{ChangeKind, FileChange, FileLines};

use super::super::file_tree::FileTree;
use super::*;

const LARGE: usize = 20_000;

fn files(count: usize) -> FileListing {
    FileListing {
        tracked: (0..count).map(|it| format!("src/f{it:06}.rs")).collect(),
        ..FileListing::default()
    }
}

fn show(listing: FileListing, panel: &mut PanelWindow) {
    panel.update(|panel, cx| {
        let (_, state) = panel.shown_state_mut().unwrap();
        state.show_listing(LandedListing::new(listing, ChangesSince::Head));
        state.filter = "rs".to_owned();
        cx.notify();
    });
}

fn count_drawn(panel: &mut PanelWindow) -> usize {
    panel.update(|panel, cx| panel.drawn_rows(PanelPage::Files, cx).len())
}

fn files_tree(panel: &mut PanelWindow) -> Arc<FileTree> {
    panel.update(|panel, _| {
        let state = panel.shown_state().unwrap();
        state.files_tree.tree_for_test().unwrap()
    })
}

#[test]
fn the_tree_is_kept_as_counts_opened_folders_and_the_filter_move_and_its_rows_follow() {
    let mut panel = panel_window();
    show(files(2), &mut panel);
    assert_eq!(count_drawn(&mut panel), 2);
    let tree = files_tree(&mut panel);

    let mut edited = files(2);
    edited.changes = vec![FileChange {
        path: "src/f000001.rs".to_owned(),
        kind: ChangeKind::Modified,
        lines: FileLines::Counted {
            insertions: 3,
            deletions: 0,
        },
    }];
    show(edited, &mut panel);
    panel.update(|panel, cx| {
        panel.set_filter("", cx);
        assert!(panel.set_folder_expanded("src", true, cx));
    });

    let rows = panel.update(|panel, cx| panel.drawn_rows(PanelPage::Files, cx));
    let inside: Vec<_> = rows
        .iter()
        .map(|it| (it.name.as_str(), it.change))
        .collect();
    assert_eq!(
        inside,
        [
            ("src", None),
            ("f000000.rs", None),
            ("f000001.rs", Some(ChangeKind::Modified)),
        ]
    );
    assert!(Arc::ptr_eq(&tree, &files_tree(&mut panel)));
}

#[test]
fn a_new_file_is_listed_in_a_tree_built_again() {
    let mut panel = panel_window();
    show(files(2), &mut panel);
    assert_eq!(count_drawn(&mut panel), 2);

    show(files(3), &mut panel);

    assert_eq!(count_drawn(&mut panel), 3);
}

#[test]
fn a_large_tree_is_built_off_the_main_thread_with_the_last_ones_rows_drawn_meanwhile() {
    let mut panel = panel_window();
    show(files(2), &mut panel);
    assert_eq!(count_drawn(&mut panel), 2);

    panel.update(|panel, cx| {
        let (_, state) = panel.shown_state_mut().unwrap();
        state.show_listing(LandedListing::new(files(LARGE), ChangesSince::Head));
        assert_eq!(panel.drawn_rows(PanelPage::Files, cx).len(), 2);
    });
    panel.cx.run_until_parked();

    assert_eq!(count_drawn(&mut panel), LARGE);
}

#[test]
fn paths_that_move_while_a_large_tree_is_built_are_built_after_it() {
    let mut panel = panel_window();
    panel.update(|panel, cx| {
        for count in [LARGE, LARGE + 1] {
            let (_, state) = panel.shown_state_mut().unwrap();
            state.filter = "rs".to_owned();
            state.show_listing(LandedListing::new(files(count), ChangesSince::Head));
            assert_eq!(panel.drawn_rows(PanelPage::Files, cx).len(), 0);
        }
    });
    panel.cx.run_until_parked();

    assert_eq!(count_drawn(&mut panel), LARGE + 1);
}

#[test]
fn whoever_acts_on_a_row_is_given_the_paths_listed_now_and_an_older_build_changes_nothing() {
    let mut panel = panel_window();
    panel.update(|panel, cx| {
        let (_, state) = panel.shown_state_mut().unwrap();
        state.filter = "rs".to_owned();
        state.show_listing(LandedListing::new(files(LARGE), ChangesSince::Head));
        panel.drawn_rows(PanelPage::Files, cx);
        let (_, state) = panel.shown_state_mut().unwrap();
        state.show_listing(LandedListing::new(files(LARGE + 1), ChangesSince::Head));

        assert_eq!(panel.rows(PanelPage::Files, cx).len(), LARGE + 1);
    });
    let tree = files_tree(&mut panel);
    panel.cx.run_until_parked();

    assert_eq!(count_drawn(&mut panel), LARGE + 1);
    assert!(Arc::ptr_eq(&tree, &files_tree(&mut panel)));
}
