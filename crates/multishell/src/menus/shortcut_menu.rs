//! The menus whose commands Settings > Shortcuts lists.

use multishell_core::model::settings::ShortcutCommand;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShortcutMenu {
    File,
    Edit,
    View,
    Terminal,
}

impl ShortcutMenu {
    /// Its commands top to bottom, a divider between two groups.
    pub(crate) fn groups(self) -> &'static [&'static [ShortcutCommand]] {
        use ShortcutCommand::*;
        match self {
            ShortcutMenu::File => &[
                &[NewProject, NewWorktree],
                &[NewTab, NewShellTab, NewAgentTab],
                &[OpenInEditor],
                &[ClosePane, CloseTab],
            ],
            ShortcutMenu::Edit => &[
                &[Undo, Redo],
                &[Cut, Copy, Paste, SelectAll],
                &[Find, FindNext, FindPrevious, CloseFind],
            ],
            ShortcutMenu::View => &[
                &[ToggleAgentBoard],
                &[FilesPane, SearchPane, ChangesPane, ReviewPane],
                &[QuickSwitcher, QuickSwitcherCommands, FilterProjects],
            ],
            ShortcutMenu::Terminal => &[
                &[SplitRight, SplitDown],
                &[FocusNextPane, FocusPreviousPane],
                &[NextTab, PreviousTab],
                &[MoveTabToNewGroup, FocusNextGroup, FocusPreviousGroup],
            ],
        }
    }
}
