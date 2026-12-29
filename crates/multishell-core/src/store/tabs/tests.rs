use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::*;
use crate::model::project::Project;
use crate::model::tabs::{PaneNode, TabId};
use crate::model::workspace::test_support::check_invariants;
use crate::shared::cycle_direction::CycleDirection;
use crate::store::tests::demo_store;

mod file_tabs;

/// `/repos/demo` with a second worktree, `/repos/feature`.
fn two_worktree_store() -> (WorkspaceStore, WorktreeId, WorktreeId) {
    let (mut store, main) = demo_store();
    let feature = Worktree::new(
        Path::new("/repos/feature"),
        ProjectId::new("/repos/demo"),
        "b".to_owned(),
    );
    let feature_id = feature.id().clone();
    store.workspace.worktrees.push(feature);
    store.workspace.settle_port_blocks(&BTreeSet::new());
    (store, main, feature_id)
}

fn open(store: &mut WorkspaceStore, worktree: &WorktreeId) -> TerminalTab {
    store.open_tab(worktree, None, None).unwrap()
}

fn first_group(store: &WorkspaceStore, worktree: &WorktreeId) -> GroupId {
    store.workspace().groups_in(worktree).next().unwrap().id
}

fn group_ids(store: &WorkspaceStore, worktree: &WorktreeId) -> Vec<GroupId> {
    store
        .workspace()
        .groups_in(worktree)
        .map(|it| it.id)
        .collect()
}

fn strip(store: &WorkspaceStore, group: GroupId) -> Vec<TabId> {
    store.workspace().tab_ids_in_group(group)
}

fn shown(store: &WorkspaceStore, group: GroupId) -> Option<TabId> {
    store
        .workspace()
        .group(group)
        .and_then(|it| it.shown_tab_id)
}

fn focused_group(store: &WorkspaceStore, worktree: &WorktreeId) -> Option<GroupId> {
    store.workspace().focused_group(worktree).map(|it| it.id)
}

fn active_tab(store: &WorkspaceStore, worktree: &WorktreeId) -> Option<TabId> {
    store.workspace().active_tab(worktree).map(|it| it.id)
}

fn tab(store: &WorkspaceStore, id: TabId) -> &TerminalTab {
    store.workspace().tab(id).unwrap()
}

#[test]
fn the_first_tab_of_a_worktree_opens_a_group_for_itself() {
    let (mut store, worktree) = demo_store();
    let opened = open(&mut store, &worktree);

    let groups = group_ids(&store, &worktree);
    assert_eq!(groups.len(), 1);
    assert_eq!(shown(&store, groups[0]), Some(opened.id));
    assert_eq!(focused_group(&store, &worktree), Some(groups[0]));
    assert_eq!(tab(&store, opened.id).group_id, groups[0]);
    check_invariants(store.workspace(), "first tab");
}

#[test]
fn a_tab_dropped_on_a_band_gets_a_group_of_its_own_to_that_side() {
    let (mut store, worktree) = demo_store();
    let staying = open(&mut store, &worktree);
    let moving = open(&mut store, &worktree);
    let first = first_group(&store, &worktree);

    let made = store
        .move_tab_to_new_group(moving.id, TabPlacement::After, first)
        .unwrap();

    assert_eq!(group_ids(&store, &worktree), [first, made]);
    assert_eq!(strip(&store, first), [staying.id]);
    assert_eq!(strip(&store, made), [moving.id]);
    assert_eq!(shown(&store, first), Some(staying.id));
    assert_eq!(shown(&store, made), Some(moving.id));
    assert_eq!(focused_group(&store, &worktree), Some(made));
    check_invariants(store.workspace(), "new group");
}

#[test]
fn splitting_a_tab_in_another_group_moves_the_keyboard_to_that_group() {
    let (mut store, worktree) = demo_store();
    let staying = open(&mut store, &worktree);
    let moving = open(&mut store, &worktree);
    let first = first_group(&store, &worktree);
    store.move_tab_to_new_group(moving.id, TabPlacement::After, first);

    let added = store
        .split_focused_pane(staying.id, SplitAxis::Horizontal)
        .unwrap();

    assert_eq!(focused_group(&store, &worktree), Some(first));
    assert_eq!(tab(&store, staying.id).focused_session_id, added);
}

#[test]
fn a_tab_moved_to_another_worktree_brings_that_worktree_into_view() {
    let (mut store, main, feature) = two_worktree_store();
    store.select_worktree(Some(&main));
    let moving = open(&mut store, &main);

    assert!(store.move_tab_to_worktree(moving.id, &feature));

    assert_eq!(
        store.workspace().selected_worktree_id.as_deref(),
        Some(feature.as_path())
    );
}

