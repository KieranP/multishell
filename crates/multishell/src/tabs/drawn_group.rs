//! What a group is drawn from: its tabs as their strip shows them, its share of the width, and
//! which tab is in front.

use multishell_core::model::tabs::{GroupId, TabId, TabRef, TerminalTab};
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::model::worktree::WorktreeId;

/// A tab as its strip draws it.
#[derive(Clone, PartialEq)]
pub(super) enum StripTab {
    Terminal(TerminalTab),
    File {
        id: TabId,
        title: String,
        path: String,
    },
    AllChanges {
        id: TabId,
    },
}

impl StripTab {
    pub(super) fn id(&self) -> TabId {
        match self {
            StripTab::Terminal(tab) => tab.id,
            StripTab::File { id, .. } | StripTab::AllChanges { id } => *id,
        }
    }
}

/// A group as one render draws it.
#[derive(Clone, PartialEq)]
pub(super) struct DrawnGroup {
    pub(super) id: GroupId,
    pub(super) weight: f64,
    pub(super) tabs: Vec<StripTab>,
    pub(super) shown: Option<TabId>,
    pub(super) is_focused: bool,
}

impl DrawnGroup {
    pub(super) fn tab_ids(&self) -> Vec<TabId> {
        self.tabs.iter().map(StripTab::id).collect()
    }

    pub(super) fn shown_tab(&self) -> Option<&StripTab> {
        self.tabs.iter().find(|tab| Some(tab.id()) == self.shown)
    }

    pub(super) fn shown_terminal_tab(&self) -> Option<&TerminalTab> {
        match self.shown_tab()? {
            StripTab::Terminal(tab) => Some(tab),
            StripTab::File { .. } | StripTab::AllChanges { .. } => None,
        }
    }
}

/// The worktree's groups in order, each with its tabs of every kind.
pub(super) fn drawn_groups(workspace: &SavedWorkspace, worktree: &WorktreeId) -> Vec<DrawnGroup> {
    let focused = workspace.focused_group(worktree).map(|group| group.id);
    workspace
        .groups_in(worktree)
        .map(|group| DrawnGroup {
            id: group.id,
            weight: group.weight,
            tabs: workspace
                .tabs_in_group(group.id)
                .into_iter()
                .map(|tab| match tab {
                    TabRef::Terminal(tab) => StripTab::Terminal(tab.clone()),
                    TabRef::File(tab) => StripTab::File {
                        id: tab.id,
                        title: workspace.file_tab_title(tab),
                        path: tab.path.clone(),
                    },
                    TabRef::AllChanges(tab) => StripTab::AllChanges { id: tab.id },
                })
                .collect(),
            shown: group.shown_tab_id,
            is_focused: focused == Some(group.id),
        })
        .collect()
}
