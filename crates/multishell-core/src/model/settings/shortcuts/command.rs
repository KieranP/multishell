use super::key_combination::{KeyCombination, ShortcutKey, ShortcutModifiers};

/// A menu command whose keys the user may change unless it `is_fixed`. Its
/// `word` is the state file's key. Declared in the order the state file is
/// read in, which settles two overrides claiming the same keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ShortcutCommand {
    ChangesPane,
    CloseFind,
    ClosePane,
    CloseTab,
    Copy,
    Cut,
    FilesPane,
    FilterProjects,
    Find,
    FindNext,
    FindPrevious,
    FocusNextGroup,
    FocusNextPane,
    FocusPreviousGroup,
    FocusPreviousPane,
    MoveTabToNewGroup,
    NewAgentTab,
    NewProject,
    NewShellTab,
    NewTab,
    NewWorktree,
    NextTab,
    OpenInEditor,
    Paste,
    PreviousTab,
    QuickSwitcher,
    QuickSwitcherCommands,
    Redo,
    ReviewPane,
    SearchPane,
    SelectAll,
    SplitDown,
    SplitRight,
    ToggleAgentBoard,
    Undo,
}

impl ShortcutCommand {
    pub const ALL: [Self; 35] = {
        use ShortcutCommand::*;
        [
            ChangesPane,
            CloseFind,
            ClosePane,
            CloseTab,
            Copy,
            Cut,
            FilesPane,
            FilterProjects,
            Find,
            FindNext,
            FindPrevious,
            FocusNextGroup,
            FocusNextPane,
            FocusPreviousGroup,
            FocusPreviousPane,
            MoveTabToNewGroup,
            NewAgentTab,
            NewProject,
            NewShellTab,
            NewTab,
            NewWorktree,
            NextTab,
            OpenInEditor,
            Paste,
            PreviousTab,
            QuickSwitcher,
            QuickSwitcherCommands,
            Redo,
            ReviewPane,
            SearchPane,
            SelectAll,
            SplitDown,
            SplitRight,
            ToggleAgentBoard,
            Undo,
        ]
    };

    /// Every command but the fixed ones: the Shortcuts page's and the
    /// command line's.
    pub fn changeable() -> impl Iterator<Item = ShortcutCommand> {
        Self::ALL.into_iter().filter(|it| !it.is_fixed())
    }

