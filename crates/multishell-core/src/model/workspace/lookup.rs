use std::path::Path;

use super::Workspace;
use crate::model::project::Project;
use crate::model::session::TerminalSession;
use crate::model::tabs::{GroupId, TabGroup, TabId, TabRef, TerminalTab};
use crate::model::worktree::Worktree;
use crate::shared::id::SessionId;

impl Workspace {
    pub fn project(&self, id: &Path) -> Option<&Project> {
        self.projects.iter().find(|project| project.id() == id)
    }

    pub fn worktree(&self, id: &Path) -> Option<&Worktree> {
        self.worktrees.iter().find(|worktree| worktree.id() == id)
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
}
