//! How a command's words split into positionals and options, and the ids and
//! paths among them.

use std::path::{Component, Path, PathBuf};

use multishell_daemon::control::{control_id, wire_uuid};
use uuid::Uuid;

use crate::command_options::CommandOptions;
use crate::usage_error::UsageError;

/// The words before the first option, then any after `--`, which ends the
/// options so a word may start with a dash; a lone `-` is a word, as in POSIX.
pub(crate) fn positionals(arguments: &[String]) -> (Vec<String>, Vec<String>) {
    let end = arguments.iter().position(|word| word == "--");
    let head = &arguments[..end.unwrap_or(arguments.len())];
    // A negative number is a word, a share or a count, as no option is named for one.
    let first_option = head
        .iter()
        .position(|word| word.starts_with('-') && word != "-" && word.parse::<f64>().is_err())
        .unwrap_or(head.len());
    let after_end = end.map_or(&[][..], |end| &arguments[end + 1..]);
    let mut words = head[..first_option].to_vec();
    words.extend_from_slice(after_end);
    (words, head[first_option..].to_vec())
}

/// What comes before `--` and the command after it, `None` where there is no `--`.
pub(crate) fn split_at_double_dash(arguments: &[String]) -> (&[String], Option<&[String]>) {
    match arguments.iter().position(|word| word == "--") {
        Some(marker) => (&arguments[..marker], Some(&arguments[marker + 1..])),
        None => (arguments, None),
    }
}

/// Relative to where this runs, as a shell user means it, with `.` and `..` resolved.
pub(crate) fn absolute_path(path: &str) -> PathBuf {
    let here = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
    standardized(&here.join(path))
}

fn standardized(path: &Path) -> PathBuf {
    let mut standard = PathBuf::from("/");
    for component in path.components() {
        match component {
            Component::ParentDir => {
                standard.pop();
            }
            Component::Normal(name) => standard.push(name),
            Component::RootDir | Component::CurDir | Component::Prefix(_) => {}
        }
    }
    standard
}

pub(crate) fn no_options(option_words: &[String], topic: &'static str) -> Result<(), UsageError> {
    CommandOptions::parse(option_words, &[], &[], topic).map(|_| ())
}

/// Whether `--force` is the one option given.
pub(crate) fn is_forced(option_words: &[String], topic: &'static str) -> Result<bool, UsageError> {
    Ok(CommandOptions::parse(option_words, &[], &["force"], topic)?.has("force"))
}

/// A tab's or pane's id, as `tabs list` prints them.
pub(crate) fn tab_or_pane_id(text: &str, topic: &'static str) -> Result<Uuid, UsageError> {
    wire_uuid::parse(text).ok_or_else(|| {
        UsageError::new(
            format!("not an id: {text}; `multishell tabs list` names them"),
            topic,
        )
    })
}

pub(crate) fn project_id(text: &str, topic: &'static str) -> Result<String, UsageError> {
    if !control_id::is_project(text) {
        return Err(UsageError::new(
            format!("not a project id: {text}; `multishell projects list` names them"),
            topic,
        ));
    }
    Ok(text.to_owned())
}

pub(crate) fn worktree_id(text: &str, topic: &'static str) -> Result<String, UsageError> {
    if !control_id::is_worktree(text) {
        return Err(UsageError::new(
            format!("not a worktree id: {text}; `multishell worktrees list` names them"),
            topic,
        ));
    }
    Ok(text.to_owned())
}

/// The command after `--` that a new tab runs, refused where it is empty or
/// `--agent` or `--prompt` asks for an agent as well.
pub(crate) fn command_to_run(
    command: Option<&[String]>,
    options: &CommandOptions,
    topic: &'static str,
) -> Result<Option<Vec<String>>, UsageError> {
    let Some(command) = command else {
        return Ok(None);
    };
    if command.is_empty() {
        return Err(UsageError::new("-- needs a command after it", topic));
    }
    if options.get("agent").is_some() || options.get("prompt").is_some() {
        return Err(UsageError::new(
            "give an agent or a command after --, not both",
            topic,
        ));
    }
    Ok(Some(command.to_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &[&str]) -> Vec<String> {
        line.iter().map(|word| (*word).to_owned()).collect()
    }

    #[test]
    fn words_stop_at_the_first_option_and_resume_after_the_double_dash() {
        let (positional, options) = positionals(&words(&["a", "b", "--pane", "x", "--", "-c"]));
        assert_eq!(positional, words(&["a", "b", "-c"]));
        assert_eq!(options, words(&["--pane", "x"]));
    }

    #[test]
    fn a_negative_number_and_a_lone_dash_are_words() {
        let (positional, options) = positionals(&words(&["1", "-1", "-", "--at", "0"]));
        assert_eq!(positional, words(&["1", "-1", "-"]));
        assert_eq!(options, words(&["--at", "0"]));
    }

    #[test]
    fn a_relative_path_is_taken_from_where_this_runs_and_tidied() {
        assert_eq!(standardized(Path::new("/a/./b/../c")), Path::new("/a/c"));
        assert!(absolute_path("shot.png").is_absolute());
        assert_eq!(absolute_path("/tmp/x/../y.png"), Path::new("/tmp/y.png"));
    }

    #[test]
    fn an_id_that_is_no_uuid_or_no_worktree_says_which_list_names_them() {
        let error = tab_or_pane_id("main", "tabs").unwrap_err();
        assert_eq!(
            error.message,
            "not an id: main; `multishell tabs list` names them"
        );
        let error = worktree_id("main", "tabs").unwrap_err();
        assert!(error.message.starts_with("not a worktree id: main"));
        assert_eq!(worktree_id("w-0123abcd", "tabs").unwrap(), "w-0123abcd");
    }
}
