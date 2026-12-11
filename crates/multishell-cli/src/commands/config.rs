//! `config global set`: a setting changed as the Settings window changes it.

use multishell_daemon::control::ControlRequest;

use super::{CONFIG, not_in_this_build};
use crate::Environment;
use crate::control::ask;
use crate::usage_error::{Outcome, UsageError};

pub(super) fn run_config(arguments: &[String], environment: &Environment) -> Outcome {
    match arguments.split_first() {
        Some((scope, words)) if scope == "global" => run_global(words, environment),
        Some((scope, _)) if scope == "project" => Err(not_in_this_build("config project").into()),
        _ => Err(UsageError::new("config needs global or project", CONFIG).into()),
    }
}

fn run_global(words: &[String], environment: &Environment) -> Outcome {
    match words {
        [verb, key, value] if verb == "set" => {
            let request = ControlRequest::WriteGlobalSetting {
                key: key.clone(),
                value: value.clone(),
            };
            ask(&request, environment)
        }
        [verb] if verb == "list" => Err(not_in_this_build("config global list").into()),
        [verb, _] if verb == "get" => Err(not_in_this_build("config global get").into()),
        _ => Err(UsageError::new(
            "config global needs: list, get KEY or set KEY VALUE",
            CONFIG,
        )
        .into()),
    }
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
