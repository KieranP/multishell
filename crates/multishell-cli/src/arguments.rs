//! How a command's words split into positionals and options, and the ids and
//! paths among them.

use std::path::PathBuf;

use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_core::shared::layout::all_weights_usable;
use multishell_core::shared::path_id::path_as_id;
use multishell_daemon::control::{
    FindBarAction, PaneProgramOrder, ProjectControlId, WorktreeControlId, control_id, wire_uuid,
};
use uuid::Uuid;

use crate::command_options::CommandOptions;
use crate::outcome::UsageError;

/// The words before the first option, then any after `--`, which ends the
/// options so a word may start with a dash; a lone `-` is a word, as in POSIX.
pub(crate) fn positionals(arguments: &[String]) -> (Vec<String>, Vec<String>) {
    let (head, after_end) = split_at_double_dash(arguments);
    // A negative number is a word, a share or a count, as no option is named for one.
    let first_option = head
        .iter()
        .position(|word| word.starts_with('-') && word != "-" && word.parse::<f64>().is_err())
        .unwrap_or(head.len());
    let (words, options) = head.split_at(first_option);
    let mut words = words.to_vec();
    words.extend_from_slice(after_end.unwrap_or_default());
    (words, options.to_vec())
}

/// What comes before `--` and the command after it, `None` where there is no `--`.
pub(crate) fn split_at_double_dash(arguments: &[String]) -> (&[String], Option<&[String]>) {
    let mut parts = arguments.splitn(2, |word| word == "--");
    (parts.next().unwrap_or_default(), parts.next())
}

/// Relative to where this runs, as a shell user means it, with `.` and `..` resolved.
pub(crate) fn absolute_path(path: &str) -> PathBuf {
    let here = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
    path_as_id(&here.join(path))
}

pub(crate) fn no_options(option_words: &[String]) -> Result<(), UsageError> {
    CommandOptions::parse(option_words, &[], &[]).map(|_| ())
}

/// For a `command` of one word alone.
pub(crate) fn no_arguments(command: &str, arguments: &[String]) -> Result<(), UsageError> {
    if arguments.is_empty() {
        return Ok(());
    }
    Err(UsageError::new(format!("{command} takes no arguments")))
}

/// Whether `--force` is the one option given.
pub(crate) fn is_forced(option_words: &[String]) -> Result<bool, UsageError> {
    Ok(CommandOptions::parse(option_words, &[], &["force"])?.has("force"))
}

/// `--next` or `--previous`, as an arrow is one or the other; `None` for
/// neither. Both is a usage error naming `command`.
pub(crate) fn direction(
    options: &CommandOptions,
    command: &str,
) -> Result<Option<CycleDirection>, UsageError> {
    match (options.has("next"), options.has("previous")) {
        (true, true) => Err(UsageError::new(format!(
            "{command} takes --next or --previous, not both"
        ))),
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
) -> Result<FindBarAction, UsageError> {
    let options = CommandOptions::parse(option_words, &[], &["next", "previous", "close"])?;
    let step = direction(&options, command)?.map(|direction| match direction {
        CycleDirection::Next => FindBarAction::Next {},
        CycleDirection::Previous => FindBarAction::Previous {},
    });
    let close = options.has("close").then_some(FindBarAction::Close {});
    let open = text.map(|text| FindBarAction::Open { text: text.clone() });
    let asked: Vec<FindBarAction> = [step, close, open].into_iter().flatten().collect();
    let [action] = <[FindBarAction; 1]>::try_from(asked).map_err(|_| {
        UsageError::new(format!(
            "{command} needs TEXT or one of --next, --previous, --close"
        ))
    })?;
    if matches!(&action, FindBarAction::Open { text } if text.is_empty()) {
        return Err(UsageError::new(format!("{command} needs TEXT to find")));
    }
    Ok(action)
}

/// A tab's or pane's id, as `tabs list` prints them.
pub(crate) fn tab_or_pane_id(text: &str) -> Result<Uuid, UsageError> {
    wire_uuid::parse(text).ok_or_else(|| {
        UsageError::new(format!(
            "not an id: {text}; `multishell tabs list` names them"
        ))
    })
}

/// A rename's NAME; none, or an empty one, hands the name back.
pub(crate) fn given_name(word: Option<&String>) -> Option<String> {
    word.filter(|name| !name.is_empty()).cloned()
}

pub(crate) fn project_id(text: &str) -> Result<ProjectControlId, UsageError> {
    if !control_id::is_project(text) {
        return Err(UsageError::new(format!(
            "not a project id: {text}; `multishell projects list` names them"
        )));
    }
    Ok(text.into())
}

pub(crate) fn worktree_id(text: &str) -> Result<WorktreeControlId, UsageError> {
    if !control_id::is_worktree(text) {
        return Err(UsageError::new(format!(
            "not a worktree id: {text}; `multishell worktrees list` names them"
        )));
    }
    Ok(text.into())
}

/// The command after `--` that a new pane runs, or the agent `--agent` and `--prompt`
/// ask for; both, or an empty command, are refused.
pub(crate) fn pane_program(
    command: Option<&[String]>,
    options: &CommandOptions,
) -> Result<PaneProgramOrder, UsageError> {
    let program = PaneProgramOrder {
        agent_id: options.get("agent").map(str::to_owned),
        task: options.get("prompt").map(str::to_owned),
        command: command.map(<[String]>::to_vec),
    };
    match &program.command {
        Some(command) if command.is_empty() => Err(UsageError::new("-- needs a command after it")),
        Some(_) if program.agent_id.is_some() || program.task.is_some() => Err(UsageError::new(
            "give an agent or a command after --, not both",
        )),
        _ => Ok(program),
    }
}

/// Each a number a split can lay out: above zero, and not so large.
pub(crate) fn shares(words: &[String]) -> Result<Vec<f64>, UsageError> {
    let shares = words
        .iter()
        .map(|word| {
            word.parse::<f64>()
                .map_err(|_| UsageError::new(format!("a share is a number above zero, not {word}")))
        })
        .collect::<Result<Vec<f64>, UsageError>>()?;
    if !all_weights_usable(&shares) {
        return Err(UsageError::new(
            "shares are numbers above zero, and not so large",
        ));
    }
    Ok(shares)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::test_support::words;

    #[test]
    fn shares_are_numbers_above_zero() {
        assert_eq!(shares(&words(&["2", "1.5"])).unwrap(), [2.0, 1.5]);
        assert!(shares(&words(&["2", "x"])).is_err());
        assert!(shares(&words(&["2", "0"])).is_err());
        assert!(shares(&words(&["inf", "1"])).is_err());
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
        assert!(absolute_path("shot.png").is_absolute());
        assert_eq!(absolute_path("/tmp/./x/../y.png"), Path::new("/tmp/y.png"));
        assert_eq!(absolute_path("/../a/"), Path::new("/a"));
    }

    #[test]
    fn an_id_that_is_no_uuid_or_no_worktree_says_which_list_names_them() {
        let error = tab_or_pane_id("main").unwrap_err();
        assert_eq!(
            error.message,
            "not an id: main; `multishell tabs list` names them"
        );
        let error = worktree_id("main").unwrap_err();
        assert!(error.message.starts_with("not a worktree id: main"));
        assert_eq!(worktree_id("w-0123abcd").unwrap(), "w-0123abcd".into());
    }
}
