use std::path::Path;

use super::Workspace;
use crate::model::project::Project;
use crate::model::session::TerminalSession;
use crate::model::tabs::{GroupId, TabGroup, TabId, TabRef, TerminalTab};
use crate::model::worktree::Worktree;
use crate::shared::cycle_direction::{CycleDirection, neighbour};
use crate::shared::id::SessionId;

impl Workspace {
    pub fn project(&self, id: &Path) -> Option<&Project> {
        self.projects.iter().find(|project| project.id() == id)
    }

    pub fn worktree(&self, id: &Path) -> Option<&Worktree> {
        self.worktrees.iter().find(|worktree| worktree.id() == id)
    }

    /// The host a worktree's project runs on: `Some(None)` for this machine,
    /// `None` where no such worktree or project is saved.
    pub fn host_of(&self, worktree: &Path) -> Option<Option<&str>> {
        let worktree = self.worktree(worktree)?;
        let project = self.project(&worktree.project_id)?;
        Some(project.host.as_deref())
    }

    pub fn worktrees_of<'a>(&'a self, project: &'a Path) -> impl Iterator<Item = &'a Worktree> {
        self.worktrees
            .iter()
            .filter(move |worktree| worktree.project_id == project)
    }

    pub fn selected_worktree(&self) -> Option<&Worktree> {
        self.selected_worktree_id
            .as_deref()
            .and_then(|id| self.worktree(id))
    }

    pub fn session(&self, id: SessionId) -> Option<&TerminalSession> {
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
    pub fn groups_in<'a>(&'a self, worktree: &'a Path) -> impl Iterator<Item = &'a TabGroup> {
        self.tab_groups
            .iter()
            .filter(move |group| group.worktree_id == worktree)
    }

    /// The group a worktree's keystrokes go to, falling back to its first so
    /// a hand-edited file still shows a strip.
    pub fn focused_group<'a>(&'a self, worktree: &'a Path) -> Option<&'a TabGroup> {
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
    pub fn active_tab<'a>(&'a self, worktree: &'a Path) -> Option<&'a TerminalTab> {
        self.focused_group(worktree)
            .and_then(|group| group.shown_tab_id)
            .and_then(|id| self.tab(id))
    }

    /// The terminal tab one of whose panes `session` is.
    pub fn tab_owning(&self, session: SessionId) -> Option<&TerminalTab> {
        self.tabs.iter().find(|tab| tab.root.contains(session))
    }

    /// A worktree's terminal tabs, in the order an older build reads them.
    pub fn tabs_in<'a>(&'a self, worktree: &'a Path) -> impl Iterator<Item = &'a TerminalTab> {
        self.tabs
            .iter()
            .filter(move |tab| tab.worktree_id == worktree)
    }

    pub fn sessions_in<'a>(
        &'a self,
        worktree: &'a Path,
    ) -> impl Iterator<Item = &'a TerminalSession> {
        self.sessions
            .iter()
            .filter(move |session| session.worktree_id == worktree)
    }

    /// The tab a group shows, of any kind.
    pub fn shown_tab_ref(&self, group: &TabGroup) -> Option<TabRef<'_>> {
        group
            .shown_tab_id
            .and_then(|id| self.tab_ref(id))
            .filter(|tab| tab.group_id() == group.id)
    }

    /// Every group's shown tab: what "the user can see this" means.
    pub fn shown_tabs<'a>(&'a self, worktree: &'a Path) -> Vec<TabRef<'a>> {
        self.groups_in(worktree)
            .filter_map(|group| self.shown_tab_ref(group))
            .collect()
    }

    /// The group both tabs sit in, `None` where they sit apart.
    pub fn shared_group(&self, a: TabId, b: TabId) -> Option<GroupId> {
        let group = self.tab_ref(a)?.group_id();
        (self.tab_ref(b)?.group_id() == group).then_some(group)
    }

    /// The tab one place along its group's strip, wrapping at either end.
    pub fn neighbour_of_tab(&self, id: TabId, direction: CycleDirection) -> Option<TabRef<'_>> {
        let strip = self.tabs_in_group(self.tab_ref(id)?.group_id());
        neighbour(&strip, direction, |tab| tab.id() == id).copied()
    }
}