#[test]
fn a_new_group_takes_half_the_width_of_the_one_it_landed_beside() {
    let (mut store, worktree) = demo_store();
    open(&mut store, &worktree);
    let moving = open(&mut store, &worktree);
    let first = first_group(&store, &worktree);
    let before = store.workspace().group(first).unwrap().weight;

    store.move_tab_to_new_group(moving.id, TabPlacement::Before, first);

    let weights: Vec<f64> = store
        .workspace()
        .groups_in(&worktree)
        .map(|it| it.weight)
        .collect();
    assert_eq!(weights, [before / 2.0, before / 2.0]);
}

#[test]
fn a_group_will_not_hand_over_its_only_tab() {
    let (mut store, worktree) = demo_store();
    let only_tab = open(&mut store, &worktree);
    let only = first_group(&store, &worktree);
    let before = store.workspace().clone();

    assert_eq!(
        store.move_tab_to_new_group(only_tab.id, TabPlacement::After, only),
        None
    );
    assert_eq!(
        store.move_tab_to_new_group(TabId::new(), TabPlacement::After, only),
        None
    );
    assert_eq!(
        store.move_tab_to_new_group(only_tab.id, TabPlacement::After, GroupId::new()),
        None
    );
    assert_eq!(*store.workspace(), before);
}

#[test]
fn the_only_tab_of_a_group_may_still_land_beside_another() {
    let (mut store, worktree) = demo_store();
    let staying = open(&mut store, &worktree);
    let moving = open(&mut store, &worktree);
    let first = first_group(&store, &worktree);
    let second = store
        .move_tab_to_new_group(moving.id, TabPlacement::After, first)
        .unwrap();

    let third = store
        .move_tab_to_new_group(moving.id, TabPlacement::Before, first)
        .unwrap();

    assert!(store.workspace().group(second).is_none());
    assert_eq!(group_ids(&store, &worktree), [third, first]);
    assert_eq!(strip(&store, first), [staying.id]);
    check_invariants(store.workspace(), "group moved along");
}

#[test]
fn a_group_goes_when_its_last_tab_leaves() {
    let (mut store, worktree) = demo_store();
    let staying = open(&mut store, &worktree);
    let moving = open(&mut store, &worktree);
    let first = first_group(&store, &worktree);
    let second = store
        .move_tab_to_new_group(moving.id, TabPlacement::After, first)
        .unwrap();

    assert!(store.move_tab(moving.id, TabPlacement::Before, staying.id));

    assert_eq!(group_ids(&store, &worktree), [first]);
    assert!(store.workspace().group(second).is_none());
    assert_eq!(strip(&store, first), [moving.id, staying.id]);
    assert_eq!(focused_group(&store, &worktree), Some(first));
    check_invariants(store.workspace(), "group emptied by a move");
}

#[test]
fn closing_the_last_tab_of_a_group_takes_the_group_with_it() {
    let (mut store, worktree) = demo_store();
    open(&mut store, &worktree);
    let moving = open(&mut store, &worktree);
    let first = first_group(&store, &worktree);
    store.move_tab_to_new_group(moving.id, TabPlacement::After, first);

    store.close_tab(moving.id);

    assert_eq!(group_ids(&store, &worktree), [first]);
    assert_eq!(focused_group(&store, &worktree), Some(first));
    check_invariants(store.workspace(), "group emptied by a close");
}

#[test]
fn the_focus_goes_to_the_group_that_took_the_closed_ones_place() {
    let (mut store, worktree) = demo_store();
    let a = open(&mut store, &worktree);
    let b = open(&mut store, &worktree);
    let c = open(&mut store, &worktree);
    let first = first_group(&store, &worktree);
    let middle = store
        .move_tab_to_new_group(b.id, TabPlacement::After, first)
        .unwrap();
    let last = store
        .move_tab_to_new_group(c.id, TabPlacement::After, middle)
        .unwrap();
    assert_eq!(group_ids(&store, &worktree), [first, middle, last]);

    store.focus_group(middle);
    store.close_tab(b.id);
    assert_eq!(
        focused_group(&store, &worktree),
        Some(last),
        "from the right"
    );

    store.focus_group(last);
    store.close_tab(c.id);
    assert_eq!(
        focused_group(&store, &worktree),
        Some(first),
        "from the left"
    );
    let left: Vec<TabId> = store.workspace().tabs.iter().map(|it| it.id).collect();
    assert_eq!(left, [a.id]);
}

