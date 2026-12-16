//! `config`: settings read and changed as the Settings window changes them.

use multishell_daemon::control::ControlRequest;

use super::CONFIG;
use crate::Environment;
use crate::arguments::project_id;
use crate::control::ask;
use crate::usage_error::{Outcome, UsageError};

pub(super) fn run_config(arguments: &[String], environment: &Environment) -> Outcome {
    match arguments.split_first() {
        Some((scope, words)) if scope == "global" => run_global(words, environment),
        Some((scope, words)) if scope == "project" => run_project(words, environment),
        _ => Err(UsageError::new("config needs global or project", CONFIG).into()),
    }
}

fn run_project(words: &[String], environment: &Environment) -> Outcome {
    let Some((id, words)) = words.split_first() else {
        return Err(UsageError::new("config project needs a PROJECT_ID", CONFIG).into());
    };
    let project = project_id(id, CONFIG)?;
    let request = match words {
        [verb] if verb == "list" => ControlRequest::ReadProjectSettings { project, key: None },
        [verb, key] if verb == "get" => ControlRequest::ReadProjectSettings {
            project,
            key: Some(key.clone()),
        },
        [verb, key, value] if verb == "set" => ControlRequest::WriteProjectSetting {
            project,
            key: key.clone(),
            value: value.clone(),
        },
        _ => {
            return Err(UsageError::new(
                "config project needs: list, get KEY or set KEY VALUE",
                CONFIG,
            )
            .into());
        }
    };
    ask(&request, environment)
}

fn run_global(words: &[String], environment: &Environment) -> Outcome {
    let request = match words {
        [verb] if verb == "list" => ControlRequest::ReadGlobalSettings { key: None },
        [verb, key] if verb == "get" => ControlRequest::ReadGlobalSettings {
            key: Some(key.clone()),
        },
        [verb, key, value] if verb == "set" => ControlRequest::WriteGlobalSetting {
            key: key.clone(),
            value: value.clone(),
        },
        _ => {
            return Err(UsageError::new(
                "config global needs: list, get KEY or set KEY VALUE",
                CONFIG,
            )
            .into());
        }
    };
    ask(&request, environment)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usage_error::Failure;

    fn refusal(words: &[&str]) -> String {
        let arguments: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
        match run_config(&arguments, &Environment::new()) {
            Err(Failure::Usage(error)) => error.message,
            _ => panic!("no usage error for {words:?}"),
        }
    }

    #[test]
    fn a_misread_config_line_is_worded_as_the_swift_helper_worded_it() {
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
