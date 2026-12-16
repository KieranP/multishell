//! The switcher's rows read from the app, unmatched and in sidebar order:
//! every worktree by its project's sort with its hidden ones after the rest,
//! and each worktree's tabs in their strips' order.

use std::collections::HashMap;

use gpui::App;
use multishell_core::model::project::Project;
use multishell_core::model::tabs::{TabRef, TerminalTab};
use multishell_core::model::workspace::Workspace as SavedWorkspace;
use multishell_core::model::worktree::{Worktree, WorktreeId};

use super::file_matches::{file_row, name_offsets};
use super::files::SwitcherFiles;
use super::query::SwitcherQuery;
use super::recent::recent_worktrees;
use super::rows::{SwitcherRow, SwitcherRowKind, SwitcherTarget, branch_span, path};
use super::sections::{FileRows, RowSource};
use crate::agent_launch::agent_display_name;
use crate::agents::{agent_at_prompt, began_for};
use crate::git_state;
use crate::menus::ListedMenuItem;
use crate::project_glyphs::project_glyph;
use crate::projects;
use crate::shared_settings::project_in_force;
use crate::sidebar::icon_tint_slot;
use crate::tabs::{OpenPanes, numbered_panes, pane_title};
use crate::words::t;
use crate::workspace::abbreviated_path;
use crate::worktrees::{WorktreeTabs, active_worktrees, display_name, sorted_worktrees};

/// Recent lists this many.
const RECENT_LISTED: usize = 6;

/// What the rows are read from, the sidebar's order worked out once.
pub(crate) struct AppRows<'a> {
    pub(crate) workspace: &'a SavedWorkspace,
    pub(crate) panes: &'a OpenPanes,
    pub(crate) worktree_tabs: &'a HashMap<WorktreeId, WorktreeTabs>,
    pub(crate) worktree_in_view: Option<&'a WorktreeId>,
    pub(crate) commands: &'a [ListedMenuItem],
    pub(crate) files: Option<&'a SwitcherFiles>,
    order: Vec<(&'a Project, &'a Worktree)>,
    cx: &'a App,
}

impl<'a> AppRows<'a> {
    pub(crate) fn new(
        workspace: &'a SavedWorkspace,
        panes: &'a OpenPanes,
        worktree_tabs: &'a HashMap<WorktreeId, WorktreeTabs>,
        commands: &'a [ListedMenuItem],
        files: Option<&'a SwitcherFiles>,
        cx: &'a App,
    ) -> AppRows<'a> {
        let active = active_worktrees(worktree_tabs);
        let mut order = Vec::new();
        for project in &workspace.projects {
            let listed: Vec<&Worktree> = workspace.worktrees_of(project.id()).collect();
            let sorted = sorted_worktrees(
                workspace,
                &project_in_force(project, cx).settings,
                &listed,
                &active,
                git_state::trunk_of(project.id(), cx),
                |worktree| git_state::last_commit_time_of(worktree, cx),
            );
            let (shown, hidden): (Vec<_>, Vec<_>) = sorted
                .into_iter()
                .partition(|worktree| !workspace.hidden_worktree_ids.contains(worktree.id()));
            order.extend(shown.into_iter().chain(hidden).map(|it| (project, it)));
        }
        AppRows {
            workspace,
            panes,
            worktree_tabs,
            worktree_in_view: crate::workspace::worktree_in_view(cx),
            commands,
            files,
            order,
            cx,
        }
    }

    fn worktree_row(&self, project: &Project, worktree: &Worktree) -> SwitcherRow {
        let branch = worktree.name();
        let project_name = project.name();
        let name = match self.workspace.custom_worktree_names.get(worktree.id()) {
            Some(custom) => format!("{branch} ({custom})"),
            None => branch.clone(),
        };
        let mut row = SwitcherRow::new(
            SwitcherTarget::Worktree(worktree.id().clone()),
            SwitcherRowKind::Worktree,
            path(&[&project_name, &name]),
            String::new(),
        );
        row.branch_span = Some(branch_span(&branch, &project_name));
        row.state = self
            .worktree_tabs
            .get(worktree.id())
            .and_then(|tabs| tabs.state);
        row.status = git_state::status_of(worktree.id(), self.cx).cloned();
        row
    }

    /// An agent's pane ends its path with the agent, so `claude` finds it,
    /// and reads its own title after; a shell's ends with its title.
    fn pane_rows(
        &self,
        tab: &TerminalTab,
        place: &str,
        span: &std::ops::Range<usize>,
        agents_only: bool,
    ) -> Vec<SwitcherRow> {
        let mut rows = Vec::new();
        let numbered = numbered_panes(tab);
        let pane_count = numbered.len();
        for (pane, number) in numbered {
            let Some(session) = self.workspace.session(pane) else {
                continue;
            };
            let summary = self.panes.summary(pane, self.cx);
            let agent = agent_at_prompt(summary, Some(session));
            if agents_only && agent.is_none() {
                continue;
            }
            let title = pane_title(tab, Some(session), summary);
            let (kind, last_step, location) = match agent {
                Some(agent) => (
                    SwitcherRowKind::Agent(agent.to_owned()),
                    agent_display_name(agent),
                    title,
                ),
                None => {
                    let is_action = session.action_name.is_some();
                    (SwitcherRowKind::Shell { is_action }, title, String::new())
                }
            };
            let mut row = SwitcherRow::new(
                SwitcherTarget::Pane(pane),
                kind,
                path(&[place, &last_step]),
                location,
            );
            row.position = number.map(|number| (number, pane_count));
            row.branch_span = Some(span.clone());
            row.state = summary.and_then(|summary| summary.state);
            row.since = summary.and_then(|summary| began_for(pane, summary.detail.age, self.cx));
            rows.push(row);
        }
        rows
    }
}