#[test]
fn a_tab_dropped_on_another_groups_tab_lands_there_and_is_worked_in() {
    let (mut store, worktree) = demo_store();
    let anchor = open(&mut store, &worktree);
    let neighbour = open(&mut store, &worktree);
    let moving = open(&mut store, &worktree);
    let first = first_group(&store, &worktree);
    let second = store
        .move_tab_to_new_group(moving.id, TabPlacement::After, first)
        .unwrap();
    store.focus_group(second);

    store.move_tab(moving.id, TabPlacement::After, anchor.id);

    assert_eq!(strip(&store, first), [anchor.id, moving.id, neighbour.id]);
    assert!(store.workspace().group(second).is_none());
    assert_eq!(active_tab(&store, &worktree), Some(moving.id));
    check_invariants(store.workspace(), "cross-group drop");
}

#[test]
fn a_tab_dropped_on_a_groups_strip_lands_last_there() {
    let (mut store, worktree) = demo_store();
    let settled = open(&mut store, &worktree);
    let moving = open(&mut store, &worktree);
    let first = first_group(&store, &worktree);
    let second = store
        .move_tab_to_new_group(moving.id, TabPlacement::After, first)
        .unwrap();

    assert!(store.move_tab_to_end_of(moving.id, first));

    assert_eq!(strip(&store, first), [settled.id, moving.id]);
    assert!(store.workspace().group(second).is_none());
    assert!(!store.move_tab_to_end_of(moving.id, first), "already there");
    assert!(!store.move_tab_to_end_of(moving.id, GroupId::new()));
}

#[test]
fn reordering_inside_one_group_leaves_the_active_tab_alone() {
    let (mut store, worktree) = demo_store();
    let first = open(&mut store, &worktree);
    let second = open(&mut store, &worktree);
    assert_eq!(active_tab(&store, &worktree), Some(second.id));

    store.move_tab(first.id, TabPlacement::After, second.id);

    let order: Vec<TabId> = store
        .workspace()
        .tabs_in(&worktree)
        .map(|it| it.id)
        .collect();
    assert_eq!(order, [second.id, first.id]);
    assert_eq!(active_tab(&store, &worktree), Some(second.id));
}

#[test]
fn a_new_tab_opens_last_in_the_group_it_was_asked_for_and_focuses_it() {
    let (mut store, worktree) = demo_store();
    open(&mut store, &worktree);
    let moving = open(&mut store, &worktree);
    let first = first_group(&store, &worktree);
    let second = store
        .move_tab_to_new_group(moving.id, TabPlacement::After, first)
        .unwrap();

    let opened = store.open_tab(&worktree, Some(first), None).unwrap();

    assert_eq!(tab(&store, opened.id).group_id, first);
    assert_eq!(strip(&store, first).last(), Some(&opened.id));
    assert_eq!(focused_group(&store, &worktree), Some(first));
    assert_eq!(shown(&store, second), Some(moving.id));
}

#[test]
fn a_tab_is_not_opened_in_another_worktrees_group() {
    let (mut store, main, other) = two_worktree_store();
    open(&mut store, &main);
    let foreign = first_group(&store, &main);

    assert!(store.open_tab(&other, Some(foreign), None).is_none());
    assert_eq!(store.workspace().tabs_in(&other).count(), 0);
    assert_eq!(store.workspace().sessions_in(&other).count(), 0);
}

#[test]
fn group_weights_are_written_back_in_order_and_unusable_ones_refused() {
    let (mut store, worktree) = demo_store();
    open(&mut store, &worktree);
    let moving = open(&mut store, &worktree);
    let first = first_group(&store, &worktree);
    store.move_tab_to_new_group(moving.id, TabPlacement::After, first);
    let weights = |store: &WorkspaceStore| -> Vec<f64> {
        store
            .workspace()
            .groups_in(&worktree)
            .map(|it| it.weight)
            .collect()
    };

    store.set_group_weights(&[3.0, 1.0], &worktree);
    assert_eq!(weights(&store), [3.0, 1.0]);

    store.set_group_weights(&[1.0], &worktree);
    store.set_group_weights(&[1.0, 0.0], &worktree);
    store.set_group_weights(&[f64::NAN, 1.0], &worktree);
    assert_eq!(weights(&store), [3.0, 1.0]);
}

#[test]
fn a_click_in_a_pane_focuses_its_group() {
    let (mut store, worktree) = demo_store();
    let staying = open(&mut store, &worktree);
    let moving = open(&mut store, &worktree);
    let first = first_group(&store, &worktree);
    let second = store
        .move_tab_to_new_group(moving.id, TabPlacement::After, first)
        .unwrap();
    assert_eq!(focused_group(&store, &worktree), Some(second));

    assert!(store.focus_session(staying.focused_session_id));

    assert_eq!(focused_group(&store, &worktree), Some(first));
    assert_eq!(active_tab(&store, &worktree), Some(staying.id));
}

