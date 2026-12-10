//! Restores the invariants between the workspace's collections after state
//! comes off disk; see Docs/design/state-and-store.md.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::Hash;
use std::path::PathBuf;

use super::Workspace;
use crate::model::port_block::INDICES;
use crate::model::tabs::{GroupId, TabGroup, TabId, TerminalTab, is_contained};
use crate::model::worktree::WorktreeId;
use crate::shared::id::SessionId;
use crate::shared::layout::{all_weights_usable, usable_weight};

/// Keeps the first of each key: a file can hold one identity twice where
/// the store cannot.
fn keep_first_by<T, K: Hash + Eq>(items: &mut Vec<T>, key: impl Fn(&T) -> K) {
    let mut seen = HashSet::new();
    items.retain(|item| seen.insert(key(item)));
}

impl Workspace {
    pub(crate) fn repair(&mut self) {
        keep_first_by(&mut self.projects, |it| it.id().clone());
        keep_first_by(&mut self.sessions, |it| it.id);

        // Each dedup follows its own prune, never precedes it: first entry wins,
        // so a dead copy listed first is kept and the live one goes with it.
        let project_ids: HashSet<PathBuf> =
            self.projects.iter().map(|it| it.id().clone()).collect();
        self.worktrees
            .retain(|it| project_ids.contains(&it.project_id));
        // Per project: a path two projects list keeps a row in each.
        keep_first_by(&mut self.worktrees, |it| {
            (it.project_id.clone(), it.id().clone())
        });

        let worktree_ids: HashSet<WorktreeId> =
            self.worktrees.iter().map(|it| it.id().clone()).collect();
        self.tabs
            .retain(|it| worktree_ids.contains(&it.worktree_id));
        self.repair_panes();
        keep_first_by(&mut self.tabs, |it| it.id);
        self.tab_groups
            .retain(|it| worktree_ids.contains(&it.worktree_id));
        keep_first_by(&mut self.tab_groups, |it| it.id);

        self.prune_and_reassign_sessions();
        self.repair_file_tabs(&worktree_ids);
        self.repair_all_changes_tabs(&worktree_ids);

        // A name outliving its worktree returns if one is made at that path
        // again; a blank one draws an empty line over the branch.
        self.custom_worktree_names
            .retain(|id, name| worktree_ids.contains(id) && !name.trim().is_empty());
        self.hidden_worktree_ids
            .retain(|id| worktree_ids.contains(id));

        self.repair_groups();
        self.repair_port_blocks();

        if self
            .selected_worktree_id
            .as_ref()
            .is_some_and(|it| !worktree_ids.contains(it))
        {
            self.selected_worktree_id = None;
        }
    }

    /// One pass in display order drops missing and repeated sessions and
    /// collapses the splits that leaves: one shell, two views, otherwise.
    fn repair_panes(&mut self) {
        let session_ids: HashSet<SessionId> = self.sessions.iter().map(|it| it.id).collect();
        let mut shown = HashSet::new();
        let tabs = std::mem::take(&mut self.tabs);
        self.tabs = tabs
            .into_iter()
            .filter_map(|mut tab| {
                tab.root = tab
                    .root
                    .pruning(&mut |id| !session_ids.contains(&id) || !shown.insert(id))?;
                if !tab.root.contains(tab.focused_session_id) {
                    tab.focused_session_id = tab.root.session_ids()[0];
                }
                Some(tab)
            })
            .collect();
    }

    /// Drops a session no tab shows, and moves one listed under another
    /// worktree than its tab's to the tab's.
    fn prune_and_reassign_sessions(&mut self) {
        let mut owner: HashMap<SessionId, WorktreeId> = HashMap::new();
        for tab in &self.tabs {
            for id in tab.session_ids() {
                owner.insert(id, tab.worktree_id.clone());
            }
        }
        self.sessions.retain(|it| owner.contains_key(&it.id));
        // Where the two disagree the tab wins: it is what the sidebar lists the
        // tab under, and what decides whether its shell starts.
        for session in &mut self.sessions {
            let worktree = &owner[&session.id];
            if *worktree == session.worktree_id {
                continue;
            }
            session.worktree_id = worktree.clone();
            // The directory goes with it, or the shell starts in another checkout.
            if let Some(found) = self.worktrees.iter().find(|it| it.id() == worktree) {
                session.working_directory = found.folder().to_path_buf();
            }
        }
    }

