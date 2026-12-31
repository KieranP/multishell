//! `projects`: listed, added, removed, moved, opened, closed, read
//! again and fetched.

use multishell_core::model::project::{HostName, typed_host_name, typed_path_on_host};
use multishell_core::shared::layout::ProjectPlacement;
use multishell_daemon::control::ControlRequest;

use super::PROJECTS;
use crate::Environment;
use crate::arguments::{absolute_path, is_forced, no_options, positionals, project_id};
use crate::command_options::CommandOptions;
use crate::control::{ask, ask_without_timeout};
use crate::outcome::{Outcome, UsageError};
use crate::usage::{misread_words, subcommand_of};

pub(super) fn run_projects(arguments: &[String], environment: &Environment) -> Outcome {
    let (subcommand, rest) = subcommand_of(PROJECTS, arguments)?;
    let (words, option_words) = positionals(rest);
    match (subcommand, words.as_slice()) {
        ("list", []) => {
            no_options(&option_words)?;
            ask(&ControlRequest::ListProjects {}, environment)
        }
        ("add", [] | [_]) => {
            let options = CommandOptions::parse(&option_words, &["host"], &[])?;
            let request = match options.get("host") {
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
            let request = ControlRequest::RemoveProject {
                force: is_forced(&option_words)?,
                project: project_id(id)?,
            };
            ask(&request, environment)
        }
        ("expand" | "collapse", [id]) => {
            no_options(&option_words)?;
            let request = ControlRequest::SetProjectExpanded {
                project: project_id(id)?,
                expanded: subcommand == "expand",
            };
            ask(&request, environment)
        }
        ("expand-hidden" | "collapse-hidden", [id]) => {
            no_options(&option_words)?;
            let request = ControlRequest::SetHiddenSectionExpanded {
                project: project_id(id)?,
                expanded: subcommand == "expand-hidden",
            };
            ask(&request, environment)
        }
        ("move", [id]) => ask(&project_move(id, &option_words)?, environment),
        ("refresh", [id]) => {
            no_options(&option_words)?;
            let request = ControlRequest::RefreshProject {
                project: project_id(id)?,
            };
            ask_without_timeout(&request, environment)
        }
        ("fetch", [id]) => {
            no_options(&option_words)?;
            let project = project_id(id)?;
            ask_without_timeout(&ControlRequest::FetchProject { project }, environment)
        }
        _ => Err(misread_words(PROJECTS, subcommand).into()),
    }
}

fn project_move(id: &str, option_words: &[String]) -> Result<ControlRequest, UsageError> {
    let options = CommandOptions::parse(option_words, &["before", "after"], &[])?;
    let (placement, anchor) = match (options.get("before"), options.get("after")) {
        (Some(anchor), None) => (ProjectPlacement::Above, anchor),
        (None, Some(anchor)) => (ProjectPlacement::Below, anchor),
        _ => {
            return Err(UsageError::new(
                "projects move needs one of --before PROJECT_ID or --after PROJECT_ID",
            ));
        }
    };
    Ok(ControlRequest::MoveProject {
        project: project_id(id)?,
        placement,
        anchor: project_id(anchor)?,
    })
}

/// The directory this runs in where no path is given.
fn project_path(given: Option<&str>) -> String {
    absolute_path(given.unwrap_or(".")).display().to_string()
}

fn path_on_host(given: Option<&str>) -> Result<String, UsageError> {
    given
        .and_then(typed_path_on_host)
        .ok_or_else(|| UsageError::new("a project on another host needs its absolute path"))
}

fn destination(host: &str) -> Result<HostName, UsageError> {
    typed_host_name(host).ok_or_else(|| UsageError::new(format!("not a host: {host}")))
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
