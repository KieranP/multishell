use super::SavedWorkspace;
use crate::model::project::{Host, Project, ProjectId};
use crate::model::session::TerminalSession;
use crate::model::tabs::{GroupId, TabGroup, TabId, TabRef, TerminalTab};
use crate::model::worktree::{Worktree, WorktreeId, WorktreeRowId};
use crate::shared::cycle_direction::{CycleDirection, neighbour};
use crate::shared::id::PaneId;

impl SavedWorkspace {
    pub fn project(&self, id: &ProjectId) -> Option<&Project> {
        self.projects.iter().find(|project| project.id() == id)
    }

    /// The first project's record, where two list the folder.
    pub fn worktree(&self, id: &WorktreeId) -> Option<&Worktree> {
        self.worktrees.iter().find(|worktree| worktree.id() == id)
    }

    pub fn worktree_in_row(&self, row: &WorktreeRowId) -> Option<&Worktree> {
        self.worktrees
            .iter()
            .find(|it| *it.id() == row.worktree && it.project_id == row.project)
    }

    pub fn project_of(&self, worktree: &WorktreeId) -> Option<&Project> {
        self.project(&self.worktree(worktree)?.project_id)
    }

    /// The project `worktree` is in, else the only one there is.
    pub fn project_id_of_or_only(&self, worktree: Option<&WorktreeId>) -> Option<&ProjectId> {
        let holding = worktree.and_then(|id| self.worktree(id));
        match (holding, self.projects.as_slice()) {
            (Some(worktree), _) => Some(&worktree.project_id),
            (None, [only]) => Some(only.id()),
            (None, _) => None,
        }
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
        self.tab_refs().find(|tab| tab.id() == id)
    }

    /// Every tab of every kind.
    pub(crate) fn tab_refs(&self) -> impl Iterator<Item = TabRef<'_>> {
        let terminals = self.tabs.iter().map(TabRef::Terminal);
        let files = self.file_tabs.iter().map(TabRef::File);
        let all_changes = self.all_changes_tabs.iter().map(TabRef::AllChanges);
        terminals.chain(files).chain(all_changes)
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

    pub fn tab_ids_in_group(&self, group: GroupId) -> Vec<TabId> {
        self.tabs_in_group(group).iter().map(TabRef::id).collect()
    }

    /// A worktree's tabs of every kind, group by group, each in its strip's order.
    pub fn tabs_in_strip_order<'a>(
        &'a self,
        worktree: &'a WorktreeId,
    ) -> impl Iterator<Item = TabRef<'a>> {
        self.groups_in(worktree)
            .flat_map(|group| self.tabs_in_group(group.id))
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

    /// `false` for `focused_group`'s stand-in where none is saved.
    pub fn is_group_saved_as_focused(&self, id: GroupId) -> bool {
        self.group(id).is_some_and(|group| {
            self.focused_group_by_worktree.get(&group.worktree_id) == Some(&id)
        })
    }

    /// Whether `activate_tab` would find the tab in place already.
    pub fn is_tab_active(&self, id: TabId) -> bool {
        self.tab_ref(id).is_some_and(|tab| {
            let group = tab.group_id();
            self.is_shown_in_group(id, group) && self.is_group_saved_as_focused(group)
        })
    }

    /// Whether `focus_session` would find the pane, its tab and its group in place already.
    pub fn is_session_focused(&self, id: PaneId) -> bool {
        self.tab_owning(id)
            .is_some_and(|tab| tab.focused_session_id == id && self.is_tab_active(tab.id))
    }

    /// Whether the session is an agent's and was last known by another conversation.
    pub fn is_new_conversation(&self, id: PaneId, conversation: &str) -> bool {
        self.session(id).is_some_and(|session| {
            session.agent_id.is_some()
                && session.agent_conversation_id.as_deref() != Some(conversation)
        })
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
