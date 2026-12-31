//! The app's views and settings pages, by the words the command line names them with.

use multishell_core::shared::command_word::CommandWord;
use serde::{Deserialize, Serialize};
use strum::{IntoStaticStr, VariantArray};

/// What `ui show` opens and `ui hide` closes, by the word the command line
/// spells it with.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, IntoStaticStr, VariantArray,
)]
#[serde(rename_all = "kebab-case")]
#[strum(serialize_all = "kebab-case")]
pub enum ControlView {
    #[serde(rename = "board")]
    #[strum(serialize = "board")]
    AgentBoard,
    /// The board's Show all terminals, not only agents' and actions' panes.
    AllTerminals,
    ProjectSettings,
    Settings,
}

impl ControlView {
    pub const ALL: &[Self] = Self::VARIANTS;
}

impl CommandWord for ControlView {
    fn word(self) -> &'static str {
        self.into()
    }
}

/// A settings page or part `--page` turns to, by its command-line word.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, IntoStaticStr, VariantArray,
)]
#[strum(serialize_all = "kebab-case")]
#[serde(rename_all = "kebab-case")]
pub enum ControlSettingsPage {
    Actions,
    AgentHooks,
    /// A project's Agents page, and All Projects' first Agents part.
    Agents,
    AgentSettings,
    Appearance,
    General,
    HooksCreate,
    HooksDelete,
    HooksEnvironment,
    Integrations,
    Notifications,
    ShortcutsEdit,
    ShortcutsFile,
    ShortcutsTerminal,
    ShortcutsView,
    Terminal,
    /// A project's Worktrees page, and All Projects' first Worktrees part.
    Worktrees,
    WorktreesExisting,
    WorktreesNew,
}

impl ControlSettingsPage {
    pub const ALL: &[Self] = Self::VARIANTS;
}

impl CommandWord for ControlSettingsPage {
    fn word(self) -> &'static str {
        self.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_view_and_page_is_spelled_the_same_on_the_command_line_and_in_a_request() {
        for &view in ControlView::ALL {
            assert_eq!(serde_json::json!(view), view.word());
            assert_eq!(ControlView::from_word(view.word()), Some(view));
        }
        for &page in ControlSettingsPage::ALL {
            assert_eq!(serde_json::json!(page), page.word());
            assert_eq!(ControlSettingsPage::from_word(page.word()), Some(page));
        }
        assert_eq!(ControlView::AgentBoard.word(), "board");
        assert_eq!(ControlSettingsPage::HooksCreate.word(), "hooks-create");
    }
}