impl RowSource for AppRows<'_> {
    fn tab_rows(&self, agents_only: bool) -> Vec<SwitcherRow> {
        let mut rows = Vec::new();
        for (project, worktree) in &self.order {
            let project_name = project.name();
            let branch = worktree.name();
            let place = path(&[&project_name, &branch]);
            let span = branch_span(&branch, &project_name);
            for group in self.workspace.groups_in(worktree.id()) {
                for tab in self.workspace.tabs_in_group(group.id) {
                    let (target, kind, name) = match tab {
                        TabRef::Terminal(tab) => {
                            rows.extend(self.pane_rows(tab, &place, &span, agents_only));
                            continue;
                        }
                        _ if agents_only => continue,
                        TabRef::File(tab) => (
                            SwitcherTarget::FileTab(tab.id),
                            SwitcherRowKind::FileTab,
                            tab.path.rsplit('/').next().unwrap_or(&tab.path).to_owned(),
                        ),
                        TabRef::AllChanges(tab) => (
                            SwitcherTarget::AllChangesTab(tab.id),
                            SwitcherRowKind::AllChangesTab,
                            t!("tab-all-changes"),
                        ),
                    };
                    let mut row =
                        SwitcherRow::new(target, kind, path(&[&place, &name]), String::new());
                    row.branch_span = Some(span.clone());
                    rows.push(row);
                }
            }
        }
        rows
    }

    fn worktree_rows(&self) -> Vec<SwitcherRow> {
        self.order
            .iter()
            .map(|(project, worktree)| self.worktree_row(project, worktree))
            .collect()
    }

    /// A remote project's folder is on its host, whose home this side does not know.
    fn project_rows(&self) -> Vec<SwitcherRow> {
        let home = std::env::home_dir();
        self.workspace
            .projects
            .iter()
            .map(|project| {
                let settings = project_in_force(project, self.cx).settings;
                let home = project.host.is_none().then_some(home.as_deref()).flatten();
                SwitcherRow::new(
                    SwitcherTarget::Project(project.id().clone()),
                    SwitcherRowKind::Project {
                        glyph: project_glyph(settings.icon_glyph.as_deref()),
                        tint: icon_tint_slot(settings.icon_tint()),
                        is_missing: projects::is_missing(project.id(), self.cx),
                    },
                    project.name(),
                    abbreviated_path(project.folder(), home),
                )
            })
            .collect()
    }

    /// A worktree gone since it was turned to has no row.
    fn recent_rows(&self) -> Vec<SwitcherRow> {
        recent_worktrees(self.cx)
            .iter()
            .filter(|id| Some(*id) != self.worktree_in_view)
            .filter_map(|id| {
                let worktree = self.workspace.worktree(id)?;
                let project = self.workspace.project(&worktree.project_id)?;
                Some(self.worktree_row(project, worktree))
            })
            .take(RECENT_LISTED)
            .collect()
    }

    fn command_rows(&self) -> Vec<SwitcherRow> {
        self.commands
            .iter()
            .map(|command| {
                let menus = command
                    .path
                    .split_last()
                    .map_or(&[][..], |(_, menus)| menus);
                let application = t!("switcher-application-menu");
                let menus: Vec<&str> = match menus.split_first() {
                    Some((_, below)) if command.is_in_app_menu => {
                        std::iter::once(application.as_str())
                            .chain(below.iter().map(String::as_str))
                            .collect()
                    }
                    _ => menus.iter().map(String::as_str).collect(),
                };
                let mut row = SwitcherRow::new(
                    SwitcherTarget::Command(command.path.clone()),
                    SwitcherRowKind::Command,
                    command.switcher_title(),
                    path(&menus),
                );
                row.shortcut = command.shortcut.clone();
                row.is_checked = command.is_checked;
                row
            })
            .collect()
    }

    fn file_rows(&self, query: &SwitcherQuery, limit: usize) -> Option<FileRows> {
        let worktree = self.workspace.selected_worktree()?;
        let files = self.files.filter(|files| files.worktree() == worktree.id());
        let paths = files.map_or_else(Vec::new, |files| files.paths(query, limit));
        let rows = paths
            .iter()
            .map(|path| {
                let mut row = file_row(path, worktree.id());
                if !query.is_empty() {
                    row.title_offsets = name_offsets(query, &row.title);
                }
                row
            })
            .collect();
        Some(FileRows {
            worktree_name: display_name(self.workspace, worktree),
            rows,
        })
    }
}
