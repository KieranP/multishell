//! `projects`: listed, added, removed, moved, opened, closed and read again.

use multishell_core::shared::layout::ProjectPlacement;
use multishell_daemon::control::ControlRequest;

use super::{PROJECTS, not_in_this_build};
use crate::Environment;
use crate::arguments::{absolute_path, no_options, positionals, project_id};
use crate::command_options::CommandOptions;
use crate::control::{ask, ask_without_timeout};
use crate::usage_error::{Outcome, UsageError};

const HOST_OPTION: &str = "host";

/// The Swift helper's other `projects` subcommand.
const LATER_SUBCOMMANDS: [&str; 1] = ["fetch"];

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
            let options = CommandOptions::parse(&option_words, &[HOST_OPTION], &[], PROJECTS)?;
            let request = match options.get(HOST_OPTION) {
                None => ControlRequest::AddProject {
                    path: project_path(words.first().map(String::as_str)),
                    host: None,
                },
                Some(host) => ControlRequest::AddProject {
                    path: path_on_host(words.first().map(String::as_str))?,
                    host: Some(destination(host)?),
                },
            };
            ask_without_timeout(&request, environment)
        }
        ("remove", [id]) => {
            let options = CommandOptions::parse(&option_words, &[], &["force"], PROJECTS)?;
            let request = ControlRequest::RemoveProject {
                id: project_id(id, PROJECTS)?,
                force: options.has("force"),
            };
            ask(&request, environment)
        }
        ("expand" | "collapse", [id]) => {
            no_options(&option_words, PROJECTS)?;
            let request = ControlRequest::SetProjectExpanded {
                id: project_id(id, PROJECTS)?,
                expanded: subcommand == "expand",
            };
            ask(&request, environment)
        }
        ("expand-hidden" | "collapse-hidden", [id]) => {
            no_options(&option_words, PROJECTS)?;
            let request = ControlRequest::SetHiddenSectionExpanded {
                id: project_id(id, PROJECTS)?,
                expanded: subcommand == "expand-hidden",
            };
            ask(&request, environment)
        }
        ("move", [id]) => ask(&project_move(id, &option_words)?, environment),
        ("refresh", [id]) => {
            no_options(&option_words, PROJECTS)?;
            let request = ControlRequest::RefreshProject {
                id: project_id(id, PROJECTS)?,
            };
            ask_without_timeout(&request, environment)
        }
        (later, [_]) if LATER_SUBCOMMANDS.contains(&later) => {
            Err(not_in_this_build(&format!("{PROJECTS} {later}")).into())
        }
        _ => Err(needs_a_subcommand().into()),
    }
}

fn project_move(id: &str, option_words: &[String]) -> Result<ControlRequest, UsageError> {
    let options = CommandOptions::parse(option_words, &["before", "after"], &[], PROJECTS)?;
    let (placement, anchor) = match (options.get("before"), options.get("after")) {
        (Some(anchor), None) => (ProjectPlacement::Above, anchor),
        (None, Some(anchor)) => (ProjectPlacement::Below, anchor),
        _ => {
            return Err(UsageError::new(
                "projects move needs one of --before PROJECT_ID or --after PROJECT_ID",
                PROJECTS,
            ));
        }
    };
    Ok(ControlRequest::MoveProject {
        id: project_id(id, PROJECTS)?,
        placement,
        anchor: project_id(anchor, PROJECTS)?,
    })
}

/// The directory this runs in where no path is given.
fn project_path(given: Option<&str>) -> String {
    absolute_path(given.unwrap_or(".")).display().to_string()
}

/// Nothing here says where a relative path on another host starts.
fn path_on_host(given: Option<&str>) -> Result<String, UsageError> {
    match given {
        Some(path) if path.starts_with('/') => Ok(path.to_owned()),
        _ => Err(UsageError::new(
            "a project on another host needs its absolute path",
            PROJECTS,
        )),
    }
}

/// ssh would read a name starting with a dash as an option.
fn destination(host: &str) -> Result<String, UsageError> {
    if host.is_empty() || host.starts_with('-') {
        return Err(UsageError::new(format!("not a host: {host}"), PROJECTS));
    }
    Ok(host.to_owned())
}

fn needs_a_subcommand() -> UsageError {
    UsageError::new(
        "projects needs: list, add [PATH], remove, expand, collapse, expand-hidden, \
         collapse-hidden, move, refresh or fetch",
        PROJECTS,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usage_error::Failure;

    #[test]
    fn a_misread_projects_line_lists_every_subcommand_the_swift_helper_did() {
        let Err(Failure::Usage(error)) = run_projects(&[], &Environment::new()) else {
            panic!("no usage error");
        };
        assert_eq!(
            error.message,
            "projects needs: list, add [PATH], remove, expand, collapse, expand-hidden, \
             collapse-hidden, move, refresh or fetch"
        );
    }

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
