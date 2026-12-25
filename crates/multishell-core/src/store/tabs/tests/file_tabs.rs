use super::*;

fn open_file(store: &mut WorkspaceStore, path: &str, worktree: &WorktreeId) -> FileTab {
    store.open_file_tab(path, worktree).unwrap()
}

fn open_all_changes(store: &mut WorkspaceStore, worktree: &WorktreeId) -> AllChangesTab {
    store.open_all_changes_tab(worktree).unwrap()
}

fn shown_in_focused_group(store: &WorkspaceStore, worktree: &WorktreeId) -> Option<TabId> {
    store
        .workspace()
        .focused_group(worktree)
        .and_then(|group| group.shown_tab_id)
}

#[test]
fn a_file_opens_last_in_the_focused_group_and_makes_no_session() {
    let (mut store, worktree) = demo_store();
    let shell = open(&mut store, &worktree);

    let file = open_file(&mut store, "Sources/App.swift", &worktree);

    let group = focused_group(&store, &worktree).unwrap();
    assert_eq!(strip(&store, group), vec![shell.id, file.id]);
    assert_eq!(shown(&store, group), Some(file.id));
    assert_eq!(store.workspace().sessions.len(), 1);
    assert_eq!(
        active_tab(&store, &worktree),
        None,
        "no terminal tab is in front"
    );
    check_invariants(store.workspace(), "file opened");
}

#[test]
fn opening_a_file_already_open_turns_to_its_tab() {
    let (mut store, worktree) = demo_store();
    let file = open_file(&mut store, "README.md", &worktree);
    open(&mut store, &worktree);

    let again = open_file(&mut store, "README.md", &worktree);

    assert_eq!(again.id, file.id);
    assert_eq!(store.workspace().file_tabs.len(), 1);
    assert_eq!(shown_in_focused_group(&store, &worktree), Some(file.id));
}

#[test]
fn a_path_leaving_the_worktree_opens_no_tab() {
    let (mut store, worktree) = demo_store();

    for path in ["", "../secret", "/etc/hosts", "a//b", "a/./b"] {
        assert!(store.open_file_tab(path, &worktree).is_none(), "{path}");
    }
    assert!(store.workspace().file_tabs.is_empty());
}

#[test]
fn a_group_of_file_tabs_alone_stands_and_closes_with_its_last_one() {
    let (mut store, worktree) = demo_store();
    let first = open_file(&mut store, "a.txt", &worktree);
    let second = open_file(&mut store, "b.txt", &worktree);

    store.close_tab(second.id);

    assert_eq!(
        shown(&store, first_group(&store, &worktree)),
        Some(first.id)
    );
    store.close_tab(first.id);
    assert!(group_ids(&store, &worktree).is_empty());
    check_invariants(store.workspace(), "closed");
}

#[test]
fn file_and_terminal_tabs_reorder_together_and_the_list_follows_for_an_older_build() {
    let (mut store, worktree) = demo_store();
    let one = open(&mut store, &worktree);
    let file = open_file(&mut store, "a.txt", &worktree);
    let two = open(&mut store, &worktree);

    assert!(store.move_tab(two.id, TabPlacement::Before, file.id));
    assert!(store.move_tab(one.id, TabPlacement::After, file.id));

    let group = first_group(&store, &worktree);
    assert_eq!(strip(&store, group), vec![two.id, file.id, one.id]);
    let terminals: Vec<TabId> = store.workspace().tabs.iter().map(|it| it.id).collect();
    assert_eq!(terminals, vec![two.id, one.id]);
    check_invariants(store.workspace(), "reordered");
}

#[test]
fn a_file_tab_moves_to_a_new_group_but_never_to_another_worktree() {
    let (mut store, main, other) = two_worktree_store();
    open(&mut store, &main);
    let file = open_file(&mut store, "a.txt", &main);
    let first = first_group(&store, &main);

    assert!(!store.move_tab_to_worktree(file.id, &other));
    let made = store
        .move_tab_to_new_group(file.id, TabPlacement::After, first)
        .unwrap();

    let moved = &store.workspace().file_tabs[0];
    assert_eq!(moved.group_id, made);
    assert_eq!(moved.worktree_id, main);
    assert_eq!(focused_group(&store, &main), Some(made));
    check_invariants(store.workspace(), "new group");
}

