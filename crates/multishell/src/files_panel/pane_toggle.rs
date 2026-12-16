//! What the View menu's pane items and the panel's toggle do to the saved
//! choices. See Docs/design/files/panel.md.

use multishell_core::shared::files_panel::FilesPanelMode;

/// The page the panel draws. The CI page is not drawn yet, so its mode shows
/// the Files page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum PanelPage {
    Files,
    Changes,
    Search,
    Review,
    PullRequest,
}

impl PanelPage {
    /// Files for the pull request page where nothing can fill it.
    pub(super) fn of(mode: FilesPanelMode, offers_pull_requests: bool) -> PanelPage {
        match mode {
            FilesPanelMode::Changes => PanelPage::Changes,
            FilesPanelMode::Search => PanelPage::Search,
            FilesPanelMode::Review => PanelPage::Review,
            FilesPanelMode::PullRequest if offers_pull_requests => PanelPage::PullRequest,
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
        }
    }

    /// Whether its rows are the worktree's files, read from git's listing.
    pub(crate) fn lists_files(self) -> bool {
        match self {
            PanelPage::Files | PanelPage::Changes => true,
            PanelPage::Search | PanelPage::Review | PanelPage::PullRequest => false,
        }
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
    fn the_pull_request_page_shows_files_where_its_hosts_tool_is_gone() {
        let shown = |offers| PanelPage::of(FilesPanelMode::PullRequest, offers);

        assert_eq!(shown(true), PanelPage::PullRequest);
        assert_eq!(shown(false), PanelPage::Files);
        assert_eq!(
            PanelPage::of(FilesPanelMode::CiRuns, true),
            PanelPage::Files
        );
    }

    #[test]
    fn a_drawn_page_is_saved_as_the_mode_that_shows_it() {
        for page in [
            PanelPage::Files,
            PanelPage::Changes,
            PanelPage::Search,
            PanelPage::Review,
            PanelPage::PullRequest,
        ] {
            assert_eq!(PanelPage::of(page.mode(), true), page);
        }
    }
}
