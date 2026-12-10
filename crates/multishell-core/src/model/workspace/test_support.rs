use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::Workspace;
use crate::model::project::Project;
use crate::model::session::TerminalSession;
use crate::model::tabs::{PaneNode, TabGroup, TabId, TerminalTab, is_contained};
use crate::model::worktree::{Worktree, WorktreeId};

/// `/repos/demo` with its main worktree selected and one shell tab in one
/// group, every invariant held, so repair leaves it alone and a round trip
/// returns it exactly.
pub(crate) fn consistent_workspace() -> (Workspace, TerminalTab) {
    let project = Project::new(Path::new("/repos/demo"));
    let mut worktree = Worktree::new(project.folder(), project.id().clone(), "a".to_owned());
    worktree.branch = Some("main".to_owned());
    worktree.is_primary = true;
    let session = TerminalSession::new(
        worktree.id().clone(),
        worktree.folder().to_path_buf(),
        "sh".to_owned(),
    );
    let mut group = TabGroup::new(worktree.id().clone());
    let tab = TerminalTab::with_session(worktree.id().clone(), group.id, session.id);
    group.shown_tab_id = Some(tab.id);
    group.tab_order = vec![tab.id];
    let id = worktree.id().clone();
    let workspace = Workspace {
        projects: vec![project],
        worktrees: vec![worktree],
        sessions: vec![session],
        tabs: vec![tab.clone()],
        focused_group_by_worktree: BTreeMap::from([(id.clone(), group.id)]),
        tab_groups: vec![group],
        selected_worktree_id: Some(id.clone()),
        port_blocks: BTreeMap::from([(id, 0)]),
        ..Workspace::default()
    };
    (workspace, tab)
}

pub(crate) fn session_in(workspace: &Workspace) -> TerminalSession {
    let worktree = &workspace.worktrees[0];
    TerminalSession::new(
        worktree.id().clone(),
        worktree.folder().to_path_buf(),
        "sh".to_owned(),
    )
}

pub(crate) fn path(text: &str) -> PathBuf {
    PathBuf::from(text)
}

/// What must hold between the workspace's collections after any store
/// change, and what `repair` restores after a load.
pub(crate) fn check_invariants(workspace: &Workspace, context: &str) {
    let project_ids: HashSet<&PathBuf> = workspace.projects.iter().map(|it| it.id()).collect();
    let worktree_ids: HashSet<&WorktreeId> = workspace.worktrees.iter().map(|it| it.id()).collect();
    let session_ids: HashSet<_> = workspace.sessions.iter().map(|it| it.id).collect();
    let group_ids: HashSet<_> = workspace.tab_groups.iter().map(|it| it.id).collect();
    assert_eq!(
        project_ids.len(),
        workspace.projects.len(),
        "{context}: a project listed twice"
    );
    let rows: HashSet<_> = workspace
        .worktrees
        .iter()
        .map(|it| (&it.project_id, it.id()))
        .collect();
    assert_eq!(
        rows.len(),
        workspace.worktrees.len(),
        "{context}: a worktree listed twice"
    );
    assert_eq!(
        session_ids.len(),
        workspace.sessions.len(),
        "{context}: a session listed twice"
    );
    assert_eq!(
        group_ids.len(),
        workspace.tab_groups.len(),
        "{context}: a tab group listed twice"
    );
    assert!(
        workspace
            .worktrees
            .iter()
            .all(|it| project_ids.contains(&it.project_id)),
        "{context}: orphan worktree"
    );
    assert!(
        workspace
            .tabs
            .iter()
            .all(|it| worktree_ids.contains(&it.worktree_id)),
        "{context}: orphan tab"
    );
    check_file_tabs(workspace, context, &worktree_ids);
    check_groups(workspace, context, &worktree_ids);

    let mut owned: HashMap<_, usize> = HashMap::new();
    for tab in &workspace.tabs {
        assert!(
            tab.root.contains(tab.focused_session_id),
            "{context}: focus outside its tree"
        );
        for id in tab.session_ids() {
            let session = workspace.session(id);
            assert!(session.is_some(), "{context}: pane without a session");
            assert!(
                session.is_none_or(|it| it.worktree_id == tab.worktree_id),
                "{context}: a pane in another worktree"
            );
            *owned.entry(id).or_default() += 1;
        }
        assert!(
            weights_aligned(&tab.root),
            "{context}: weights out of step with children"
        );
    }
    assert!(
        owned.values().all(|it| *it == 1),
        "{context}: a session in two panes"
    );
    assert!(
        session_ids.iter().all(|it| owned.contains_key(it)),
        "{context}: session no tab owns"
    );

    for (id, name) in &workspace.custom_worktree_names {
        assert!(
            worktree_ids.contains(id),
            "{context}: a name for a missing worktree"
        );
        assert!(!name.trim().is_empty(), "{context}: a blank custom name");
    }
    assert!(
        workspace
            .hidden_worktree_ids
            .iter()
            .all(|it| worktree_ids.contains(it)),
        "{context}: a hidden mark for a missing worktree"
    );
    check_port_blocks(workspace, context);
    if let Some(selected) = &workspace.selected_worktree_id {
        assert!(
            worktree_ids.contains(selected),
            "{context}: selection of a missing worktree"
        );
    }
}