#[test]
fn a_discarded_worktree_takes_its_file_tabs() {
    let (mut store, worktree) = demo_store();
    open_file(&mut store, "a.txt", &worktree);

    store.replace_worktrees(
        Vec::new(),
        &ProjectId::new("/repos/demo"),
        &Default::default(),
    );

    assert!(store.workspace().file_tabs.is_empty());
}

#[test]
fn a_closed_file_tab_hands_its_place_to_the_tab_that_slid_in() {
    let (mut store, worktree) = demo_store();
    let shell = open(&mut store, &worktree);
    let file = open_file(&mut store, "a.txt", &worktree);
    let last = open(&mut store, &worktree);
    store.activate_tab(file.id);

    store.close_tab(file.id);

    assert_eq!(shown(&store, first_group(&store, &worktree)), Some(last.id));
    let terminals: Vec<TabId> = store.workspace().tabs.iter().map(|it| it.id).collect();
    assert_eq!(terminals, vec![shell.id, last.id]);
}

#[test]
fn an_all_changes_tab_opens_last_in_the_focused_group_and_makes_no_session() {
    let (mut store, worktree) = demo_store();
    let shell = open(&mut store, &worktree);

    let all_changes = open_all_changes(&mut store, &worktree);

    let group = focused_group(&store, &worktree).unwrap();
    assert_eq!(strip(&store, group), vec![shell.id, all_changes.id]);
    assert_eq!(shown(&store, group), Some(all_changes.id));
    assert_eq!(store.workspace().sessions.len(), 1);
    assert_eq!(
        active_tab(&store, &worktree),
        None,
        "no terminal tab is in front"
    );
    check_invariants(store.workspace(), "All changes opened");
}

#[test]
fn opening_all_changes_again_turns_to_the_worktrees_one_tab() {
    let (mut store, worktree) = demo_store();
    let first = open_all_changes(&mut store, &worktree);
    open(&mut store, &worktree);

    let again = open_all_changes(&mut store, &worktree);

    assert_eq!(again.id, first.id);
    assert_eq!(store.workspace().all_changes_tabs.len(), 1);
    assert_eq!(shown_in_focused_group(&store, &worktree), Some(first.id));
}

#[test]
fn each_worktree_has_an_all_changes_tab_of_its_own() {
    let (mut store, main, other) = two_worktree_store();

    let main_tab = open_all_changes(&mut store, &main);
    let other_tab = open_all_changes(&mut store, &other);

    assert_ne!(main_tab.id, other_tab.id);
    assert_eq!(store.workspace().all_changes_tabs.len(), 2);
    check_invariants(store.workspace(), "two worktrees");
}

#[test]
fn a_worktree_not_listed_opens_no_all_changes_tab() {
    let (mut store, _) = demo_store();

    assert!(
        store
            .open_all_changes_tab(&WorktreeId::new("/repos/gone"))
            .is_none()
    );
    assert!(store.workspace().all_changes_tabs.is_empty());
}

#[test]
fn a_closed_all_changes_tab_hands_its_place_to_the_tab_that_slid_in() {
    let (mut store, worktree) = demo_store();
    let shell = open(&mut store, &worktree);
    let all_changes = open_all_changes(&mut store, &worktree);
    let last = open(&mut store, &worktree);
    store.activate_tab(all_changes.id);

    store.close_tab(all_changes.id);

    assert!(store.workspace().all_changes_tabs.is_empty());
    assert_eq!(shown(&store, first_group(&store, &worktree)), Some(last.id));
    let terminals: Vec<TabId> = store.workspace().tabs.iter().map(|it| it.id).collect();
    assert_eq!(terminals, vec![shell.id, last.id]);
    check_invariants(store.workspace(), "closed");
}

#[test]
fn a_group_holding_only_the_all_changes_tab_closes_with_it() {
    let (mut store, worktree) = demo_store();
    let all_changes = open_all_changes(&mut store, &worktree);

    store.close_tab(all_changes.id);

    assert!(group_ids(&store, &worktree).is_empty());
    check_invariants(store.workspace(), "closed");
}