#[test]
fn a_tab_dragged_to_another_worktree_lands_in_its_focused_group() {
    let (mut store, main, feature) = two_worktree_store();
    let settled = open(&mut store, &feature);
    let second = open(&mut store, &feature);
    let first_group_id = first_group(&store, &feature);
    let second_group = store
        .move_tab_to_new_group(second.id, TabPlacement::After, first_group_id)
        .unwrap();
    store.focus_group(first_group_id);
    let moving = open(&mut store, &main);

    assert!(store.move_tab_to_worktree(moving.id, &feature));

    assert_eq!(tab(&store, moving.id).group_id, first_group_id);
    assert_eq!(strip(&store, first_group_id), [settled.id, moving.id]);
    assert_eq!(shown(&store, second_group), Some(second.id));
    assert_eq!(store.workspace().groups_in(&main).count(), 0);
    assert!(
        !store
            .workspace()
            .focused_group_by_worktree
            .contains_key(&main)
    );
    check_invariants(store.workspace(), "moved between worktrees");
}

#[test]
fn a_removed_worktree_takes_its_groups() {
    let (mut store, worktree) = demo_store();
    open(&mut store, &worktree);
    let moving = open(&mut store, &worktree);
    let first = first_group(&store, &worktree);
    store.move_tab_to_new_group(moving.id, TabPlacement::After, first);

    store.replace_worktrees(
        Vec::new(),
        &ProjectId::new("/repos/demo"),
        &Default::default(),
    );

    assert!(store.workspace().tab_groups.is_empty());
    assert!(store.workspace().focused_group_by_worktree.is_empty());
    check_invariants(store.workspace(), "worktree removed");
}

#[test]
fn only_one_tab_per_group_counts_as_shown() {
    let (mut store, worktree) = demo_store();
    let hidden = open(&mut store, &worktree);
    let shown_tab = open(&mut store, &worktree);
    let moving = open(&mut store, &worktree);
    let first = first_group(&store, &worktree);
    store.move_tab_to_new_group(moving.id, TabPlacement::After, first);
    store.activate_tab(shown_tab.id);

    let on_screen: Vec<TabId> = store
        .workspace()
        .shown_tabs(&worktree)
        .iter()
        .map(TabRef::id)
        .collect();
    assert_eq!(on_screen, [shown_tab.id, moving.id]);
    assert!(!on_screen.contains(&hidden.id));
}

#[test]
fn closing_a_pane_of_the_last_tab_of_a_group_takes_the_group() {
    let (mut store, worktree) = demo_store();
    open(&mut store, &worktree);
    let moving = open(&mut store, &worktree);
    let first = first_group(&store, &worktree);
    store.move_tab_to_new_group(moving.id, TabPlacement::After, first);

    store.close_session(moving.focused_session_id);

    assert_eq!(group_ids(&store, &worktree), [first]);
    check_invariants(store.workspace(), "last pane of a group");
}

#[test]
fn closing_the_last_pane_closes_its_tab_and_session() {
    let (mut store, worktree) = demo_store();
    let opened = open(&mut store, &worktree);

    store.close_session(opened.focused_session_id);

    assert!(store.workspace().tabs.is_empty());
    assert!(store.workspace().sessions.is_empty());
}

#[test]
fn closing_one_side_of_a_split_keeps_the_tab() {
    let (mut store, worktree) = demo_store();
    let opened = open(&mut store, &worktree);
    let original = opened.focused_session_id;
    let added = store
        .split_focused_pane(opened.id, SplitAxis::Vertical)
        .unwrap();

    store.close_session(added);

    let survivor = tab(&store, opened.id);
    assert_eq!(survivor.root, PaneNode::Terminal(original));
    assert_eq!(survivor.focused_session_id, original);
    assert_eq!(store.workspace().sessions.len(), 1);
    check_invariants(store.workspace(), "closed one side");
}

#[test]
fn closing_the_focused_pane_focuses_the_one_that_took_its_place() {
    let (mut store, worktree) = demo_store();
    let opened = open(&mut store, &worktree);
    let middle = store
        .split_focused_pane(opened.id, SplitAxis::Horizontal)
        .unwrap();
    let last = store
        .split_focused_pane(opened.id, SplitAxis::Vertical)
        .unwrap();

    store.close_session(last);

    assert_eq!(tab(&store, opened.id).focused_session_id, middle);
}