    /// Drops a file tab whose worktree went, whose path leaves its worktree,
    /// or whose id another tab holds; one tab a path, the first kept.
    fn repair_file_tabs(&mut self, worktree_ids: &HashSet<WorktreeId>) {
        let terminal_ids: HashSet<TabId> = self.tabs.iter().map(|it| it.id).collect();
        self.file_tabs.retain(|tab| {
            worktree_ids.contains(&tab.worktree_id)
                && is_contained(&tab.path)
                && !terminal_ids.contains(&tab.id)
        });
        keep_first_by(&mut self.file_tabs, |it| it.id);
        keep_first_by(&mut self.file_tabs, |it| {
            (it.worktree_id.clone(), it.path.clone())
        });
    }

    /// Drops an All changes tab whose worktree went or whose id another tab
    /// holds; one a worktree, the first kept.
    fn repair_all_changes_tabs(&mut self, worktree_ids: &HashSet<WorktreeId>) {
        let taken: HashSet<TabId> = self
            .tabs
            .iter()
            .map(|it| it.id)
            .chain(self.file_tabs.iter().map(|it| it.id))
            .collect();
        self.all_changes_tabs
            .retain(|tab| worktree_ids.contains(&tab.worktree_id) && !taken.contains(&tab.id));
        keep_first_by(&mut self.all_changes_tabs, |it| it.id);
        keep_first_by(&mut self.all_changes_tabs, |it| it.worktree_id.clone());
    }

    /// Every tab's id with its group's, terminal tabs first, then file tabs,
    /// then All changes tabs, each in array order.
    fn tab_ids_with_groups(&self) -> Vec<(TabId, GroupId)> {
        self.tabs
            .iter()
            .map(|it| (it.id, it.group_id))
            .chain(self.file_tabs.iter().map(|it| (it.id, it.group_id)))
            .chain(self.all_changes_tabs.iter().map(|it| (it.id, it.group_id)))
            .collect()
    }

    /// Puts the groups right once the passes above have settled the tabs. A
    /// missing group loses the group, not the tab: one is a layout.
    fn repair_groups(&mut self) {
        self.adopt_ungrouped_tabs(&BTreeMap::new());

        let mut live: HashMap<GroupId, Vec<TabId>> = HashMap::new();
        for (tab, group) in self.tab_ids_with_groups() {
            live.entry(group).or_default().push(tab);
        }
        // An empty group draws a strip with no tabs over a pane with no terminal.
        self.tab_groups.retain(|it| live.contains_key(&it.id));

        // Widths summing past a number lay every group out at zero.
        let worktrees: BTreeSet<WorktreeId> = self
            .tab_groups
            .iter()
            .map(|it| it.worktree_id.clone())
            .collect();
        for worktree in &worktrees {
            let weights: Vec<f64> = self.groups_in(worktree).map(|it| it.weight).collect();
            if all_weights_usable(&weights) {
                continue;
            }
            for group in self
                .tab_groups
                .iter_mut()
                .filter(|it| it.worktree_id == *worktree)
            {
                group.weight = 1.0;
            }
        }

        for group in &mut self.tab_groups {
            group.weight = usable_weight(group.weight);
            let here = &live[&group.id];
            let here_set: HashSet<TabId> = here.iter().copied().collect();
            // An older build's file has no order, so its tabs keep the array's.
            let mut kept: Vec<TabId> = group
                .tab_order
                .iter()
                .copied()
                .filter(|it| here_set.contains(it))
                .collect();
            keep_first_by(&mut kept, |it| *it);
            let kept_set: HashSet<TabId> = kept.iter().copied().collect();
            kept.extend(here.iter().copied().filter(|it| !kept_set.contains(it)));
            group.tab_order = kept;
            if group.shown_tab_id.is_some_and(|it| here_set.contains(&it)) {
                continue;
            }
            // Nothing on disk says which the group showed, so any will do.
            group.shown_tab_id = group.tab_order.last().copied();
        }
        self.align_tabs_to_group_order();

        // An entry naming no group, or another worktree's, hides the strip.
        let groups: HashMap<GroupId, WorktreeId> = self
            .tab_groups
            .iter()
            .map(|it| (it.id, it.worktree_id.clone()))
            .collect();
        self.focused_group_by_worktree
            .retain(|worktree, group| groups.get(group) == Some(worktree));
        for group in &self.tab_groups {
            self.focused_group_by_worktree
                .entry(group.worktree_id.clone())
                .or_insert(group.id);
        }
    }

