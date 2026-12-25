//! Opening, closing, splitting, focusing and moving a worktree's tabs, panes and groups;
//! see docs/design/tabs-and-groups/groups-and-dragging.md.

use std::collections::{HashMap, HashSet};

use super::WorkspaceStore;
use super::owed_closes::{end_sessions, replace_session};
use crate::integrations::shells::program_name;
use crate::model::project::{HostName, ProjectId};
use crate::model::session::TerminalSession;
use crate::model::settings::ActionTabChange;
use crate::model::tabs::{
    AllChangesScroll, AllChangesTab, FileTab, FileTabScroll, GroupId, TabGroup, TabId, TabRef,
    TerminalTab, is_contained,
};
use crate::model::workspace::SavedWorkspace;
use crate::model::worktree::{Worktree, WorktreeId};
use crate::shared::id::PaneId;
use crate::shared::layout::{SplitAxis, TabPlacement, all_weights_usable, usable_weight};

impl WorkspaceStore {
    /// Opens a shell tab, or one running `command`, in the group named, else the focused one,
    /// else a first group made for it; it lands last in that strip, shown, its group focused.
    pub fn open_tab(
        &mut self,
        worktree: &WorktreeId,
        group: Option<GroupId>,
        command: Option<Vec<String>>,
    ) -> Option<TerminalTab> {
        let session = new_session(&self.workspace, worktree, command)?;
        let group = self.find_or_make_group(group, worktree)?;
        let tab = TerminalTab::with_session(worktree.clone(), group, session.id);
        self.workspace.sessions.push(session);
        self.workspace.tabs.push(tab.clone());
        self.show_new_tab(tab.id, group, worktree);
        Some(tab)
    }

    /// A tab running `command` in the focused group, for a command whose first
    /// word is not what the tab should be called.
    pub fn open_titled_tab(
        &mut self,
        worktree: &WorktreeId,
        title: &str,
        command: Vec<String>,
    ) -> Option<TerminalTab> {
        let tab = self.open_tab(worktree, None, Some(command))?;
        let id = tab.focused_session_id;
        if let Some(session) = self.session_mut(id) {
            title.clone_into(&mut session.title);
        }
        Some(tab)
    }

    /// A tab of the focused group for a run of the project action `name`,
    /// whose name it keeps over what its shell calls itself.
    pub fn open_action_tab(&mut self, worktree: &WorktreeId, name: &str) -> Option<TerminalTab> {
        let tab = self.open_tab(worktree, None, None)?;
        let id = tab.focused_session_id;
        if let Some(session) = self.session_mut(id) {
            name.clone_into(&mut session.title);
            session.action_name = Some(name.to_owned());
        }
        Some(tab)
    }

    /// A new session in `id`'s pane for its action to run again, its tab
    /// shown. The old one's shell ends as a closed one's does.
    pub fn replace_action_session(&mut self, id: PaneId) -> Option<PaneId> {
        let tab = self.tab_index_owning(id)?;
        let old = self.workspace.session(id)?;
        let mut session = TerminalSession::new(
            old.worktree_id.clone(),
            old.working_directory.clone(),
            old.title.clone(),
        );
        session.action_name.clone_from(&old.action_name);
        let host = self.host_of(&session.worktree_id);
        let added = session.id;
        replace_session(&mut self.workspace, host.as_deref(), id, session);
        let tab = &mut self.workspace.tabs[tab];
        tab.root = tab.root.replacing(id, added);
        if tab.focused_session_id == id {
            tab.focused_session_id = added;
        }
        self.focus_session(added);
        Some(added)
    }

    /// The tabs of `project`'s actions, as an edit of its actions changed them.
    pub fn change_action_tabs(&mut self, changes: &[ActionTabChange], project: &ProjectId) {
        for change in changes {
            match change {
                ActionTabChange::LetGo(name) => self.let_go_of_action_tabs(name, project),
                ActionTabChange::Renamed { from, to } => {
                    self.rename_action_tabs(from, to, project);
                }
            }
        }
    }

    fn let_go_of_action_tabs(&mut self, name: &str, project: &ProjectId) {
        for session in self.action_sessions_mut(name, project) {
            session.action_name = None;
        }
    }

