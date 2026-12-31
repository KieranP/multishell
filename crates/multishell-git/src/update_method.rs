//! The two ways to bring a base branch's commits into a worktree's, and the
//! commands for each.

use serde::{Deserialize, Serialize};
use strum::VariantArray;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, VariantArray)]
#[serde(rename_all = "snake_case")]
pub enum UpdateMethod {
    Merge,
    Rebase,
}

impl UpdateMethod {
    /// In the order a worktree's menu offers them.
    pub const ALL: &[Self] = Self::VARIANTS;

    pub fn subcommand(self) -> &'static str {
        match self {
            UpdateMethod::Merge => "merge",
            UpdateMethod::Rebase => "rebase",
        }
    }

    /// As a person would type it.
    pub fn command(self) -> String {
        format!("git {}", self.subcommand())
    }

    /// Finishes one stopped on conflicts.
    pub fn continue_command(self) -> String {
        format!("{} --continue", self.command())
    }

    /// The same for an agent: `--continue` opens the message's editor, which
    /// with no terminal waits for ever. `GIT_EDITOR` outranks `core.editor`.
    pub fn agent_continue_command(self) -> String {
        format!("env GIT_EDITOR=true {}", self.continue_command())
    }
}