    /// Gives every tab that names no group of its worktree one to sit in: a
    /// file from before tab groups, or one whose group was dropped. The
    /// worktree's first group takes them, `shown_by_worktree` saying which
    /// tab a group made here shows.
    pub(crate) fn adopt_ungrouped_tabs(&mut self, shown_by_worktree: &BTreeMap<WorktreeId, TabId>) {
        let known: HashMap<GroupId, WorktreeId> = self
            .tab_groups
            .iter()
            .map(|it| (it.id, it.worktree_id.clone()))
            .collect();
        let mut homes: HashMap<WorktreeId, GroupId> = HashMap::new();
        for group in self.tab_groups.iter().rev() {
            homes.insert(group.worktree_id.clone(), group.id);
        }
        let mut home = |workspace_groups: &mut Vec<TabGroup>,
                        focused: &mut BTreeMap<WorktreeId, GroupId>,
                        tab: TabId,
                        worktree: &WorktreeId| {
            if let Some(group) = homes.get(worktree) {
                return *group;
            }
            let mut group = TabGroup::new(worktree.clone());
            group.shown_tab_id = Some(shown_by_worktree.get(worktree).copied().unwrap_or(tab));
            let id = group.id;
            workspace_groups.push(group);
            homes.insert(worktree.clone(), id);
            focused.entry(worktree.clone()).or_insert(id);
            id
        };
        let is_homeless =
            |group: &GroupId, worktree: &WorktreeId| known.get(group) != Some(worktree);
        for tab in &mut self.tabs {
            if is_homeless(&tab.group_id, &tab.worktree_id) {
                tab.group_id = home(
                    &mut self.tab_groups,
                    &mut self.focused_group_by_worktree,
                    tab.id,
                    &tab.worktree_id,
                );
            }
        }
        for tab in &mut self.file_tabs {
            if is_homeless(&tab.group_id, &tab.worktree_id) {
                tab.group_id = home(
                    &mut self.tab_groups,
                    &mut self.focused_group_by_worktree,
                    tab.id,
                    &tab.worktree_id,
                );
            }
        }
        for tab in &mut self.all_changes_tabs {
            if is_homeless(&tab.group_id, &tab.worktree_id) {
                tab.group_id = home(
                    &mut self.tab_groups,
                    &mut self.focused_group_by_worktree,
                    tab.id,
                    &tab.worktree_id,
                );
            }
        }
    }

    /// Orders each group's terminal tabs in `tabs` as the group does, keeping
    /// their places, for an older build reading strip order there; a group
    /// whose order misses one of its tabs is left alone.
    pub(crate) fn align_tabs_to_group_order(&mut self) {
        let by_id: HashMap<TabId, &TerminalTab> = self.tabs.iter().map(|it| (it.id, it)).collect();
        let mut counts: HashMap<GroupId, usize> = HashMap::new();
        for tab in &self.tabs {
            *counts.entry(tab.group_id).or_default() += 1;
        }
        let mut ordered: HashMap<GroupId, std::vec::IntoIter<TerminalTab>> = HashMap::new();
        for group in &self.tab_groups {
            let in_order: Vec<TerminalTab> = group
                .tab_order
                .iter()
                .filter_map(|id| by_id.get(id))
                .filter(|tab| tab.group_id == group.id)
                .map(|tab| (*tab).clone())
                .collect();
            let distinct: HashSet<TabId> = in_order.iter().map(|it| it.id).collect();
            if distinct.len() != counts.get(&group.id).copied().unwrap_or(0)
                || in_order.len() != distinct.len()
            {
                continue;
            }
            ordered.insert(group.id, in_order.into_iter());
        }
        if ordered.is_empty() {
            return;
        }
        for tab in &mut self.tabs {
            if let Some(next) = ordered.get_mut(&tab.group_id).and_then(Iterator::next) {
                *tab = next;
            }
        }
    }

    /// Drops a block whose worktree is not listed or is bare, one no setting
    /// could fit, and a block already held, the worktree listed first keeping it.
    fn repair_port_blocks(&mut self) {
        let mut kept = BTreeMap::new();
        let mut held = HashSet::new();
        for worktree in self.worktrees.iter().filter(|it| !it.is_bare) {
            let Some(&index) = self.port_blocks.get(worktree.id()) else {
                continue;
            };
            if INDICES.contains(&index) && held.insert(index) {
                kept.insert(worktree.id().clone(), index);
            }
        }
        self.port_blocks = kept;
        self.settle_port_blocks(&BTreeSet::new());
    }
}