    /// One name has one tab in a worktree, so where there is one of the new
    /// name already, the renamed action's is no action's.
    fn rename_action_tabs(&mut self, old: &str, new: &str, project: &ProjectId) {
        let holding_new: HashSet<WorktreeId> = self
            .action_sessions_mut(new, project)
            .map(|it| it.worktree_id.clone())
            .collect();
        for session in self.action_sessions_mut(old, project) {
            if holding_new.contains(&session.worktree_id) {
                session.action_name = None;
            } else {
                session.action_name = Some(new.to_owned());
                new.clone_into(&mut session.title);
            }
        }
    }

    fn action_sessions_mut<'a>(
        &'a mut self,
        name: &'a str,
        project: &'a ProjectId,
    ) -> impl Iterator<Item = &'a mut TerminalSession> {
        let SavedWorkspace {
            sessions,
            worktrees,
            ..
        } = &mut self.workspace;
        sessions.iter_mut().filter(move |session| {
            let is_in_project =
                |it: &Worktree| *it.id() == session.worktree_id && it.project_id == *project;
            session.action_name.as_deref() == Some(name) && worktrees.iter().any(is_in_project)
        })
    }

    /// Opens a file of the worktree last in its focused group, or turns to
    /// the tab already showing it. A path leaving the worktree opens nothing.
    pub fn open_file_tab(&mut self, path: &str, worktree: &WorktreeId) -> Option<FileTab> {
        if !is_contained(path) {
            return None;
        }
        let open = self
            .workspace
            .file_tabs
            .iter()
            .find(|tab| tab.worktree_id == *worktree && tab.path == path)
            .cloned();
        if let Some(open) = open {
            self.activate_tab(open.id);
            return Some(open);
        }
        let group = self.find_or_make_group(None, worktree)?;
        let tab = FileTab::new(worktree.clone(), group, path.to_owned());
        self.workspace.file_tabs.push(tab.clone());
        self.show_new_tab(tab.id, group, worktree);
        Some(tab)
    }

    /// Opens the worktree's All changes tab last in its focused group, or
    /// turns to the one it has: there is at most one a worktree.
    pub fn open_all_changes_tab(&mut self, worktree: &WorktreeId) -> Option<AllChangesTab> {
        let open = self
            .workspace
            .all_changes_tabs
            .iter()
            .find(|tab| tab.worktree_id == *worktree)
            .cloned();
        if let Some(open) = open {
            self.activate_tab(open.id);
            return Some(open);
        }
        let group = self.find_or_make_group(None, worktree)?;
        let tab = AllChangesTab::new(worktree.clone(), group);
        self.workspace.all_changes_tabs.push(tab.clone());
        self.show_new_tab(tab.id, group, worktree);
        Some(tab)
    }

    /// Each open file tab's scroll as its view last left it. Written at quit,
    /// not on each scroll, which would save dozens of times a second.
    pub fn set_file_tab_scrolls(&mut self, scrolls: &HashMap<TabId, FileTabScroll>) {
        for tab in &mut self.workspace.file_tabs {
            if let Some(scroll) = scrolls.get(&tab.id) {
                tab.scroll = Some(*scroll);
            }
        }
    }

    /// Each worktree's All changes tab's scroll, as its view last left it.
    pub fn set_all_changes_scrolls(&mut self, scrolls: &HashMap<WorktreeId, AllChangesScroll>) {
        for tab in &mut self.workspace.all_changes_tabs {
            if let Some(scroll) = scrolls.get(&tab.worktree_id) {
                tab.scroll = Some(scroll.clone());
            }
        }
    }

    fn host_of(&self, worktree: &WorktreeId) -> Option<HostName> {
        let host = self.workspace.host_of(worktree)?;
        host.remote_name().map(str::to_owned)
    }

    /// A tab of any kind, its group settling on a neighbour.
    pub fn close_tab(&mut self, id: TabId) {
        let Some(tab) = self.workspace.tab_ref(id) else {
            return;
        };
        let group = tab.group_id();
        let vacated = self.slot_of(id);
        let closing: HashSet<PaneId> = match tab {
            TabRef::Terminal(tab) => tab.session_ids().into_iter().collect(),
            TabRef::File(_) | TabRef::AllChanges(_) => HashSet::new(),
        };
        let host = self.host_of(tab.worktree_id());
        let workspace = &mut self.workspace;
        end_sessions(workspace, host.as_deref(), |it| closing.contains(&it.id));
        workspace.tabs.retain(|tab| tab.id != id);
        workspace.file_tabs.retain(|tab| tab.id != id);
        workspace.all_changes_tabs.retain(|tab| tab.id != id);
        self.remove_from_order(id, group);
        self.settle(group, vacated);
    }

    /// Closes one terminal. Its tab goes with its only pane; otherwise the
    /// tree collapses around it, the focus passing to the pane that grows.
    pub fn close_session(&mut self, id: PaneId) {
        let Some(index) = self.tab_index_owning(id) else {
            return;
        };
        let tab = &self.workspace.tabs[index];
        let neighbour = tab.root.neighbour(id);
        let Some(remaining) = tab.root.removing(id) else {
            self.close_tab(tab.id);
            return;
        };
        let host = self.host_of(&tab.worktree_id);
        end_sessions(&mut self.workspace, host.as_deref(), |it| it.id == id);
        let tab = &mut self.workspace.tabs[index];
        if tab.focused_session_id == id
            && let Some(next) = neighbour.or_else(|| remaining.first_session())
        {
            tab.focused_session_id = next;
        }
        tab.root = remaining;
    }

    /// Moves a tab of any kind beside `anchor`, maybe into another group of its worktree;
    /// `false` where either has gone, they are one, or their worktrees differ.
    pub fn move_tab(&mut self, id: TabId, placement: TabPlacement, anchor: TabId) -> bool {
        let (Some(moving), Some(anchor_tab)) =
            (self.workspace.tab_ref(id), self.workspace.tab_ref(anchor))
        else {
            return false;
        };
        if moving.worktree_id() != anchor_tab.worktree_id() || id == anchor {
            return false;
        }
        let (moving_group, anchor_group) = (moving.group_id(), anchor_tab.group_id());
        let (Some(moving_slot), Some(anchor_slot)) = (self.slot_of(id), self.slot_of(anchor))
        else {
            return false;
        };
        // Taking the tab out shifts the anchor down by one where it sat after it.
        let landing = if moving_group == anchor_group && anchor_slot > moving_slot {
            anchor_slot - 1
        } else {
            anchor_slot
        };
        let position = match placement {
            TabPlacement::Before => landing,
            TabPlacement::After => landing + 1,
        };
        self.relocate(id, anchor_group, Some(position));
        true
    }

    /// A tab dropped on another group's strip past its tabs: it lands last
    /// there. `false` where it is already in that group.
    pub fn move_tab_to_end_of(&mut self, id: TabId, group: GroupId) -> bool {
        let (Some(moving), Some(destination)) =
            (self.workspace.tab_ref(id), self.workspace.group(group))
        else {
            return false;
        };
        if *moving.worktree_id() != destination.worktree_id || moving.group_id() == group {
            return false;
        }
        self.relocate(id, group, None);
        true
    }

    /// Moves a terminal tab, panes and all, last into another worktree's
    /// focused group; a file or All changes tab never leaves its worktree.
    pub fn move_tab_to_worktree(&mut self, id: TabId, worktree: &WorktreeId) -> bool {
        let Some(tab) = self.workspace.tab(id) else {
            return false;
        };
        let Some(destination) = self.workspace.worktree(worktree) else {
            return false;
        };
        // A shell runs on the host it started on, so it cannot follow its tab.
        let is_same_host =
            self.workspace.host_of(&tab.worktree_id) == self.workspace.host_of(worktree);
        if tab.worktree_id == *worktree || !is_same_host {
            return false;
        }
        let folder = destination.folder().to_path_buf();
        let moving: HashSet<PaneId> = tab.session_ids().into_iter().collect();
        let Some(group) = self.find_or_make_group(None, worktree) else {
            return false;
        };
        self.relocate(id, group, None);
        for session in &mut self.workspace.sessions {
            if moving.contains(&session.id) {
                session.worktree_id = worktree.clone();
                // The next launch starts its shells there, not in the checkout it left.
                session.working_directory.clone_from(&folder);
                // Its run serves the worktree it left, on that worktree's port.
                session.action_name = None;
            }
        }
        // The moved tab is turned to on landing, as design/tabs-and-groups says.
        self.workspace.selected_worktree_id = Some(worktree.clone());
        true
    }

    /// Moves a tab into a new group beside `neighbour`, which gives up half its width; `None`
    /// where nothing moved, as for a group's only tab landing beside its own group.
    pub fn move_tab_to_new_group(
        &mut self,
        id: TabId,
        placement: TabPlacement,
        neighbour: GroupId,
    ) -> Option<GroupId> {
        let moving = self.workspace.tab_ref(id)?;
        let source = moving.group_id();
        let worktree = moving.worktree_id().clone();
        let index = self.group_index(neighbour)?;
        if self.workspace.tab_groups[index].worktree_id != worktree
            || (source == neighbour && self.workspace.tabs_in_group(neighbour).len() < 2)
        {
            return None;
        }
        let vacated = self.slot_of(id);
        let share = usable_weight(self.workspace.tab_groups[index].weight / 2.0);
        self.workspace.tab_groups[index].weight = share;
        let mut group = TabGroup::new(worktree.clone());
        group.weight = share;
        group.shown_tab_id = Some(id);
        group.tab_order = vec![id];
        let made = group.id;
        // Beside the neighbour in the flat list, which is what puts it beside it on screen.
        let at = match placement {
            TabPlacement::Before => index,
            TabPlacement::After => index + 1,
        };
        self.workspace.tab_groups.insert(at, group);
        self.remove_from_order(id, source);
        self.retag(id, made, &worktree);
        self.settle(source, vacated);
        self.workspace
            .focused_group_by_worktree
            .insert(worktree, made);
        Some(made)
    }

    /// Written back as the divider between two groups is dragged. A count
    /// that does not line up, or a share nothing can be laid out in, is refused.
    pub fn set_group_weights(&mut self, weights: &[f64], worktree: &WorktreeId) {
        let count = self.workspace.groups_in(worktree).count();
        if weights.len() != count || !all_weights_usable(weights) {
            return;
        }
        let groups = self
            .workspace
            .tab_groups
            .iter_mut()
            .filter(|group| group.worktree_id == *worktree);
        for (group, weight) in groups.zip(weights) {
            group.weight = *weight;
        }
    }

    /// The weights of the split at `path` down the tab's pane tree, refused
    /// as `set_group_weights` refuses them.
    pub fn set_split_weights(&mut self, weights: &[f64], path: &[usize], tab: TabId) {
        if !all_weights_usable(weights) {
            return;
        }
        if let Some(tab) = self.tab_mut(tab) {
            tab.root = tab.root.setting_weights(weights, path);
        }
    }

    /// Which group the worktree's keystrokes go to; `false` where it already was.
    pub fn focus_group(&mut self, id: GroupId) -> bool {
        let Some(group) = self.workspace.group(id) else {
            return false;
        };
        let worktree = group.worktree_id.clone();
        if self.workspace.focused_group_by_worktree.get(&worktree) == Some(&id) {
            return false;
        }
        self.workspace
            .focused_group_by_worktree
            .insert(worktree, id);
        true
    }

    /// Shows a tab of any kind in its own group and hands that group the
    /// focus; `false` where nothing changed.
    pub fn activate_tab(&mut self, id: TabId) -> bool {
        let Some(tab) = self.workspace.tab_ref(id) else {
            return false;
        };
        let group = tab.group_id();
        let shown = self.set_shown_tab(id, group);
        self.focus_group(group) || shown
    }

    /// A click in a pane: it, its tab and its group take the focus. `false` where all three
    /// had it, so a focus reported on every showing saves nothing.
    pub fn focus_session(&mut self, id: PaneId) -> bool {
        let Some(index) = self.tab_index_owning(id) else {
            return false;
        };
        let tab = &mut self.workspace.tabs[index];
        let moved = tab.focused_session_id != id;
        tab.focused_session_id = id;
        let tab = tab.id;
        self.activate_tab(tab) || moved
    }

    /// Splits the tab's focused pane, the new pane taking the focus and the keyboard, which
    /// moves into the tab's group where another group had it.
    pub fn split_focused_pane(&mut self, tab: TabId, axis: SplitAxis) -> Option<PaneId> {
        let tab = self.workspace.tab(tab)?;
        let (focused, group) = (tab.focused_session_id, tab.group_id);
        let added = self.split_pane(focused, axis, None, true)?;
        self.focus_group(group);
        Some(added)
    }

    /// Splits a pane for a shell, or `command` run through one; the new pane
    /// takes its tab's focus where `takes_focus`.
    pub fn split_pane(
        &mut self,
        id: PaneId,
        axis: SplitAxis,
        command: Option<Vec<String>>,
        takes_focus: bool,
    ) -> Option<PaneId> {
        let index = self.tab_index_owning(id)?;
        let worktree = self.workspace.tabs[index].worktree_id.clone();
        let session = new_session(&self.workspace, &worktree, command)?;
        let added = session.id;
        self.workspace.sessions.push(session);
        let tab = &mut self.workspace.tabs[index];
        tab.root = tab.root.splitting(id, added, axis);
        if takes_focus {
            tab.focused_session_id = added;
        }
        Some(added)
    }

    /// Blank clears the name, so the shell's title takes over again.
    pub fn set_custom_title(&mut self, id: TabId, title: Option<&str>) {
        let trimmed = title.map(str::trim).filter(|it| !it.is_empty());
        if let Some(tab) = self.tab_mut(id) {
            tab.custom_title = trimmed.map(str::to_owned);
        }
    }

    pub(super) fn session_mut(&mut self, id: PaneId) -> Option<&mut TerminalSession> {
        self.workspace.sessions.iter_mut().find(|it| it.id == id)
    }

    fn tab_mut(&mut self, id: TabId) -> Option<&mut TerminalTab> {
        self.workspace.tabs.iter_mut().find(|it| it.id == id)
    }

    fn tab_index_owning(&self, session: PaneId) -> Option<usize> {
        self.workspace
            .tabs
            .iter()
            .position(|tab| tab.root.contains(session))
    }

    fn group_index(&self, id: GroupId) -> Option<usize> {
        self.workspace.tab_groups.iter().position(|it| it.id == id)
    }

    /// The group named, where it is the worktree's, else its focused one,
    /// else a first group made for it.
    fn find_or_make_group(
        &mut self,
        id: Option<GroupId>,
        worktree: &WorktreeId,
    ) -> Option<GroupId> {
        self.workspace.worktree(worktree)?;
        if let Some(id) = id {
            let group = self.workspace.group(id)?;
            return (group.worktree_id == *worktree).then_some(id);
        }
        if let Some(focused) = self.workspace.focused_group(worktree) {
            return Some(focused.id);
        }
        let group = TabGroup::new(worktree.clone());
        let id = group.id;
        self.workspace.tab_groups.push(group);
        self.workspace
            .focused_group_by_worktree
            .insert(worktree.clone(), id);
        Some(id)
    }

    fn show_new_tab(&mut self, id: TabId, group: GroupId, worktree: &WorktreeId) {
        self.place(id, group, None);
        self.set_shown_tab(id, group);
        self.workspace
            .focused_group_by_worktree
            .insert(worktree.clone(), group);
    }

    fn set_shown_tab(&mut self, id: TabId, group: GroupId) -> bool {
        let Some(index) = self.group_index(group) else {
            return false;
        };
        let group = &mut self.workspace.tab_groups[index];
        if group.shown_tab_id == Some(id) {
            return false;
        }
        group.shown_tab_id = Some(id);
        true
    }

    /// What the three moves share: the tab retagged for `group` and put back
    /// at `position`, else last; a tab leaving its group settles it and shows.
    fn relocate(&mut self, id: TabId, group: GroupId, position: Option<usize>) {
        let (Some(moving), Some(destination)) =
            (self.workspace.tab_ref(id), self.workspace.group(group))
        else {
            return;
        };
        let source = moving.group_id();
        let worktree = destination.worktree_id.clone();
        let vacated = self.slot_of(id);
        self.remove_from_order(id, source);
        self.retag(id, group, &worktree);
        self.place(id, group, position);
        if source == group {
            return;
        }
        self.settle(source, vacated);
        self.activate_tab(id);
    }

    /// A file or All changes tab keeps its worktree, the only moves offered
    /// it staying inside.
    fn retag(&mut self, id: TabId, group: GroupId, worktree: &WorktreeId) {
        if let Some(tab) = self.tab_mut(id) {
            tab.worktree_id = worktree.clone();
            tab.group_id = group;
            return;
        }
        let workspace = &mut self.workspace;
        if let Some(tab) = workspace.file_tabs.iter_mut().find(|tab| tab.id == id) {
            tab.group_id = group;
        } else if let Some(tab) = workspace.all_changes_tabs.iter_mut().find(|t| t.id == id) {
            tab.group_id = group;
        }
    }

    /// Into its group's order at `position`, else last, keeping
    /// `SavedWorkspace::tabs` in step for an older build.
    fn place(&mut self, id: TabId, group: GroupId, position: Option<usize>) {
        let Some(index) = self.group_index(group) else {
            return;
        };
        let order = &mut self.workspace.tab_groups[index].tab_order;
        let at = position.unwrap_or(order.len()).min(order.len());
        order.insert(at, id);
        self.workspace.align_tabs_to_group_order();
    }

    fn remove_from_order(&mut self, id: TabId, group: GroupId) {
        if let Some(index) = self.group_index(group) {
            self.workspace.tab_groups[index]
                .tab_order
                .retain(|it| *it != id);
        }
    }

    /// Where in its group a tab sits, read before it is taken out, so
    /// `settle` knows which tab slid into its place.
    fn slot_of(&self, id: TabId) -> Option<usize> {
        let tab = self.workspace.tab_ref(id)?;
        let group = self.workspace.group(tab.group_id())?;
        group.tab_order.iter().position(|it| *it == id)
    }

    /// A group after a tab left it: another tab shown, or the group gone.
    fn settle(&mut self, group: GroupId, vacated: Option<usize>) {
        let Some(index) = self.group_index(group) else {
            return;
        };
        let remaining: Vec<TabId> = self
            .workspace
            .tabs_in_group(group)
            .iter()
            .map(TabRef::id)
            .collect();
        if remaining.is_empty() {
            self.remove_emptied_group(index);
            return;
        }
        let group = &mut self.workspace.tab_groups[index];
        if group.shown_tab_id.is_some_and(|it| remaining.contains(&it)) {
            return;
        }
        // The tab that slid into the vacated place, which is the one to its
        // right; the last where the tab that left was itself last.
        let last = remaining.len() - 1;
        group.shown_tab_id = Some(remaining[vacated.unwrap_or(last).min(last)]);
    }

    /// The focus, where it was this group's, passes to the group that slid
    /// into its place, as a strip's shown tab does.
    fn remove_emptied_group(&mut self, index: usize) {
        let removed = self.workspace.tab_groups.remove(index);
        let worktree = removed.worktree_id;
        let slot = self.workspace.tab_groups[..index]
            .iter()
            .filter(|group| group.worktree_id == worktree)
            .count();
        if self.workspace.focused_group_by_worktree.get(&worktree) != Some(&removed.id) {
            return;
        }
        let survivors: Vec<GroupId> = self
            .workspace
            .groups_in(&worktree)
            .map(|group| group.id)
            .collect();
        match survivors.get(slot.min(survivors.len().saturating_sub(1))) {
            Some(next) => {
                self.workspace
                    .focused_group_by_worktree
                    .insert(worktree, *next);
            }
            None => {
                self.workspace.focused_group_by_worktree.remove(&worktree);
            }
        }
    }
}

/// A session starting in the worktree's folder, titled by its command's
/// program; a plain shell's title is saved empty and put in words when drawn.
fn new_session(
    workspace: &SavedWorkspace,
    worktree: &WorktreeId,
    command: Option<Vec<String>>,
) -> Option<TerminalSession> {
    let found = workspace.worktree(worktree)?;
    let title = command
        .as_ref()
        .and_then(|command| command.first())
        .map(|program| program_name(program).to_owned())
        .unwrap_or_default();
    let mut session = TerminalSession::new(worktree.clone(), found.folder().to_path_buf(), title);
    session.command = command;
    Some(session)
}

#[cfg(test)]
mod tests;