#[test]
fn closing_the_focused_first_pane_of_a_nested_split_focuses_its_sibling() {
    let (mut store, worktree) = demo_store();
    let opened = open(&mut store, &worktree);
    let middle = store
        .split_focused_pane(opened.id, SplitAxis::Horizontal)
        .unwrap();
    let last = store
        .split_focused_pane(opened.id, SplitAxis::Vertical)
        .unwrap();
    store.focus_session(middle);

    store.close_session(middle);

    assert_eq!(tab(&store, opened.id).focused_session_id, last);
}

#[test]
fn closing_the_focused_first_pane_focuses_the_next_one() {
    let (mut store, worktree) = demo_store();
    let opened = open(&mut store, &worktree);
    let first = opened.focused_session_id;
    let second = store
        .split_focused_pane(opened.id, SplitAxis::Horizontal)
        .unwrap();
    store.split_focused_pane(opened.id, SplitAxis::Horizontal);
    store.focus_session(first);

    store.close_session(first);

    assert_eq!(tab(&store, opened.id).focused_session_id, second);
}

#[test]
fn splitting_adds_a_pane_to_the_same_tab_and_focuses_it() {
    let (mut store, worktree) = demo_store();
    let opened = open(&mut store, &worktree);
    let added = store
        .split_focused_pane(opened.id, SplitAxis::Horizontal)
        .unwrap();

    assert_eq!(store.workspace().tabs.len(), 1);
    assert_eq!(tab(&store, opened.id).session_ids().len(), 2);
    assert!(!tab(&store, opened.id).root.is_leaf());
    assert_eq!(tab(&store, opened.id).focused_session_id, added);
    check_invariants(store.workspace(), "split");
}

#[test]
fn a_split_asked_for_out_of_view_leaves_the_focus_where_it_was() {
    let (mut store, worktree) = demo_store();
    let opened = open(&mut store, &worktree);
    let first = opened.focused_session_id;

    let right = store
        .split_pane(first, SplitAxis::Horizontal, None, false)
        .unwrap();
    let below = store
        .split_pane(first, SplitAxis::Vertical, None, false)
        .unwrap();

    assert_eq!(tab(&store, opened.id).focused_session_id, first);
    assert_eq!(
        tab(&store, opened.id).root,
        PaneNode::split(
            SplitAxis::Horizontal,
            vec![
                PaneNode::split(
                    SplitAxis::Vertical,
                    vec![PaneNode::Terminal(first), PaneNode::Terminal(below)]
                ),
                PaneNode::Terminal(right),
            ]
        )
    );
}

#[test]
fn split_weights_that_cannot_lay_out_a_pane_are_refused() {
    let (mut store, worktree) = demo_store();
    let opened = open(&mut store, &worktree);
    store.split_focused_pane(opened.id, SplitAxis::Horizontal);
    store.set_split_weights(&[3.0, 1.0], &[], opened.id);

    for refused in [
        [0.0, 1.0],
        [1.0, f64::NAN],
        [1.0, f64::INFINITY],
        [-1.0, 2.0],
    ] {
        store.set_split_weights(&refused, &[], opened.id);
        let weights = tab(&store, opened.id).root.weights_at(&[]);
        assert_eq!(weights, Some(vec![3.0, 1.0]), "{refused:?}");
    }
}

#[test]
fn closing_the_shown_tab_shows_its_neighbour_rather_than_the_last_tab() {
    let (mut store, worktree) = demo_store();
    let tabs: Vec<_> = (0..4).map(|_| open(&mut store, &worktree)).collect();
    store.activate_tab(tabs[1].id);

    store.close_tab(tabs[1].id);

    assert_eq!(
        shown(&store, first_group(&store, &worktree)),
        Some(tabs[2].id)
    );
    check_invariants(store.workspace(), "closed middle tab");
}

#[test]
fn closing_the_last_tab_of_a_strip_falls_back_to_the_one_before_it() {
    let (mut store, worktree) = demo_store();
    let tabs: Vec<_> = (0..3).map(|_| open(&mut store, &worktree)).collect();
    store.activate_tab(tabs[2].id);

    store.close_tab(tabs[2].id);

    assert_eq!(
        shown(&store, first_group(&store, &worktree)),
        Some(tabs[1].id)
    );
}

#[test]
fn dragging_the_shown_tab_away_leaves_its_neighbour_showing() {
    let (mut store, worktree) = demo_store();
    let tabs: Vec<_> = (0..4).map(|_| open(&mut store, &worktree)).collect();
    let first = first_group(&store, &worktree);
    store.activate_tab(tabs[1].id);

    store.move_tab_to_new_group(tabs[1].id, TabPlacement::After, first);

    assert_eq!(shown(&store, first), Some(tabs[2].id));
    check_invariants(store.workspace(), "dragged shown tab out");
}

