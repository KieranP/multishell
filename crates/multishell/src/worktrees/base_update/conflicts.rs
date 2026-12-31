//! An agent told of the conflicts a merge or rebase stopped on: one picked in
//! the worktree's menu, or a new tab's, which the settings can open unasked.

use gpui::{App, AsyncApp, Context, Task, Window};
use multishell_core::model::worktree::{WorktreeId, WorktreeRowId};
use multishell_core::shared::id::PaneId;
use multishell_core::shared::text::lines_of_any_break;
use multishell_daemon::ClientError;
use multishell_daemon::worktrees::{BaseUpdateOutcome, UpdateConflicts};
use multishell_git::UpdateMethod;

use super::{AskedUpdate, BaseUpdateStep, EndedUpdate, Target};
use crate::agent_launch::{open_agent_tab, preferred_agent_of_project};
use crate::dialogs::alert_words::{AlertWords, no_agent_chosen};
use crate::handoff::note_text::note_file_name;
use crate::handoff::recipients::HandoffRecipient;
use crate::handoff::{Handoff, HandoffFailure, WrittenNote, not_pasted_words};
use crate::words::t;
use crate::workspace::{Workspace, WorktreePlacement, start_shells_of};
use crate::workspace_state::{listed_worktree, saved_workspace, worktree_in_row};
use crate::worktrees::folder_check::folder_refusal;
use crate::worktrees::{has_stage, select_in_view};

/// What came of opening an agent on the conflicts.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ConflictTab {
    /// Nothing was to open, or the worktree is being taken down.
    NotWanted,
    Opened(PaneId),
    /// For whoever asked to say.
    NotOpened(AlertWords),
}

impl EndedUpdate {
    pub(crate) fn opened_pane(&self) -> Option<PaneId> {
        match self.conflict_tab {
            ConflictTab::Opened(pane) => Some(pane),
            ConflictTab::NotWanted | ConflictTab::NotOpened(_) => None,
        }
    }
}

/// A stop's unmerged paths, as an agent is told of them.
struct Conflicts {
    method: UpdateMethod,
    worktree_name: String,
    paths: Vec<String>,
}

impl Conflicts {
    fn file_name(&self) -> String {
        note_file_name("conflicts", &self.worktree_name)
    }

    fn document(&self) -> String {
        let command = self.method.agent_continue_command();
        let introduction = match self.method {
            UpdateMethod::Merge => t!("conflicts-handoff-merge-introduction", command = command),
            UpdateMethod::Rebase => t!("conflicts-handoff-rebase-introduction", command = command),
        };
        // A path's own line break must not start a line outside the list.
        let paths = self.paths.iter().flat_map(|path| lines_of_any_break(path));
        let listed: String = paths.map(|line| format!("    {line}\n")).collect();
        format!("{introduction}\n\n{listed}")
    }

    /// Run as the new agent starts, so it says how to finish too.
    fn prompt(&self, mention: &str) -> String {
        t!(
            "conflicts-handoff-prompt",
            path = mention,
            command = self.method.agent_continue_command()
        )
    }

    fn handoff(&self) -> Handoff {
        Handoff {
            file_name: self.file_name(),
            document: self.document(),
            sentence: |path| t!("conflicts-handoff-sentence", path = path),
        }
    }
}

/// Send Conflicts To's New Agent Tab, the worktree then in view.
pub(crate) fn send_conflicts_to_new_agent_tab(row: &WorktreeRowId, cx: &mut App) {
    let Some(target) = worktree_in_row(row, cx).and_then(|listed| Target::of(listed, cx)) else {
        return;
    };
    cx.spawn(async move |cx| {
        if let Some(conflicts) = target.read_conflicts(cx).await {
            let opened = target
                .open_conflict_tab(&conflicts, WorktreePlacement::InView, cx)
                .await;
            target.tell_if_not_opened(opened, cx);
        }
    })
    .detach();
}

impl Workspace {
    /// The conflicts as they stand now, at the agent's prompt, its pane then in
    /// view. An agent that left meanwhile is sent nothing.
    pub(crate) fn send_conflicts(
        &mut self,
        recipient: HandoffRecipient,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let listed = listed_worktree(&recipient.worktree, cx);
        let Some(target) = listed.and_then(|listed| Target::of(listed, cx)) else {
            return;
        };
        cx.spawn_in(window, async move |workspace, cx| {
            let Some(conflicts) = target.read_conflicts(cx).await else {
                return;
            };
            let telling = workspace.update_in(cx, |workspace, window, cx| {
                workspace.tell_of_conflicts(target, &conflicts, recipient, window, cx)
            });
            if let Ok(telling) = telling {
                telling.await;
            }
        })
        .detach();
    }

