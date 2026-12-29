//! What `pr send` and `ci send` are both given.

use multishell_daemon::control::WorktreeControlId;
use uuid::Uuid;

use crate::Environment;
use crate::arguments::positionals;
use crate::command_options::CommandOptions;
use crate::outcome::Failure;
use crate::usage::{misread_words, subcommand_of};
use crate::worktree_option::worktree_option;

pub(super) struct SendOrder {
    pub(super) options: CommandOptions,
    pub(super) to: Option<Uuid>,
    pub(super) worktree: Option<WorktreeControlId>,
}

/// For a `command` whose one subcommand is `send`, with `flags` of its own.
pub(super) fn send_order(
    command: &str,
    flags: &[&'static str],
    arguments: &[String],
    environment: &Environment,
) -> Result<SendOrder, Failure> {
    let (subcommand, rest) = subcommand_of(command, arguments)?;
    let (words, option_words) = positionals(rest);
    if subcommand != "send" || !words.is_empty() {
        return Err(misread_words(command, subcommand).into());
    }
    let options = CommandOptions::parse(&option_words, &["worktree", "to"], flags)?;
    let to = options.tab_or_pane_id("to")?;
    let worktree = worktree_option(&options, to, environment)?;
    Ok(SendOrder {
        options,
        to,
        worktree,
    })
}
