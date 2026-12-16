//! What the View menu's pane items and the panel's toggle do to the saved
//! choices. See Docs/design/files/panel.md.

use multishell_core::shared::files_panel::FilesPanelMode;

/// The page the panel draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum PanelPage {
    Files,
    Changes,
    Search,
    Review,
    PullRequest,
    CiRuns,
}

/// The services' pages something on the project's host can fill.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct OfferedPages {
    pub(super) pull_request: bool,
    pub(super) ci_runs: bool,
}

impl PanelPage {
    /// Files for a services' page not offered.
    pub(super) fn of(mode: FilesPanelMode, offered: OfferedPages) -> PanelPage {
        match mode {
            FilesPanelMode::Changes => PanelPage::Changes,
            FilesPanelMode::Search => PanelPage::Search,
            FilesPanelMode::Review => PanelPage::Review,
            FilesPanelMode::PullRequest if offered.pull_request => PanelPage::PullRequest,
            FilesPanelMode::CiRuns if offered.ci_runs => PanelPage::CiRuns,
            FilesPanelMode::Files | FilesPanelMode::CiRuns | FilesPanelMode::PullRequest => {
                PanelPage::Files
            }
        }
    }

    pub(crate) fn mode(self) -> FilesPanelMode {
        match self {
            PanelPage::Files => FilesPanelMode::Files,
            PanelPage::Changes => FilesPanelMode::Changes,
            PanelPage::Search => FilesPanelMode::Search,
            PanelPage::Review => FilesPanelMode::Review,
            PanelPage::PullRequest => FilesPanelMode::PullRequest,
            PanelPage::CiRuns => FilesPanelMode::CiRuns,
        }
    }

    /// Whether its rows are the worktree's files, read from git's listing.
    pub(crate) fn lists_files(self) -> bool {
        match self {
            PanelPage::Files | PanelPage::Changes => true,
            PanelPage::Search | PanelPage::Review | PanelPage::PullRequest | PanelPage::CiRuns => {
                false
            }
        }
    }

    /// Whether what it shows is read again as the worktree's files move.
    pub(crate) fn follows_files(self) -> bool {
        self.lists_files() || self == PanelPage::Search
    }
}

/// Whether the panel shows after a View menu pane item for `asked`, and its
/// page: one showing that page shuts, as does any with no worktree in view.
pub(crate) fn pane_toggled(
    shows: bool,
    shown: PanelPage,
    asked: PanelPage,
    has_worktree: bool,
) -> (bool, PanelPage) {
    if !has_worktree || (shows && shown == asked) {
        return (false, shown);
    }
    (true, asked)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pane_item_opens_the_shut_panel_on_its_page() {
        assert_eq!(
            pane_toggled(false, PanelPage::Files, PanelPage::Changes, true),
            (true, PanelPage::Changes)
        );
    }

    #[test]
    fn a_pane_item_turns_the_open_panel_to_its_page() {
        assert_eq!(
            pane_toggled(true, PanelPage::Files, PanelPage::Search, true),
            (true, PanelPage::Search)
        );
    }

    #[test]
    fn a_pane_item_shuts_the_panel_showing_its_page_and_keeps_the_page() {
        assert_eq!(
            pane_toggled(true, PanelPage::Files, PanelPage::Files, true),
            (false, PanelPage::Files)
        );
    }

    #[test]
    fn a_pane_item_with_no_worktree_in_view_shuts_the_panel() {
        assert_eq!(
            pane_toggled(false, PanelPage::Files, PanelPage::Changes, false),
            (false, PanelPage::Files)
        );
    }

    #[test]
    fn a_services_page_shows_files_where_its_own_tool_is_gone() {
        let shown = |pull_request, ci_runs| {
            let offered = OfferedPages {
                pull_request,
                ci_runs,
            };
            [FilesPanelMode::PullRequest, FilesPanelMode::CiRuns]
                .map(|mode| PanelPage::of(mode, offered))
        };

        assert_eq!(
            shown(true, false),
            [PanelPage::PullRequest, PanelPage::Files]
        );
        assert_eq!(shown(false, true), [PanelPage::Files, PanelPage::CiRuns]);
    }

    #[test]
    fn a_drawn_page_is_saved_as_the_mode_that_shows_it() {
        let offered = OfferedPages {
            pull_request: true,
            ci_runs: true,
        };
        for page in [
            PanelPage::Files,
            PanelPage::Changes,
            PanelPage::Search,
            PanelPage::Review,
            PanelPage::PullRequest,
            PanelPage::CiRuns,
        ] {
            assert_eq!(PanelPage::of(page.mode(), offered), page);
        }
    }
}