#[test]
fn the_all_changes_tab_reorders_among_the_other_kinds() {
    let (mut store, worktree) = demo_store();
    let shell = open(&mut store, &worktree);
    let file = open_file(&mut store, "a.txt", &worktree);
    let all_changes = open_all_changes(&mut store, &worktree);

    assert!(store.move_tab(all_changes.id, TabPlacement::Before, shell.id));
    assert!(store.move_tab(file.id, TabPlacement::Before, all_changes.id));

    let group = first_group(&store, &worktree);
    assert_eq!(
        strip(&store, group),
        vec![file.id, all_changes.id, shell.id]
    );
    check_invariants(store.workspace(), "reordered");
}

#[test]
fn the_all_changes_tab_moves_to_a_new_group_but_never_to_another_worktree() {
    let (mut store, main, other) = two_worktree_store();
    open(&mut store, &main);
    let all_changes = open_all_changes(&mut store, &main);
    let first = first_group(&store, &main);

    assert!(!store.move_tab_to_worktree(all_changes.id, &other));
    let made = store
        .move_tab_to_new_group(all_changes.id, TabPlacement::After, first)
        .unwrap();

    let moved = &store.workspace().all_changes_tabs[0];
    assert_eq!(moved.group_id, made);
    assert_eq!(moved.worktree_id, main);
    check_invariants(store.workspace(), "new group");
}

#[test]
fn a_discarded_worktree_takes_its_all_changes_tab() {
    let (mut store, worktree) = demo_store();
    open_all_changes(&mut store, &worktree);

    store.replace_worktrees(
        Vec::new(),
        &ProjectId::new("/repos/demo"),
        &Default::default(),
    );

    assert!(store.workspace().all_changes_tabs.is_empty());
}

#[test]
fn the_quit_writes_each_open_file_tabs_scroll_and_leaves_tabs_with_none_as_they_were() {
    let (mut store, worktree) = demo_store();
    let scrolled = open_file(&mut store, "a.rs", &worktree);
    let untouched = open_file(&mut store, "b.rs", &worktree);
    let scroll = crate::model::tabs::FileTabScroll {
        line: 40,
        is_committed_line: false,
        rows_from_line: 0.5,
        x: 12.0,
    };

    store.set_file_tab_scrolls(&std::collections::HashMap::from([(scrolled.id, scroll)]));

    let tab = |id| {
        store
            .workspace()
            .file_tabs
            .iter()
            .find(|tab| tab.id == id)
            .cloned()
    };
    assert_eq!(tab(scrolled.id).and_then(|tab| tab.scroll), Some(scroll));
    assert_eq!(tab(untouched.id).and_then(|tab| tab.scroll), None);
}

#[test]
fn the_quit_writes_an_all_changes_tabs_scroll_and_a_relaunch_reads_it_under_the_same_key() {
    let (mut store, worktree) = demo_store();
    open_all_changes(&mut store, &worktree);
    let scroll = crate::model::tabs::AllChangesScroll {
        path: "Sources/App.swift".to_owned(),
        scroll: crate::model::tabs::FileTabScroll {
            line: 40,
            is_committed_line: true,
            rows_from_line: 0.5,
            x: 0.0,
        },
    };

    store.set_all_changes_scrolls(&std::collections::HashMap::new());
    assert_eq!(store.workspace().all_changes_tabs[0].scroll, None);
    store.set_all_changes_scrolls(&std::collections::HashMap::from([(
        worktree,
        scroll.clone(),
    )]));

    let tab = &store.workspace().all_changes_tabs[0];
    let written = serde_json::to_value(tab).unwrap();
    assert_eq!(
        written["scroll"],
        serde_json::json!({
            "path": "Sources/App.swift",
            "scroll": { "line": 40, "isHEADsLine": true, "rowsFromLine": 0.5, "x": 0.0 },
        })
    );
    let read: AllChangesTab = serde_json::from_value(written).unwrap();
    assert_eq!(read.scroll, Some(scroll));
}
