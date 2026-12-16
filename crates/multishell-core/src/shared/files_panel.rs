//! What the Files panel shows, and the services' pages a command can turn
//! it to.

use serde::{Deserialize, Serialize};

/// One saved choice for every worktree; the written words are what earlier
/// builds wrote.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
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
    pub const ALL: [Self; 6] = [
        Self::Changes,
        Self::CiRuns,
        Self::Files,
        Self::PullRequest,
        Self::Review,
        Self::Search,
    ];

    /// Files and Changes list files; Review lists comments, Search matching
    /// lines, and the others are the services' pages.
    pub fn lists_files(self) -> bool {
        matches!(self, Self::Files | Self::Changes)
    }

    /// The word `config global set filesPanelMode` takes, as the Swift
    /// helper spelled it.
    pub fn command_name(self) -> &'static str {
        match self {
            Self::Changes => "git",
            Self::CiRuns => "ci",
            Self::Files => "files",
            Self::PullRequest => "pull-request",
            Self::Review => "review",
            Self::Search => "search",
        }
    }

    pub fn from_command_name(word: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|mode| mode.command_name() == word)
    }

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

/// A Files panel page a worktree row's glyph opens, by the word `ui show`
/// spells it with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ServicePage {
    #[serde(rename = "ci")]
    CiRuns,
    #[serde(rename = "pull-request")]
    PullRequest,
}

impl ServicePage {
    pub const ALL: [Self; 2] = [Self::CiRuns, Self::PullRequest];

    pub fn files_panel_mode(self) -> FilesPanelMode {
        match self {
            Self::CiRuns => FilesPanelMode::CiRuns,
            Self::PullRequest => FilesPanelMode::PullRequest,
        }
    }

    /// The word `ui show` names it by, its mode's own.
    pub fn command_name(self) -> &'static str {
        self.files_panel_mode().command_name()
    }

    pub fn from_command_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|it| it.command_name() == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_mode_is_named_on_the_command_line_as_the_swift_helper_named_it() {
        let names: Vec<&str> = FilesPanelMode::ALL
            .map(FilesPanelMode::command_name)
            .to_vec();
        assert_eq!(
            names,
            ["git", "ci", "files", "pull-request", "review", "search"]
        );
        for mode in FilesPanelMode::ALL {
            assert_eq!(
                FilesPanelMode::from_command_name(mode.command_name()),
                Some(mode)
            );
        }
        assert_eq!(FilesPanelMode::from_command_name("all"), None);
    }

    #[test]
    fn each_mode_is_saved_as_the_word_earlier_builds_wrote() {
        let words: Vec<String> = FilesPanelMode::ALL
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
        for page in ServicePage::ALL {
            assert_eq!(page.files_panel_mode().service_page(), Some(page));
        }
        assert_eq!(FilesPanelMode::Review.service_page(), None);
        assert!(FilesPanelMode::Changes.lists_files() && !FilesPanelMode::Search.lists_files());
    }
}
