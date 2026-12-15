//! How a command's words split into positionals and options, and the ids and
//! paths among them.

use std::path::{Component, Path, PathBuf};

use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_daemon::control::{FindBarAction, all_weights_usable, control_id, wire_uuid};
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

/// `--next` or `--previous`, as an arrow is one or the other; `None` for
/// neither. Both is a usage error naming `command`.
pub(crate) fn direction(
    options: &CommandOptions,
    command: &str,
    topic: &'static str,
) -> Result<Option<CycleDirection>, UsageError> {
    match (options.has("next"), options.has("previous")) {
        (true, true) => Err(UsageError::new(
            format!("{command} takes --next or --previous, not both"),
            topic,
        )),
        (true, false) => Ok(Some(CycleDirection::Next)),
        (false, true) => Ok(Some(CycleDirection::Previous)),
        (false, false) => Ok(None),
    }
}

/// TEXT opens a bar on it; one of `--next`, `--previous` and `--close` acts
/// on the bar up. `command` names the command in the error.
pub(crate) fn find_action(
    text: Option<&String>,
    option_words: &[String],
    command: &str,
    topic: &'static str,
) -> Result<FindBarAction, UsageError> {
    let options = CommandOptions::parse(option_words, &[], &["next", "previous", "close"], topic)?;
    let step = direction(&options, command, topic)?.map(|direction| match direction {
        CycleDirection::Next => FindBarAction::Next {},
        CycleDirection::Previous => FindBarAction::Previous {},
    });
    let close = options.has("close").then_some(FindBarAction::Close {});
    let open = text.map(|text| FindBarAction::Open { text: text.clone() });
    let asked: Vec<FindBarAction> = [step, close, open].into_iter().flatten().collect();
    let [action] = <[FindBarAction; 1]>::try_from(asked).map_err(|_| {
        UsageError::new(
            format!("{command} needs TEXT or one of --next, --previous, --close"),
            topic,
        )
    })?;
    if matches!(&action, FindBarAction::Open { text } if text.is_empty()) {
        return Err(UsageError::new(
            format!("{command} needs TEXT to find"),
            topic,
        ));
    }
    Ok(action)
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

/// A rename's second word; none, or an empty one, hands the name back.
pub(crate) fn given_name(words: &[String]) -> Option<String> {
    words.get(1).filter(|name| !name.is_empty()).cloned()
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

/// Each a number a split can lay out: above zero, and not so large.
pub(crate) fn shares(words: &[String], topic: &'static str) -> Result<Vec<f64>, UsageError> {
    let shares = words
        .iter()
        .map(|word| {
            word.parse::<f64>().map_err(|_| {
                UsageError::new(format!("a share is a number above zero, not {word}"), topic)
            })
        })
        .collect::<Result<Vec<f64>, UsageError>>()?;
    if !all_weights_usable(&shares) {
        return Err(UsageError::new(
            "shares are numbers above zero, and not so large",
            topic,
        ));
    }
    Ok(shares)
}

/// `1,0`: each split's child, from the root down, as `tabs show` nests them.
pub(crate) fn split_path(text: &str, topic: &'static str) -> Result<Vec<usize>, UsageError> {
    text.split(',')
        .map(|step| {
            step.parse::<usize>().map_err(|_| {
                UsageError::new(
                    format!("--at takes child indices such as 1,0, not {text}"),
                    topic,
                )
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shares_are_numbers_above_zero() {
        assert_eq!(shares(&words(&["2", "1.5"]), "tabs").unwrap(), [2.0, 1.5]);
        assert!(shares(&words(&["2", "x"]), "tabs").is_err());
        assert!(shares(&words(&["2", "0"]), "tabs").is_err());
        assert!(shares(&words(&["inf", "1"]), "tabs").is_err());
    }

    #[test]
    fn a_split_path_is_child_indices_split_by_commas() {
        assert_eq!(split_path("1,0", "tabs").unwrap(), [1, 0]);
        assert!(split_path("1,", "tabs").is_err());
        assert!(split_path("-1", "tabs").is_err());
    }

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
