//! Pick-one settings saved by their written word. A word is in users' state
//! files or committed `.multishell.json`, so add variants but never respell one.

use serde::{Deserialize, Serialize};

/// What the sidebar's and the board's git badge counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GitStatusIndicator {
    /// Everything the working tree holds, a new file's whole contents with
    /// it. The default: what people work in most of the time is unstaged, so
    /// a badge counting the index alone would read zero through most of a change.
    #[default]
    StagedAndUnstaged,
    /// Only what `git diff --cached` shows.
    StagedOnly,
}

impl GitStatusIndicator {
    pub const ALL: [Self; 2] = [Self::StagedAndUnstaged, Self::StagedOnly];
}

/// How every diff the app reads matches old lines to new, passed so a user's
/// own `diff.algorithm` cannot move them. The words are git's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiffAlgorithm {
    /// git's own default is Myers, so a plain `git diff` can count the same
    /// edit differently.
    #[default]
    Histogram,
    Minimal,
    Myers,
    Patience,
}

impl DiffAlgorithm {
    pub const ALL: [Self; 4] = [Self::Histogram, Self::Minimal, Self::Myers, Self::Patience];

    /// The word git takes after `--diff-algorithm=`.
    pub fn git_name(self) -> &'static str {
        match self {
            Self::Histogram => "histogram",
            Self::Minimal => "minimal",
            Self::Myers => "myers",
            Self::Patience => "patience",
        }
    }
}

/// What the Changes list and every file and All changes tab count a change
/// from: `HEAD`, or where the branch left its base.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChangeScope {
    Branch,
    #[default]
    Modified,
}

/// How a file or All changes tab draws changed lines: inline, or the
/// committed side beside the file on disk.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileTabLayout {
    Split,
    #[default]
    Unified,
}

/// How a Markdown or SVG tab draws its file: as text with its changes, or
/// as GitHub draws it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileTabRendering {
    Rendered,
    #[default]
    Source,
}

/// The order a project's worktree rows are listed in, `ALL` being the
/// pickers' order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WorktreeSortOrder {
    /// By the name the row shows. The default, being the only order that
    /// reads the same on every machine: a copied directory has lost its
    /// creation date.
    #[default]
    Alphabetical,
    CreatedNewestFirst,
    CreatedOldestFirst,
    /// By the last commit on the branch, which is what "worked on recently"
    /// means. A detached or bare worktree has no branch to date.
    CommittedNewestFirst,
    CommittedOldestFirst,
}

impl WorktreeSortOrder {
    pub const ALL: [Self; 5] = [
        Self::Alphabetical,
        Self::CreatedNewestFirst,
        Self::CreatedOldestFirst,
        Self::CommittedNewestFirst,
        Self::CommittedOldestFirst,
    ];
}

/// A service read through its own command-line tool; see
/// Docs/design/services/reads.md.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ServiceIntegration {
    #[serde(rename = "circleci")]
    CircleCi,
    #[serde(rename = "github")]
    GitHub,
}

impl ServiceIntegration {
    /// The order a project's disabled list is kept in.
    pub const ALL: [Self; 2] = [Self::CircleCi, Self::GitHub];

    /// The tool every read goes through, looked up on the login shell's PATH.
    pub fn executable_name(self) -> &'static str {
        match self {
            Self::CircleCi => "circleci",
            Self::GitHub => "gh",
        }
    }
}

#[cfg(test)]
mod tests {
    use serde::de::DeserializeOwned;

    use super::*;

    fn words<T: Serialize>(values: &[T]) -> Vec<String> {
        values
            .iter()
            .map(|it| {
                serde_json::to_value(it)
                    .unwrap()
                    .as_str()
                    .unwrap()
                    .to_owned()
            })
            .collect()
    }

    fn reads_back<T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug>(values: &[T]) {
        for value in values {
            let read: T = serde_json::from_value(serde_json::to_value(value).unwrap()).unwrap();
            assert_eq!(&read, value);
        }
    }

    #[test]
    fn the_default_sort_order_is_alphabetical() {
        assert_eq!(
            WorktreeSortOrder::default(),
            WorktreeSortOrder::Alphabetical
        );
    }

    #[test]
    fn the_written_words_are_the_file_format() {
        assert_eq!(
            words(&WorktreeSortOrder::ALL),
            [
                "alphabetical",
                "createdNewestFirst",
                "createdOldestFirst",
                "committedNewestFirst",
                "committedOldestFirst",
            ]
        );
        assert_eq!(
            words(&GitStatusIndicator::ALL),
            ["stagedAndUnstaged", "stagedOnly"]
        );
        assert_eq!(
            words(&DiffAlgorithm::ALL),
            DiffAlgorithm::ALL.map(DiffAlgorithm::git_name)
        );
        assert_eq!(
            words(&[ChangeScope::Branch, ChangeScope::Modified]),
            ["branch", "modified"]
        );
        assert_eq!(
            words(&[FileTabLayout::Split, FileTabLayout::Unified]),
            ["split", "unified"]
        );
        assert_eq!(
            words(&[FileTabRendering::Rendered, FileTabRendering::Source]),
            ["rendered", "source"]
        );
        assert_eq!(words(&ServiceIntegration::ALL), ["circleci", "github"]);
        reads_back(&WorktreeSortOrder::ALL);
        reads_back(&GitStatusIndicator::ALL);
        reads_back(&DiffAlgorithm::ALL);
        reads_back(&ServiceIntegration::ALL);
    }

    #[test]
    fn each_default_is_the_one_a_new_state_file_starts_with() {
        assert_eq!(
            GitStatusIndicator::default(),
            GitStatusIndicator::StagedAndUnstaged
        );
        assert_eq!(DiffAlgorithm::default(), DiffAlgorithm::Histogram);
        assert_eq!(ChangeScope::default(), ChangeScope::Modified);
        assert_eq!(FileTabLayout::default(), FileTabLayout::Unified);
        assert_eq!(FileTabRendering::default(), FileTabRendering::Source);
    }

    #[test]
    fn each_integration_reads_through_its_own_tool() {
        assert_eq!(ServiceIntegration::GitHub.executable_name(), "gh");
        assert_eq!(ServiceIntegration::CircleCi.executable_name(), "circleci");
    }
}