    /// The state file's key, which never changes.
    pub fn word(self) -> &'static str {
        use ShortcutCommand::*;
        match self {
            ChangesPane => "changes-pane",
            CloseFind => "close-find",
            ClosePane => "close-pane",
            CloseTab => "close-tab",
            Copy => "copy",
            Cut => "cut",
            FilesPane => "files-pane",
            FilterProjects => "filter-projects",
            Find => "find",
            FindNext => "find-next",
            FindPrevious => "find-previous",
            FocusNextGroup => "focus-next-group",
            FocusNextPane => "focus-next-pane",
            FocusPreviousGroup => "focus-previous-group",
            FocusPreviousPane => "focus-previous-pane",
            MoveTabToNewGroup => "move-tab-to-new-group",
            NewAgentTab => "new-agent-tab",
            NewProject => "add-project",
            NewShellTab => "new-shell-tab",
            NewTab => "new-tab",
            NewWorktree => "new-worktree",
            NextTab => "next-tab",
            OpenInEditor => "open-in-editor",
            Paste => "paste",
            PreviousTab => "previous-tab",
            QuickSwitcher => "quick-switcher",
            QuickSwitcherCommands => "quick-switcher-commands",
            Redo => "redo",
            ReviewPane => "review-pane",
            SearchPane => "search-pane",
            SelectAll => "select-all",
            SplitDown => "split-down",
            SplitRight => "split-right",
            ToggleAgentBoard => "agents",
            Undo => "undo",
        }
    }

    pub fn from_word(word: &str) -> Option<ShortcutCommand> {
        Self::ALL.into_iter().find(|it| it.word() == word)
    }

    /// Cut, Copy, Paste and Select All. In a pane the same keys are the
    /// engine's own clipboard actions, which the surface keeps.
    pub fn surface_keeps_binding(self) -> bool {
        use ShortcutCommand::*;
        matches!(self, Cut | Copy | Paste | SelectAll)
    }

    /// The clipboard four, and Undo, Redo and Find, whose keys every Mac app
    /// shares; the owner's choice, Docs/design/shortcuts.md.
    pub fn is_fixed(self) -> bool {
        use ShortcutCommand::*;
        self.surface_keeps_binding() || matches!(self, Undo | Redo | Find)
    }

    pub fn default_combination(self) -> KeyCombination {
        use ShortcutCommand::*;
        const NONE: ShortcutModifiers = ShortcutModifiers::NONE;
        let command = KeyCombination::command;
        let shift = NONE.with_shift();
        let option = NONE.with_option();
        match self {
            NewTab => command('t', NONE),
            NewShellTab => command('t', shift),
            NewAgentTab => command('t', option),
            NewWorktree => command('n', NONE),
            NewProject => command('o', NONE),
            OpenInEditor => command('o', shift),
            ClosePane => command('w', NONE),
            CloseTab => command('w', shift),
            Undo => command('z', NONE),
            Redo => command('z', shift),
            Cut => command('x', NONE),
            Copy => command('c', NONE),
            Paste => command('v', NONE),
            SelectAll => command('a', NONE),
            // Ghostty binds ⌘F to a search bar an embedding never shows.
            Find => command('f', NONE),
            FindNext => command('g', NONE),
            FindPrevious => command('g', shift),
            CloseFind => command('f', option),
            // Not ⌘A, which is Select All in a pane and stays there.
            ToggleAgentBoard => command('a', shift),
            QuickSwitcher => command('p', NONE),
            QuickSwitcherCommands => command('p', shift),
            FilterProjects => command('p', option),
            // ⌘⇧F is Ghostty's end-search key, which would end a search under a bar of ours.
            FilesPane => command('f', shift),
            ChangesPane => command('c', shift),
            ReviewPane => command('r', shift),
            SearchPane => command('s', shift),
            SplitRight => command('d', NONE),
            SplitDown => command('d', shift),
            // Ghostty's own pane keys, and iTerm's.
            FocusNextPane => command(']', NONE),
            FocusPreviousPane => command('[', NONE),
            // Not ⌘⌥D, the system's Dock hiding, which a menu bar never sees.
            MoveTabToNewGroup => command('g', option),
            // ⌥ and an arrow is word movement in a terminal; ⌘ keeps both
            // steps out of a pane's way.
            FocusNextGroup => KeyCombination::with(ShortcutKey::RightArrow, option.with_command()),
            FocusPreviousGroup => {
                KeyCombination::with(ShortcutKey::LeftArrow, option.with_command())
            }
            NextTab => KeyCombination::with(ShortcutKey::Tab, ShortcutModifiers::CONTROL),
            PreviousTab => {
                KeyCombination::with(ShortcutKey::Tab, ShortcutModifiers::CONTROL.with_shift())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::super::reserved::ReservedShortcut;
    use super::*;

    #[test]
    fn no_two_commands_default_to_the_same_keys() {
        let defaults: HashSet<_> = ShortcutCommand::ALL
            .map(ShortcutCommand::default_combination)
            .into_iter()
            .collect();
        assert_eq!(defaults.len(), ShortcutCommand::ALL.len());
    }

    #[test]
    fn no_default_is_on_keys_the_system_keeps() {
        for command in ShortcutCommand::ALL {
            assert_eq!(
                ReservedShortcut::holding(command.default_combination()),
                None,
                "{command:?}"
            );
        }
    }

    #[test]
    fn the_edit_menus_universal_commands_are_fixed() {
        use ShortcutCommand::*;
        let fixed: HashSet<_> = ShortcutCommand::ALL
            .into_iter()
            .filter(|it| it.is_fixed())
            .collect();
        assert_eq!(
            fixed,
            HashSet::from([Undo, Redo, Find, Cut, Copy, Paste, SelectAll])
        );
        assert_eq!(
            ShortcutCommand::changeable().count(),
            ShortcutCommand::ALL.len() - 7
        );
    }

    #[test]
    fn only_the_clipboard_commands_keep_their_keys_in_a_pane() {
        use ShortcutCommand::*;
        let kept: HashSet<_> = ShortcutCommand::ALL
            .into_iter()
            .filter(|it| it.surface_keeps_binding())
            .collect();
        assert_eq!(kept, HashSet::from([Cut, Copy, Paste, SelectAll]));
    }

    #[test]
    fn every_command_has_a_word_of_its_own_that_reads_back() {
        let words: HashSet<_> = ShortcutCommand::ALL
            .map(ShortcutCommand::word)
            .into_iter()
            .collect();
        assert_eq!(words.len(), ShortcutCommand::ALL.len());
        for command in ShortcutCommand::ALL {
            assert_eq!(ShortcutCommand::from_word(command.word()), Some(command));
        }
        assert!(ShortcutCommand::ALL.is_sorted());
    }
}