#[test]
fn dropping_the_shown_tab_on_another_group_leaves_its_neighbour_showing() {
    let (mut store, worktree) = demo_store();
    let tabs: Vec<_> = (0..4).map(|_| open(&mut store, &worktree)).collect();
    let first = first_group(&store, &worktree);
    let made = store
        .move_tab_to_new_group(tabs[3].id, TabPlacement::After, first)
        .unwrap();
    store.activate_tab(tabs[1].id);

    store.move_tab(tabs[1].id, TabPlacement::Before, tabs[3].id);

    assert_eq!(shown(&store, first), Some(tabs[2].id));
    assert_eq!(strip(&store, made), [tabs[1].id, tabs[3].id]);
    check_invariants(store.workspace(), "moved shown tab across groups");
}

#[test]
fn closing_a_tab_nobody_was_looking_at_leaves_the_shown_one_alone() {
    let (mut store, worktree) = demo_store();
    let tabs: Vec<_> = (0..3).map(|_| open(&mut store, &worktree)).collect();
    store.activate_tab(tabs[2].id);

    store.close_tab(tabs[0].id);

    assert_eq!(
        shown(&store, first_group(&store, &worktree)),
        Some(tabs[2].id)
    );
}

#[test]
fn focusing_a_session_activates_its_tab() {
    let (mut store, worktree) = demo_store();
    let first = open(&mut store, &worktree);
    open(&mut store, &worktree);

    store.focus_session(first.focused_session_id);

    assert_eq!(active_tab(&store, &worktree), Some(first.id));
}

#[test]
fn focusing_the_session_already_focused_changes_nothing() {
    let (mut store, worktree) = demo_store();
    let first = open(&mut store, &worktree);
    open(&mut store, &worktree);
    store.focus_session(first.focused_session_id);
    let before = store.workspace().clone();

    assert!(!store.focus_session(first.focused_session_id));
    assert!(!store.activate_tab(first.id));
    assert_eq!(*store.workspace(), before);
}

#[test]
fn a_custom_title_is_kept_trimmed_and_a_blank_one_clears_it() {
    let (mut store, worktree) = demo_store();
    let opened = open(&mut store, &worktree);

    store.set_custom_title(opened.id, Some("  build  "));
    assert_eq!(
        tab(&store, opened.id).custom_title.as_deref(),
        Some("build")
    );

    store.set_custom_title(opened.id, Some("\n"));
    assert_eq!(tab(&store, opened.id).custom_title, None);
}

#[test]
fn a_titled_tab_is_saved_with_its_title_and_command() {
    let (mut store, worktree) = demo_store();
    let command = vec!["nvim".to_owned(), ".".to_owned()];

    let opened = store
        .open_titled_tab(&worktree, "Neovim", command.clone())
        .unwrap();

    let saved = store
        .workspace()
        .session(opened.focused_session_id)
        .unwrap();
    assert_eq!(saved.title, "Neovim");
    assert_eq!(saved.command, Some(command));
}

#[test]
fn a_plain_shell_is_saved_untitled_and_a_command_tab_by_its_program() {
    let (mut store, worktree) = demo_store();
    let shell = open(&mut store, &worktree);
    let command = vec!["/usr/bin/top".to_owned(), "-o".to_owned(), "cpu".to_owned()];
    let top = store
        .open_tab(&worktree, None, Some(command.clone()))
        .unwrap();

    let session = |id| store.workspace().session(id).unwrap();
    assert_eq!(session(shell.focused_session_id).title, "");
    assert_eq!(session(top.focused_session_id).title, "top");
    assert_eq!(session(top.focused_session_id).command, Some(command));
    assert_eq!(
        session(top.focused_session_id).working_directory,
        PathBuf::from("/repos/demo")
    );
}

#[test]
fn a_tab_dropped_on_another_worktrees_tab_stays_put() {
    let (mut store, main, other) = two_worktree_store();
    let a = open(&mut store, &main);
    let b = open(&mut store, &other);

    assert!(!store.move_tab(a.id, TabPlacement::Before, b.id));

    assert_eq!(store.workspace().tabs_in(&main).count(), 1);
    assert_eq!(tab(&store, b.id).worktree_id, other);
}

