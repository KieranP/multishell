//! An open terminal as the board, the sidebar and the quick switcher each list it.

use gpui::App;
use multishell_core::model::session::TerminalSession;
use multishell_core::model::tabs::{TabRef, TerminalTab};
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::shared::continuous_instant::ContinuousInstant;
use multishell_core::shared::id::PaneId;
use multishell_daemon::{SessionState, SessionSummary, WorkerSummary};

use super::keyboard_holder::active_pane;
use super::open_panes::OpenPanes;
use super::tab_area::TabArea;
use super::tab_title::pane_title;
use crate::agents::{agent_at_prompt, began_for};
use crate::workspace_state::saved_workspace;

pub(crate) struct ListedPane<'a> {
    pub(crate) id: PaneId,
    /// Which pane of a split tab it is.
    pub(crate) number: Option<usize>,
    /// How many panes its tab has.
    pub(crate) pane_count: usize,
    pub(crate) title: String,
    pub(crate) agent: Option<&'a str>,
    pub(crate) is_action: bool,
    pub(crate) state: Option<SessionState>,
    pub(crate) since: Option<ContinuousInstant>,
    /// Nothing before its shell has started.
    pub(crate) summary: Option<&'a SessionSummary>,
}

impl ListedPane<'_> {
    pub(crate) fn workers(&self) -> Vec<WorkerSummary> {
        self.summary
            .map(|summary| summary.detail.workers.clone())
            .unwrap_or_default()
    }
}

/// One pane as the sidebar's rows under the selected worktree show it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PaneRow {
    /// What the helper names the pane by.
    pub(crate) pane: PaneId,
    /// Which pane of a split tab it is.
    pub(crate) number: Option<usize>,
    /// How many panes its tab has.
    pub(crate) pane_count: usize,
    pub(crate) title: String,
    pub(crate) state: Option<SessionState>,
    pub(crate) is_focused: bool,
    pub(crate) agent: Option<String>,
    pub(crate) is_action: bool,
    /// When the state began, for the row's time in it.
    pub(crate) since: Option<ContinuousInstant>,
    pub(crate) workers: Vec<WorkerSummary>,
}

#[cfg(test)]
pub(crate) fn sample_pane_row(title: &str) -> PaneRow {
    PaneRow {
        pane: PaneId::new(),
        number: None,
        pane_count: 1,
        title: title.to_owned(),
        state: None,
        is_focused: false,
        agent: None,
        is_action: false,
        since: None,
        workers: Vec::new(),
    }
}

impl TabArea {
    /// Each pane in tab order, as the sidebar lists them under the worktree.
    pub(crate) fn pane_rows(&self, cx: &App) -> Vec<PaneRow> {
        let Some(workspace) = saved_workspace(cx) else {
            return Vec::new();
        };
        let active = active_pane(workspace, &self.worktree);
        let mut rows = Vec::new();
        let tabs = workspace.tabs_in_strip_order(&self.worktree);
        for tab in tabs.filter_map(TabRef::terminal) {
            rows.extend(
                listed_panes(tab, workspace, self.panes.read(cx), cx)
                    .into_iter()
                    .map(|pane| PaneRow {
                        pane: pane.id,
                        number: pane.number,
                        pane_count: pane.pane_count,
                        state: pane.state,
                        is_focused: active == Some(pane.id),
                        agent: pane.agent.map(str::to_owned),
                        is_action: pane.is_action,
                        since: pane.since,
                        workers: pane.workers(),
                        title: pane.title,
                    }),
            );
        }
        rows
    }
}

/// Each pane of `tab`, in reading order.
pub(crate) fn listed_panes<'a>(
    tab: &TerminalTab,
    workspace: &'a SavedWorkspace,
    panes: &'a OpenPanes,
    cx: &App,
) -> Vec<ListedPane<'a>> {
    let numbered = numbered_panes(tab);
    let pane_count = numbered.len();
    numbered
        .into_iter()
        .map(|(id, number)| {
            let session = workspace.session(id);
            let summary = panes.summary(id);
            ListedPane {
                id,
                number,
                pane_count,
                title: pane_title(tab, session, summary, cx),
                agent: agent_at_prompt(summary, session),
                is_action: session.is_some_and(TerminalSession::is_action),
                state: summary.and_then(|summary| summary.state),
                since: summary.and_then(|summary| began_for(id, summary.detail.age, cx)),
                summary,
            }
        })
        .collect()
}

/// Which pane of its tab a row is, counted from one; `None` for a tab's only pane.
fn pane_number(index: usize, pane_count: usize) -> Option<usize> {
    (pane_count > 1).then_some(index + 1)
}

/// A tab's panes in reading order, each with its number.
fn numbered_panes(tab: &TerminalTab) -> Vec<(PaneId, Option<usize>)> {
    let order = tab.root.session_ids_in_reading_order();
    let count = order.len();
    order
        .into_iter()
        .enumerate()
        .map(|(index, pane)| (pane, pane_number(index, count)))
        .collect()
}

#[cfg(test)]
mod tests {
    use multishell_core::model::tabs::GroupId;
    use multishell_core::model::worktree::WorktreeId;

    use super::*;
    use crate::tabs::navigation::tests::grid;

    #[test]
    fn a_grid_numbers_its_panes_along_the_top_row_before_the_lower_left() {
        let (tab, [top_left, bottom_left, right]) = grid();
        assert_eq!(
            numbered_panes(&tab),
            [
                (top_left, Some(1)),
                (right, Some(2)),
                (bottom_left, Some(3))
            ]
        );
        let only = PaneId::new();
        let single = TerminalTab::with_session(WorktreeId::new("/w"), GroupId::new(), only);
        assert_eq!(numbered_panes(&single), [(only, None)]);
    }

    #[test]
    fn only_a_split_tabs_panes_are_numbered() {
        assert_eq!(pane_number(0, 1), None);
        assert_eq!(pane_number(1, 3), Some(2));
    }
}
