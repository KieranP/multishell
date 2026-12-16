//! The sidebar as the helper reads and works it: its rows as JSON, a project's
//! chevron, its Hidden row's, and the filter.

use gpui::{App, Context, Window};
use multishell_core::model::project::ProjectId;
use multishell_core::model::worktree::Worktree;
use multishell_daemon::SessionState;
use multishell_daemon::control::{control_id, wire_uuid};
use serde_json::{Value, json};

use super::listing::{ListingEntry, empty_message};
use super::project_row::collapsed_state;
use super::{PaneRow, SavedWorkspace, Sidebar};
use crate::agents;
use crate::projects;
use crate::workspace_state::saved_workspace;
use crate::worktrees::{self, AutoRenameState, display_name, shown_creation, state_word};

impl Sidebar {
    /// `sidebar list`'s answer, as the Swift app printed it.
    pub(crate) fn record(&self, cx: &App) -> Value {
        let Some(workspace) = saved_workspace(cx) else {
            return json!({ "filterText": "", "projects": [] });
        };
        let entries = self.listing.entries(workspace);
        let projects: Vec<Value> = entries
            .iter()
            .map(|entry| self.project_record(workspace, entry, cx))
            .collect();
        let mut record = json!({
            "filterText": self.listing.filter_text,
            "projects": projects,
        });
        if let Some(message) = empty_message(!workspace.projects.is_empty(), entries.len()) {
            record["emptyMessage"] = json!(message);
        }
        record
    }

    fn project_record(
        &self,
        workspace: &SavedWorkspace,
        entry: &ListingEntry<'_>,
        cx: &App,
    ) -> Value {
        let id = entry.project.id();
        let records = |is_shown: bool, listed: &[&Worktree]| -> Vec<Value> {
            if !is_shown {
                return Vec::new();
            }
            self.in_drawn_order(workspace, entry.project, listed, cx)
                .into_iter()
                .map(|worktree| self.worktree_record(workspace, worktree, cx))
                .collect()
        };
        let state = SessionState::most_urgent(
            workspace
                .worktrees_of(id)
                .filter_map(|worktree| self.worktree_tabs.get(worktree.id())?.state),
        );
        let mut record = json!({
            "id": control_id::project(&id.display().to_string()),
            "name": entry.project.name(),
            "isExpanded": entry.is_expanded,
            "worktrees": records(entry.is_expanded, &entry.worktrees),
            "hiddenWorktreeCount": entry.hidden.len(),
            "isHiddenSectionExpanded": entry.is_hidden_section_expanded,
            "hiddenWorktrees": records(entry.shows_hidden_worktrees(), &entry.hidden),
        });
        if let Some(state) = collapsed_state(entry.is_expanded, state) {
            record["state"] = json!(state_word(state));
        }
        record
    }

    fn worktree_record(&self, workspace: &SavedWorkspace, worktree: &Worktree, cx: &App) -> Value {
        let id = worktree.id();
        let tabs = self.worktree_tabs.get(id).copied().unwrap_or_default();
        let auto_rename = worktrees::auto_rename_state(id, cx);
        let shows_panes = workspace.selected_worktree_id.as_ref() == Some(id)
            && shown_creation(cx).is_none()
            && !agents::is_board_shown(cx);
        let panes: Vec<Value> = self
            .selected_rows
            .iter()
            .filter(|_| shows_panes)
            .map(|row| pane_record(workspace, row))
            .collect();
        let mut record = json!({
            "id": control_id::worktree(&id.display().to_string()),
            "name": display_name(workspace, worktree),
            "isRenaming": self.naming.as_ref().is_some_and(|naming| naming.worktree == *id),
            "isAutoRenaming": auto_rename == Some(&AutoRenameState::Running),
            "isInView": tabs.is_in_view,
            "terminalCount": tabs.terminal_count,
            "panes": panes,
        });
        if let Some(AutoRenameState::Failed(said)) = auto_rename {
            record["autoRenameFailure"] = json!(said);
        }
        if let Some(state) = tabs.state {
            record["state"] = json!(state_word(state));
        }
        record
    }

    /// The project's chevron clicked, where the row is not so already. One the
    /// filter leaves out has no chevron, so its stored flag is set.
    pub(crate) fn set_expanded(
        &mut self,
        project: &ProjectId,
        is_expanded: bool,
        cx: &mut Context<Sidebar>,
    ) {
        let drawn = saved_workspace(cx).and_then(|workspace| {
            let entries = self.listing.entries(workspace);
            let entry = entries.iter().find(|it| it.project.id() == project)?;
            Some(entry.is_expanded)
        });
        match drawn {
            Some(drawn) if drawn != is_expanded => self.toggle_expansion(project, drawn, cx),
            Some(_) => {}
            None => projects::set_expanded(project, is_expanded, cx),
        }
    }

    pub(crate) fn set_hidden_section_expanded(
        &mut self,
        project: &ProjectId,
        is_expanded: bool,
        cx: &mut Context<Sidebar>,
    ) {
        if self.listing.expanded_hidden_sections.contains(project) != is_expanded {
            self.listing.toggle_hidden_section(project);
            self.listing_changed(cx);
        }
    }

    /// The text as typed in the field, which leaves the keyboard where the
    /// user has it; none closes the field.
    pub(crate) fn set_filter_text(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Sidebar>,
    ) {
        if !text.is_empty() {
            let field = self.open_filter_field(window, cx);
            field.update(cx, |field, cx| field.set_text(text, cx));
        } else if self.filter_field.is_some() {
            self.close_filter(cx);
        }
    }
}

fn pane_record(workspace: &SavedWorkspace, row: &PaneRow) -> Value {
    let is_action = workspace
        .sessions
        .iter()
        .any(|session| session.id.uuid() == row.pane && session.action_name.is_some());
    let mut record = json!({
        "id": wire_uuid::text(row.pane),
        "title": row.title,
        "isFocused": row.is_focused,
        "isAction": is_action,
    });
    if let Some(state) = row.state {
        record["state"] = json!(state_word(state));
    }
    if let Some(agent) = &row.agent {
        record["agent"] = json!(agent);
    }
    record
}
