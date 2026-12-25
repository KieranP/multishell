//! What the app asks of a checkout.

use std::path::PathBuf;

use multishell_git::GitRemote;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepositoryQuestion {
    #[serde(with = "multishell_core::shared::wire_path")]
    pub folder: PathBuf,
    /// Whose checkouts may hold CircleCI's file, a bare repository having none
    /// of its own.
    #[serde(with = "multishell_core::shared::wire_path::list")]
    pub worktrees: Vec<PathBuf>,
    pub github: WantsGitHub,
}

/// Whether GitHub's candidates are wanted, as ssh may be asked for them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WantsGitHub {
    No,
    Yes,
    /// These were refused.
    UnlessRemotesAre(Vec<GitRemote>),
}
