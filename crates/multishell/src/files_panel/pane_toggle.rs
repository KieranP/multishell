//! What the View menu's pane items and the panel's toggle do to the saved
//! choices. See Docs/design/files/panel.md.

use multishell_core::shared::files_panel::FilesPanelMode;

/// The page the panel draws for a saved mode. Review and the services' pages
/// are not drawn yet, so their mode shows the Files page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PanelPage {
    Files,
    Changes,
    Search,
}

impl PanelPage {
    pub(crate) fn of(mode: FilesPanelMode) -> PanelPage {
        match mode {
            FilesPanelMode::Changes => PanelPage::Changes,
            FilesPanelMode::Search => PanelPage::Search,
            FilesPanelMode::Files
            | FilesPanelMode::Review
            | FilesPanelMode::CiRuns
            | FilesPanelMode::PullRequest => PanelPage::Files,
        }
    }

    pub(crate) fn mode(self) -> FilesPanelMode {
        match self {
            PanelPage::Files => FilesPanelMode::Files,
            PanelPage::Changes => FilesPanelMode::Changes,
            PanelPage::Search => FilesPanelMode::Search,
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
    fn a_page_not_drawn_yet_shows_the_files_page() {
        assert_eq!(PanelPage::of(FilesPanelMode::Review), PanelPage::Files);
        assert_eq!(
            PanelPage::of(FilesPanelMode::Changes).mode(),
            FilesPanelMode::Changes
        );
    }
}
