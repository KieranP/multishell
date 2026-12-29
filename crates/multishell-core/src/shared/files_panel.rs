//! What the Files panel shows, and the services' pages a command can turn
//! it to.

use serde::{Deserialize, Serialize};
use strum::VariantArray;

use super::command_word::CommandWord;

/// One saved choice for every worktree; the written words are what earlier
/// builds wrote.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, VariantArray,
)]
pub enum FilesPanelMode {
    #[serde(rename = "modified")]
    Changes,
    #[serde(rename = "ci")]
    CiRuns,
    #[default]
    #[serde(rename = "all")]
    Files,
    #[serde(rename = "pull-request")]
    PullRequest,
    #[serde(rename = "review")]
    Review,
    #[serde(rename = "search")]
    Search,
}

impl FilesPanelMode {
    /// The services' page this mode shows, `None` for one listing files or
    /// comments.
    pub fn service_page(self) -> Option<ServicePage> {
        match self {
            Self::CiRuns => Some(ServicePage::CiRuns),
            Self::PullRequest => Some(ServicePage::PullRequest),
            Self::Changes | Self::Files | Self::Review | Self::Search => None,
        }
    }
}

impl CommandWord for FilesPanelMode {
    /// The word `config global set filesPanelMode` takes.
    fn word(self) -> &'static str {
        match self {
            Self::Changes => "git",
            Self::CiRuns => "ci",
            Self::Files => "files",
            Self::PullRequest => "pull-request",
            Self::Review => "review",
            Self::Search => "search",
        }
    }
}

/// A Files panel page a worktree row's glyph opens, by the word `ui show`
/// spells it with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, VariantArray)]
pub enum ServicePage {
    #[serde(rename = "ci")]
    CiRuns,
    #[serde(rename = "pull-request")]
    PullRequest,
}

impl ServicePage {
    pub const ALL: &[Self] = Self::VARIANTS;

    pub fn files_panel_mode(self) -> FilesPanelMode {
        match self {
            Self::CiRuns => FilesPanelMode::CiRuns,
            Self::PullRequest => FilesPanelMode::PullRequest,
        }
    }
}

impl CommandWord for ServicePage {
    /// The word `ui show` names it by, its mode's own.
    fn word(self) -> &'static str {
        self.files_panel_mode().word()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_mode_has_a_word_of_its_own_on_the_command_line() {
        let names: Vec<&str> = FilesPanelMode::VARIANTS
            .iter()
            .copied()
            .map(FilesPanelMode::word)
            .collect();
        assert_eq!(
            names,
            ["git", "ci", "files", "pull-request", "review", "search"]
        );
        for &mode in FilesPanelMode::VARIANTS {
            assert_eq!(FilesPanelMode::from_word(mode.word()), Some(mode));
        }
        assert_eq!(FilesPanelMode::from_word("all"), None);
    }

    #[test]
    fn each_mode_is_saved_as_the_word_earlier_builds_wrote() {
        let words: Vec<String> = FilesPanelMode::VARIANTS
            .iter()
            .map(|it| serde_json::to_string(it).unwrap())
            .collect();
        assert_eq!(
            words,
            [
                r#""modified""#,
                r#""ci""#,
                r#""all""#,
                r#""pull-request""#,
                r#""review""#,
                r#""search""#
            ]
        );
        assert_eq!(FilesPanelMode::default(), FilesPanelMode::Files);
    }

    #[test]
    fn a_service_page_and_its_mode_lead_to_each_other() {
        for &page in ServicePage::ALL {
            assert_eq!(page.files_panel_mode().service_page(), Some(page));
        }
        assert_eq!(FilesPanelMode::Review.service_page(), None);
    }
}
