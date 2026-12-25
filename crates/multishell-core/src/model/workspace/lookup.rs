use super::SavedWorkspace;
use crate::model::project::{Host, Project, ProjectId};
use crate::model::session::TerminalSession;
use crate::model::tabs::{GroupId, TabGroup, TabId, TabRef, TerminalTab};
use crate::model::worktree::{Worktree, WorktreeId};
use crate::shared::cycle_direction::{CycleDirection, neighbour};
use crate::shared::id::PaneId;

impl SavedWorkspace {
    pub fn project(&self, id: &ProjectId) -> Option<&Project> {
        self.projects.iter().find(|project| project.id() == id)
    }

    pub fn worktree(&self, id: &WorktreeId) -> Option<&Worktree> {
        self.worktrees.iter().find(|worktree| worktree.id() == id)
    }

    pub fn project_of(&self, worktree: &WorktreeId) -> Option<&Project> {
        self.project(&self.worktree(worktree)?.project_id)
    }

    /// Whether its project's Hidden section lists it. A main worktree marked so
    /// by a hand-edited file is not.
    pub fn is_hidden(&self, worktree: &Worktree) -> bool {
        worktree.is_hideable() && self.hidden_worktree_ids.contains(worktree.id())
    }

    /// The host a worktree's project runs on; `None` where no such worktree
    /// or project is saved.
    pub fn host_of(&self, worktree: &WorktreeId) -> Option<Host<'_>> {
        let name = self.project_of(worktree)?.host.as_deref();
        Some(name.map_or(Host::ThisMachine, Host::Remote))
    }

    pub fn worktrees_of<'a>(
        &'a self,
        project: &'a ProjectId,
    ) -> impl Iterator<Item = &'a Worktree> {
        self.worktrees
            .iter()
            .filter(move |worktree| worktree.project_id == *project)
    }

    pub fn selected_worktree(&self) -> Option<&Worktree> {
        self.selected_worktree_id
            .as_ref()
            .and_then(|id| self.worktree(id))
    }

    pub fn session(&self, id: PaneId) -> Option<&TerminalSession> {
        self.sessions.iter().find(|session| session.id == id)
    }

    pub fn tab(&self, id: TabId) -> Option<&TerminalTab> {
        self.tabs.iter().find(|tab| tab.id == id)
    }

    /// A tab of any kind: the one lookup a site asks before switching on the kind.
    pub fn tab_ref(&self, id: TabId) -> Option<TabRef<'_>> {
        if let Some(tab) = self.tab(id) {
            return Some(TabRef::Terminal(tab));
        }
        if let Some(tab) = self.file_tabs.iter().find(|tab| tab.id == id) {
            return Some(TabRef::File(tab));
        }
        self.all_changes_tabs
            .iter()
            .find(|tab| tab.id == id)
            .map(TabRef::AllChanges)
    }

    pub fn group(&self, id: GroupId) -> Option<&TabGroup> {
        self.tab_groups.iter().find(|group| group.id == id)
    }

    /// A worktree's groups, left to right.
    pub fn groups_in<'a>(&'a self, worktree: &'a WorktreeId) -> impl Iterator<Item = &'a TabGroup> {
        self.tab_groups
            .iter()
            .filter(move |group| group.worktree_id == *worktree)
    }

    /// The group a worktree's keystrokes go to, falling back to its first so
    /// a hand-edited file still shows a strip.
    pub fn focused_group<'a>(&'a self, worktree: &'a WorktreeId) -> Option<&'a TabGroup> {
        self.focused_group_by_worktree
            .get(worktree)
            .and_then(|id| self.groups_in(worktree).find(|group| group.id == *id))
            .or_else(|| self.groups_in(worktree).next())
    }

    /// One group's tabs of every kind, in strip order.
    pub fn tabs_in_group(&self, group: GroupId) -> Vec<TabRef<'_>> {
        let Some(group) = self.group(group) else {
            return Vec::new();
        };
        group
            .tab_order
            .iter()
            .filter_map(|id| self.tab_ref(*id))
            .filter(|tab| tab.group_id() == group.id)
            .collect()
    }

    /// The terminal tab the user is working in: the focused group's, `None`
    /// where that group shows another kind.
    pub fn active_tab<'a>(&'a self, worktree: &'a WorktreeId) -> Option<&'a TerminalTab> {
        self.focused_group(worktree)
            .and_then(|group| group.shown_tab_id)
            .and_then(|id| self.tab(id))
    }

    /// The terminal tab one of whose panes `session` is.
    pub fn tab_owning(&self, session: PaneId) -> Option<&TerminalTab> {
        self.tabs.iter().find(|tab| tab.root.contains(session))
    }

    /// A worktree's terminal tabs, in the order an older build reads them.
    pub fn tabs_in<'a>(
        &'a self,
        worktree: &'a WorktreeId,
    ) -> impl Iterator<Item = &'a TerminalTab> {
        self.tabs
            .iter()
            .filter(move |tab| tab.worktree_id == *worktree)
    }

    pub fn sessions_in<'a>(
        &'a self,
        worktree: &'a WorktreeId,
    ) -> impl Iterator<Item = &'a TerminalSession> {
        self.sessions
            .iter()
            .filter(move |session| session.worktree_id == *worktree)
    }

    /// The tab a group shows, of any kind.
    pub fn shown_tab_ref(&self, group: &TabGroup) -> Option<TabRef<'_>> {
        group
            .shown_tab_id
            .and_then(|id| self.tab_ref(id))
            .filter(|tab| tab.group_id() == group.id)
    }

    pub fn is_shown_in_group(&self, tab: TabId, group: GroupId) -> bool {
        self.group(group)
            .is_some_and(|group| group.shown_tab_id == Some(tab))
    }

    /// Every group's shown tab: what "the user can see this" means.
    pub fn shown_tabs<'a>(&'a self, worktree: &'a WorktreeId) -> Vec<TabRef<'a>> {
        self.groups_in(worktree)
            .filter_map(|group| self.shown_tab_ref(group))
            .collect()
    }

    /// The tab one place along its group's strip, wrapping at either end.
    pub fn neighbour_of_tab(&self, id: TabId, direction: CycleDirection) -> Option<TabRef<'_>> {
        let strip = self.tabs_in_group(self.tab_ref(id)?.group_id());
        neighbour(&strip, direction, |tab| tab.id() == id).copied()
    }
}