fn check_port_blocks(workspace: &Workspace, context: &str) {
    let holders: HashSet<_> = workspace
        .worktrees
        .iter()
        .filter(|it| !it.is_bare)
        .map(|it| it.id())
        .collect();
    assert!(
        workspace.port_blocks.keys().all(|it| holders.contains(it)),
        "{context}: a block for a missing or bare worktree"
    );
    let blocks: HashSet<_> = workspace.port_blocks.values().collect();
    assert_eq!(
        blocks.len(),
        workspace.port_blocks.len(),
        "{context}: a block held twice"
    );
    assert!(
        workspace.port_blocks.values().all(|it| *it >= 0),
        "{context}: a negative block"
    );
    let mut settled = workspace.clone();
    settled.settle_port_blocks(&Default::default());
    assert_eq!(
        settled.port_blocks, workspace.port_blocks,
        "{context}: a block left ungiven"
    );
}

fn check_file_tabs(workspace: &Workspace, context: &str, worktree_ids: &HashSet<&WorktreeId>) {
    let ids: Vec<TabId> = workspace
        .tabs
        .iter()
        .map(|it| it.id)
        .chain(workspace.file_tabs.iter().map(|it| it.id))
        .chain(workspace.all_changes_tabs.iter().map(|it| it.id))
        .collect();
    assert_eq!(
        ids.iter().collect::<HashSet<_>>().len(),
        ids.len(),
        "{context}: a tab id held twice"
    );
    let all_changes: HashSet<_> = workspace
        .all_changes_tabs
        .iter()
        .map(|it| &it.worktree_id)
        .collect();
    assert_eq!(
        all_changes.len(),
        workspace.all_changes_tabs.len(),
        "{context}: two All changes tabs"
    );
    assert!(
        all_changes.iter().all(|it| worktree_ids.contains(it)),
        "{context}: orphan All changes tab"
    );
    let places: HashSet<_> = workspace
        .file_tabs
        .iter()
        .map(|it| (&it.worktree_id, &it.path))
        .collect();
    assert_eq!(
        places.len(),
        workspace.file_tabs.len(),
        "{context}: a file open in two tabs"
    );
    for tab in &workspace.file_tabs {
        assert!(
            worktree_ids.contains(&tab.worktree_id),
            "{context}: orphan file tab"
        );
        assert!(
            is_contained(&tab.path),
            "{context}: a file tab outside its worktree"
        );
    }
}

fn check_groups(workspace: &Workspace, context: &str, worktree_ids: &HashSet<&WorktreeId>) {
    for group in &workspace.tab_groups {
        assert!(
            worktree_ids.contains(&group.worktree_id),
            "{context}: orphan tab group"
        );
        let here: Vec<TabId> = workspace
            .tabs
            .iter()
            .filter(|it| it.group_id == group.id)
            .map(|it| it.id)
            .chain(
                workspace
                    .file_tabs
                    .iter()
                    .filter(|it| it.group_id == group.id)
                    .map(|it| it.id),
            )
            .chain(
                workspace
                    .all_changes_tabs
                    .iter()
                    .filter(|it| it.group_id == group.id)
                    .map(|it| it.id),
            )
            .collect();
        assert!(!here.is_empty(), "{context}: a tab group with no tabs");
        let order: HashSet<_> = group.tab_order.iter().collect();
        assert!(
            group.tab_order.len() == here.len() && order == here.iter().collect(),
            "{context}: a group's order not naming exactly its tabs"
        );
        assert!(
            group.shown_tab_id.is_some_and(|it| here.contains(&it)),
            "{context}: a tab group showing a tab that is not its own"
        );
        let terminal_order: Vec<TabId> = workspace
            .tabs
            .iter()
            .filter(|it| it.group_id == group.id)
            .map(|it| it.id)
            .collect();
        let group_terminals: Vec<TabId> = group
            .tab_order
            .iter()
            .copied()
            .filter(|it| workspace.tab(*it).is_some())
            .collect();
        assert_eq!(
            terminal_order, group_terminals,
            "{context}: the tabs array out of step with the group"
        );
        assert!(
            group.weight.is_finite() && group.weight > 0.0,
            "{context}: a tab group with no width"
        );
    }
    let homes = workspace
        .tabs
        .iter()
        .map(|it| (it.group_id, &it.worktree_id))
        .chain(
            workspace
                .file_tabs
                .iter()
                .map(|it| (it.group_id, &it.worktree_id)),
        )
        .chain(
            workspace
                .all_changes_tabs
                .iter()
                .map(|it| (it.group_id, &it.worktree_id)),
        );
    for (group, worktree) in homes {
        assert_eq!(
            workspace.group(group).map(|it| &it.worktree_id),
            Some(worktree),
            "{context}: a tab in another worktree's group, or in none"
        );
    }
    for (worktree, group) in &workspace.focused_group_by_worktree {
        assert_eq!(
            workspace.group(*group).map(|it| &it.worktree_id),
            Some(worktree),
            "{context}: the focused group is not the worktree's"
        );
    }
    for group in &workspace.tab_groups {
        assert!(
            workspace
                .focused_group_by_worktree
                .contains_key(&group.worktree_id),
            "{context}: groups but none focused"
        );
    }
}

fn weights_aligned(node: &PaneNode) -> bool {
    match node {
        PaneNode::Terminal(_) => true,
        PaneNode::Split {
            children, weights, ..
        } => {
            children.len() == weights.len()
                && children.len() >= 2
                && children.iter().all(weights_aligned)
        }
    }
}
