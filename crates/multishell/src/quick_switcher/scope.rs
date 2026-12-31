//! What the quick switcher lists, everything or one kind of thing.

use multishell_core::shared::command_word::CommandWord;
use multishell_core::shared::cycle_direction::{CycleDirection, neighbour};
use strum::{IntoStaticStr, VariantArray};

use crate::words::t;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, IntoStaticStr, VariantArray)]
#[strum(serialize_all = "kebab-case")]
pub(crate) enum SwitcherScope {
    All,
    Agents,
    Worktrees,
    Tabs,
    Files,
    Commands,
}

impl SwitcherScope {
    /// The order the scope bar draws and Tab steps through.
    pub(crate) const ALL: &[Self] = Self::VARIANTS;

    /// Tab and Shift+Tab, wrapping at either end.
    pub(super) fn stepped(self, direction: CycleDirection) -> SwitcherScope {
        neighbour(SwitcherScope::ALL, direction, |scope| *scope == self)
            .copied()
            .unwrap_or(self)
    }

    pub(super) fn title(self) -> String {
        match self {
            SwitcherScope::All => t!("switcher-scope-all"),
            SwitcherScope::Agents => t!("switcher-scope-agents"),
            SwitcherScope::Worktrees => t!("switcher-scope-worktrees"),
            SwitcherScope::Tabs => t!("switcher-scope-tabs"),
            SwitcherScope::Files => t!("switcher-scope-files"),
            SwitcherScope::Commands => t!("switcher-scope-commands"),
        }
    }

    /// What the empty field says it takes.
    pub(super) fn prompt(self) -> String {
        match self {
            SwitcherScope::All => t!("switcher-prompt-all"),
            SwitcherScope::Agents => t!("switcher-prompt-agents"),
            SwitcherScope::Worktrees => t!("switcher-prompt-worktrees"),
            SwitcherScope::Tabs => t!("switcher-prompt-tabs"),
            SwitcherScope::Files => t!("switcher-prompt-files"),
            SwitcherScope::Commands => t!("switcher-prompt-commands"),
        }
    }
}

impl CommandWord for SwitcherScope {
    /// As `ui switcher --scope` names it.
    fn word(self) -> &'static str {
        self.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_steps_through_the_scopes_and_wraps_at_either_end() {
        assert_eq!(
            SwitcherScope::All.stepped(CycleDirection::Next),
            SwitcherScope::Agents
        );
        assert_eq!(
            SwitcherScope::Commands.stepped(CycleDirection::Next),
            SwitcherScope::All
        );
        assert_eq!(
            SwitcherScope::All.stepped(CycleDirection::Previous),
            SwitcherScope::Commands
        );
    }

    #[test]
    fn a_scope_is_found_by_the_name_the_command_line_gives_it() {
        for &scope in SwitcherScope::ALL {
            assert_eq!(SwitcherScope::from_word(scope.word()), Some(scope));
        }
        assert_eq!(SwitcherScope::from_word("panes"), None);
    }
}