#[test]
fn focusing_a_session_switches_the_active_tab_but_not_the_selected_worktree() {
    let (mut store, main, other) = two_worktree_store();
    store.select_worktree(Some(&main));
    let b = open(&mut store, &other);
    let opened_later = open(&mut store, &other);
    assert_eq!(active_tab(&store, &other), Some(opened_later.id));

    store.focus_session(b.focused_session_id);

    assert_eq!(active_tab(&store, &other), Some(b.id));
    assert_eq!(store.workspace().selected_worktree_id, Some(main));
}

#[test]
fn a_tab_moved_to_another_worktree_takes_its_panes_and_lands_last() {
    let (mut store, main, feature) = two_worktree_store();
    let settled = open(&mut store, &feature);
    let moving = open(&mut store, &main);
    store.split_focused_pane(moving.id, SplitAxis::Vertical);

    assert!(store.move_tab_to_worktree(moving.id, &feature));

    assert_eq!(tab(&store, moving.id).worktree_id, feature);
    let order: Vec<TabId> = store
        .workspace()
        .tabs_in(&feature)
        .map(|it| it.id)
        .collect();
    assert_eq!(order, [settled.id, moving.id]);
    assert_eq!(store.workspace().tabs_in(&main).count(), 0);
    assert_eq!(store.workspace().sessions_in(&feature).count(), 3);
    assert_eq!(store.workspace().sessions_in(&main).count(), 0);
    assert_eq!(active_tab(&store, &feature), Some(moving.id));
    assert_eq!(
        store
            .workspace()
            .session(moving.focused_session_id)
            .unwrap()
            .working_directory,
        PathBuf::from("/repos/feature"),
        "the next launch starts it where it landed"
    );
    check_invariants(store.workspace(), "moved with panes");
}

#[test]
fn an_actions_tab_moved_to_another_worktree_is_no_actions_there() {
    let (mut store, main, feature) = two_worktree_store();
    let served = store.open_action_tab(&main, "Serve").unwrap();

    assert!(store.move_tab_to_worktree(served.id, &feature));

    assert_eq!(action_of(&store, &served), None);
}

#[test]
fn the_worktree_a_tab_leaves_falls_back_to_its_last_tab() {
    let (mut store, main, feature) = two_worktree_store();
    let first = open(&mut store, &main);
    let second = open(&mut store, &main);

    store.move_tab_to_worktree(second.id, &feature);
    assert_eq!(active_tab(&store, &main), Some(first.id));

    store.move_tab_to_worktree(first.id, &feature);
    assert_eq!(active_tab(&store, &main), None);
}

#[test]
fn a_tab_is_not_moved_to_a_worktree_that_cannot_take_it() {
    let (mut store, worktree) = demo_store();
    let opened = open(&mut store, &worktree);

    assert!(!store.move_tab_to_worktree(opened.id, &WorktreeId::new("/repos/nowhere")));
    assert!(
        !store.move_tab_to_worktree(opened.id, &worktree),
        "already there"
    );
    assert!(!store.move_tab_to_worktree(TabId::new(), &worktree));
    assert_eq!(tab(&store, opened.id).worktree_id, worktree);
}

#[test]
fn a_tab_is_not_moved_to_a_worktree_on_another_host() {
    let (mut store, worktree) = demo_store();
    let mut remote = Project::new(Path::new("/home/dev/demo"));
    remote.host = Some("linux-box".to_owned());
    let away = Worktree::new(remote.folder(), remote.id().clone(), "c".to_owned());
    let away_id = away.id().clone();
    store.workspace.projects.push(remote);
    store.workspace.worktrees.push(away);
    store.workspace.settle_port_blocks(&BTreeSet::new());
    let opened = open(&mut store, &worktree);

    assert!(!store.move_tab_to_worktree(opened.id, &away_id));
    assert_eq!(tab(&store, opened.id).worktree_id, worktree);
}

#[test]
fn the_next_tab_wraps_within_its_own_group() {
    let (mut store, worktree) = demo_store();
    let a = open(&mut store, &worktree);
    let b = open(&mut store, &worktree);
    let c = open(&mut store, &worktree);
    store.move_tab_to_new_group(c.id, TabPlacement::After, first_group(&store, &worktree));

    let next = |store: &WorkspaceStore, id, direction| {
        store
            .workspace()
            .neighbour_of_tab(id, direction)
            .map(|it| it.id())
    };
    assert_eq!(next(&store, a.id, CycleDirection::Next), Some(b.id));
    assert_eq!(next(&store, b.id, CycleDirection::Next), Some(a.id));
    assert_eq!(next(&store, a.id, CycleDirection::Previous), Some(b.id));
    assert_eq!(next(&store, c.id, CycleDirection::Next), None, "alone");
}

