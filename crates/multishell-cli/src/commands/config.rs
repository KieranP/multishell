//! `config`: settings read and changed as the Settings window changes them.

use multishell_daemon::control::{ControlRequest, ProjectControlId};

use crate::Environment;
use crate::arguments::project_id;
use crate::control::ask;
use crate::outcome::{Outcome, UsageError};

pub(super) fn run_config(arguments: &[String], environment: &Environment) -> Outcome {
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let request = match words.as_slice() {
        ["global", words @ ..] => global_request(words)?,
        ["project"] => return Err(UsageError::new("config project needs a PROJECT_ID").into()),
        ["project", id, words @ ..] => project_request(project_id(id)?, words)?,
        _ => return Err(UsageError::new("config needs global or project").into()),
    };
    ask(&request, environment)
}

fn project_request(
    project: ProjectControlId,
    words: &[&str],
) -> Result<ControlRequest, UsageError> {
    Ok(match *words {
        ["list"] => ControlRequest::ReadProjectSettings { project, key: None },
        ["get", key] => ControlRequest::ReadProjectSettings {
            project,
            key: Some(key.to_owned()),
        },
        ["set", key, value] => ControlRequest::WriteProjectSetting {
            project,
            key: key.to_owned(),
            value: value.to_owned(),
        },
        _ => {
            let needs = "config project needs: list, get KEY or set KEY VALUE";
            return Err(UsageError::new(needs));
        }
    })
}

fn global_request(words: &[&str]) -> Result<ControlRequest, UsageError> {
    Ok(match *words {
        ["list"] => ControlRequest::ReadGlobalSettings { key: None },
        ["get", key] => ControlRequest::ReadGlobalSettings {
            key: Some(key.to_owned()),
        },
        ["set", key, value] => ControlRequest::WriteGlobalSetting {
            key: key.to_owned(),
            value: value.to_owned(),
        },
        _ => {
            let needs = "config global needs: list, get KEY or set KEY VALUE";
            return Err(UsageError::new(needs));
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{usage_message, words};

    fn refusal(line: &[&str]) -> String {
        usage_message(run_config(&words(line), &Environment::new()))
    }

    #[test]
    fn a_misread_config_line_says_what_it_needs() {
        assert_eq!(refusal(&[]), "config needs global or project");
        assert_eq!(refusal(&["local"]), "config needs global or project");
        assert_eq!(refusal(&["project"]), "config project needs a PROJECT_ID");
        assert_eq!(
            refusal(&["project", "p-89abcdef", "get"]),
            "config project needs: list, get KEY or set KEY VALUE"
        );
        assert_eq!(
            refusal(&["global", "set", "themeID"]),
            "config global needs: list, get KEY or set KEY VALUE"
        );
        assert_eq!(
            refusal(&["global", "list", "extra"]),
            "config global needs: list, get KEY or set KEY VALUE"
        );
    }
}
