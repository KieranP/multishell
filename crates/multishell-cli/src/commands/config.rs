//! `config global set`: a setting changed as the Settings window changes it.

use multishell_daemon::control::ControlRequest;

use super::{CONFIG, not_in_this_build};
use crate::Environment;
use crate::control::ask;
use crate::usage_error::{Outcome, UsageError};

pub(super) fn run_config(arguments: &[String], environment: &Environment) -> Outcome {
    if let [scope, verb, key, value] = arguments
        && scope == "global"
        && verb == "set"
    {
        let request = ControlRequest::WriteGlobalSetting {
            key: key.clone(),
            value: value.clone(),
        };
        return ask(&request, environment);
    }
    match arguments {
        [scope, ..] if scope == "project" => Err(not_in_this_build("config project").into()),
        [scope, verb, ..] if scope == "global" && (verb == "get" || verb == "list") => {
            Err(not_in_this_build(&format!("{CONFIG} global {verb}")).into())
        }
        _ => Err(UsageError::new("config needs: global set KEY VALUE", CONFIG).into()),
    }
}