#[test]
fn an_action_run_again_takes_the_pane_it_had_with_a_session_of_its_own() {
    let (mut store, worktree) = demo_store();
    let ran_in = store.open_action_tab(&worktree, "Start Server").unwrap();
    let first = ran_in.focused_session_id;
    let shell = store
        .split_pane(first, SplitAxis::Vertical, None, true)
        .unwrap();
    open(&mut store, &worktree);

    let second = store.replace_action_session(first).unwrap();

    let found = store.workspace().session(second).unwrap();
    assert_eq!(found.action_name.as_deref(), Some("Start Server"));
    assert_eq!(found.title, "Start Server");
    assert_eq!(store.workspace().session(first), None);
    assert_eq!(tab(&store, ran_in.id).session_ids(), [second, shell]);
    assert_eq!(active_tab(&store, &worktree), Some(ran_in.id));
    check_invariants(store.workspace(), "an action run again");
}

#[test]
fn an_action_run_again_leaves_the_focus_in_its_tabs_other_pane_and_keeps_its_own() {
    let (mut store, worktree) = demo_store();
    let ran_in = store.open_action_tab(&worktree, "Start Server").unwrap();
    let first = ran_in.focused_session_id;
    let shell = store
        .split_pane(first, SplitAxis::Vertical, None, true)
        .unwrap();

    let second = store.replace_action_session(first).unwrap();
    assert_eq!(tab(&store, ran_in.id).focused_session_id, shell);

    store.focus_session(second);
    let third = store.replace_action_session(second).unwrap();
    assert_eq!(tab(&store, ran_in.id).focused_session_id, third);
}

#[test]
fn an_actions_tabs_follow_its_new_name_bar_one_whose_worktree_has_a_tab_of_it() {
    let (mut store, main, feature) = two_worktree_store();
    let followed = store.open_action_tab(&main, "Serve").unwrap();
    let outdone = store.open_action_tab(&feature, "Serve").unwrap();
    let holding = store.open_action_tab(&feature, "Start").unwrap();
    let other = store.open_action_tab(&main, "Test").unwrap();

    let renamed = ActionTabChange::Renamed {
        from: "Serve".to_owned(),
        to: "Start".to_owned(),
    };
    store.change_action_tabs(std::slice::from_ref(&renamed), &ProjectId::new("/other"));
    assert_eq!(action_of(&store, &followed), Some("Serve"));
    let demo = ProjectId::new("/repos/demo");
    store.change_action_tabs(&[renamed], &demo);

    assert_eq!(action_of(&store, &followed), Some("Start"));
    let title = |tab: &TerminalTab| {
        store
            .workspace()
            .session(tab.focused_session_id)
            .map(|it| it.title.as_str())
    };
    assert_eq!(title(&followed), Some("Start"));
    assert_eq!(action_of(&store, &outdone), None);
    assert_eq!(action_of(&store, &holding), Some("Start"));
    assert_eq!(action_of(&store, &other), Some("Test"));

    store.change_action_tabs(&[ActionTabChange::LetGo("Start".to_owned())], &demo);

    assert_eq!(action_of(&store, &followed), None);
    assert_eq!(action_of(&store, &holding), None);
    assert_eq!(action_of(&store, &other), Some("Test"));
}

fn action_of<'a>(store: &'a WorkspaceStore, tab: &TerminalTab) -> Option<&'a str> {
    let session = store.workspace().session(tab.focused_session_id)?;
    session.action_name.as_deref()
}

#[test]
fn a_worktrees_tabs_follow_its_strips_group_by_group_not_the_order_they_were_opened() {
    let (mut store, main) = demo_store();
    let first = open(&mut store, &main);
    let second = open(&mut store, &main).id;
    assert!(store.move_tab(second, TabPlacement::Before, first.id));
    let right = store.move_tab_to_new_group(first.id, TabPlacement::After, first.group_id);
    let file = store.open_file_tab("a.rs", &main).unwrap().id;
    let left = store.workspace().tab(second).unwrap().group_id;
    let third = store.open_tab(&main, Some(left), None).unwrap().id;

    let tabs: Vec<TabRef> = store.workspace().tabs_in_strip_order(&main).collect();
    let order: Vec<TabId> = tabs.iter().map(TabRef::id).collect();
    let terminals: Vec<TabId> = tabs
        .into_iter()
        .filter_map(TabRef::terminal)
        .map(|tab| tab.id)
        .collect();
    assert!(right.is_some());
    assert_eq!(order, [second, third, first.id, file]);
    assert_eq!(terminals, [second, third, first.id]);
}