    fn tell_of_conflicts(
        &mut self,
        target: Target,
        conflicts: &Conflicts,
        recipient: HandoffRecipient,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Task<()> {
        if !self.can_hand_to(&recipient, cx) {
            return Task::ready(());
        }
        let (pane, agent_name) = (recipient.pane, recipient.agent_name.clone());
        let sending = self.hand_over(conflicts.handoff(), recipient, false, window, cx);
        cx.spawn(async move |workspace, cx| match sending.await {
            Ok(()) => {
                let _window_closed = workspace.update(cx, |workspace, cx| {
                    workspace.show_pane(pane, cx).alert_if_refused(cx);
                });
            }
            Err(HandoffFailure::NotPasted) => {
                let title = t!("conflicts-not-sent-title");
                let words = AlertWords::new(title, not_pasted_words(&agent_name));
                target.alert(&words, cx);
            }
            Err(HandoffFailure::NotWritten(words)) => {
                target.alert(&words, cx);
            }
        })
    }
}

impl AskedUpdate {
    /// Once for the run that stopped, so a stop left standing opens no second tab.
    pub(super) async fn send_conflicts_unasked(
        &self,
        outcome: &BaseUpdateOutcome,
        cx: &mut AsyncApp,
    ) -> ConflictTab {
        let paths = match outcome {
            BaseUpdateOutcome::Stopped { conflicted_paths } if !conflicted_paths.is_empty() => {
                conflicted_paths.clone()
            }
            _ => return ConflictTab::NotWanted,
        };
        let sends = cx.update(|cx| {
            let workspace = saved_workspace(cx)?;
            let project = workspace.project(&self.target.row.project)?;
            Some(workspace.sends_conflicts_to_preferred_agent(project))
        });
        if sends != Some(true) {
            return ConflictTab::NotWanted;
        }
        let conflicts = Conflicts {
            method: self.method,
            worktree_name: cx.update(|cx| self.target.name(Some(self.branch.clone()), cx)),
            paths,
        };
        self.target
            .open_conflict_tab(&conflicts, WorktreePlacement::Background, cx)
            .await
    }
}

impl Target {
    /// Read again, the menu's count being as old as its row. A stop that ended
    /// meanwhile is sent to no one and its row read again.
    async fn read_conflicts(&self, cx: &mut AsyncApp) -> Option<Conflicts> {
        match self.read_update_conflicts(cx).await {
            Ok(Some(UpdateConflicts { stop, paths })) if !paths.is_empty() => Some(Conflicts {
                method: stop.method,
                worktree_name: cx.update(|cx| self.name(stop.rebased_branch, cx)),
                paths,
            }),
            Ok(_) => {
                self.read_again(cx).await;
                None
            }
            Err(error) => {
                let words =
                    cx.update(|cx| self.failure_alert(BaseUpdateStep::Checking, &error, cx));
                self.alert(&words, cx);
                None
            }
        }
    }

    async fn read_update_conflicts(
        &self,
        cx: &mut AsyncApp,
    ) -> Result<Option<UpdateConflicts>, ClientError> {
        self.client(cx)?
            .read_update_conflicts(self.row.worktree.to_path_buf())
            .await
    }

    pub(super) fn tell_if_not_opened(&self, conflict_tab: ConflictTab, cx: &mut AsyncApp) {
        if let ConflictTab::NotOpened(words) = conflict_tab {
            self.alert(&words, cx);
        }
    }

    /// Always a new tab: an agent already there may be at something else.
    async fn open_conflict_tab(
        &self,
        conflicts: &Conflicts,
        placement: WorktreePlacement,
        cx: &mut AsyncApp,
    ) -> ConflictTab {
        let Some(agent) = cx.update(|cx| preferred_agent_of_project(&self.row.project, cx)) else {
            return ConflictTab::NotOpened(no_agent_chosen());
        };
        let (file_name, document) = (conflicts.file_name(), conflicts.document());
        let written = WrittenNote::write(&self.row.worktree, &agent, file_name, document, cx).await;
        let note = match written {
            Ok(note) => note,
            Err(words) => return ConflictTab::NotOpened(words),
        };
        let task = conflicts.prompt(&note.mention);
        let opened = cx.update(|cx| open_tab(&self.row.worktree, &agent, &task, placement, cx));
        if !matches!(opened, ConflictTab::Opened(_)) {
            note.discard();
        }
        opened
    }
}

fn open_tab(
    worktree: &WorktreeId,
    agent: &str,
    task: &str,
    placement: WorktreePlacement,
    cx: &mut App,
) -> ConflictTab {
    if let Some(not_ready) = not_ready_for_a_tab(worktree, cx) {
        return not_ready;
    }
    match placement {
        // In the same update as the tab opens, so no first tab opens beside it.
        WorktreePlacement::InView => {
            select_in_view(worktree, cx);
        }
        WorktreePlacement::Background => start_shells_of(worktree, cx),
    }
    match open_agent_tab(worktree, None, agent, Some(task), cx) {
        Some(tab) => ConflictTab::Opened(tab.focused_session_id),
        None => ConflictTab::NotWanted,
    }
}

fn not_ready_for_a_tab(worktree: &WorktreeId, cx: &mut App) -> Option<ConflictTab> {
    if has_stage(worktree, cx) {
        return Some(ConflictTab::NotWanted);
    }
    folder_refusal(worktree, cx).map(ConflictTab::NotOpened)
}

#[cfg(test)]
mod tests;
