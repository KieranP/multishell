//! `projects list` and `projects add`.

use multishell_daemon::control::ControlRequest;

use super::{PROJECTS, not_in_this_build};
use crate::Environment;
use crate::arguments::{absolute_path, no_options, positionals};
use crate::control::{ask, ask_without_timeout};
use crate::usage_error::{Outcome, UsageError};

/// The Swift helper's other `projects` subcommands.
const LATER_SUBCOMMANDS: [&str; 8] = [
    "collapse",
    "collapse-hidden",
    "expand",
    "expand-hidden",
    "fetch",
    "move",
    "refresh",
    "remove",
];

pub(super) fn run_projects(arguments: &[String], environment: &Environment) -> Outcome {
    let Some((subcommand, rest)) = arguments.split_first() else {
        return Err(needs_a_subcommand().into());
    };
    let (words, option_words) = positionals(rest);
    match (subcommand.as_str(), words.as_slice()) {
        ("list", []) => {
            no_options(&option_words, PROJECTS)?;
            ask(&ControlRequest::ListProjects {}, environment)
        }
        ("add", [] | [_]) => {
            no_options(&option_words, PROJECTS)?;
            let request = ControlRequest::AddProject {
                path: project_path(words.first().map(String::as_str)),
            };
            ask_without_timeout(&request, environment)
        }
        (later, [_]) if LATER_SUBCOMMANDS.contains(&later) => {
            Err(not_in_this_build(&format!("{PROJECTS} {later}")).into())
        }
        _ => Err(needs_a_subcommand().into()),
    }
}

/// The directory this runs in where no path is given.
fn project_path(given: Option<&str>) -> String {
    absolute_path(given.unwrap_or(".")).display().to_string()
}

fn needs_a_subcommand() -> UsageError {
    UsageError::new("projects needs: list or add [PATH]", PROJECTS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_path_is_made_absolute_from_where_the_helper_runs() {
        let here = std::env::current_dir().unwrap();
        assert_eq!(project_path(None), here.display().to_string());
        assert_eq!(project_path(Some("/code/x/../widgets")), "/code/widgets");
        assert_eq!(
            project_path(Some("sub")),
            here.join("sub").display().to_string()
        );
    }
}
