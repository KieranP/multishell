//! What `circleci version` and `circleci auth me` say, as one status.

use multishell_core::model::settings::ServiceIntegration;

use super::{ServiceTool, ServiceToolStatus};
use crate::services::circleci::{FIRST_MAJOR_WITH_RUNS, QUIET_VARIABLES, failure_in, version_in};
use crate::services::{ServiceReadFailure, ToolAnswer, first_line};

pub(super) const TOOL: ServiceTool = ServiceTool {
    integration: ServiceIntegration::CircleCi,
    version_arguments: &["version"],
    login_arguments: &["auth", "me"],
    quiet: QUIET_VARIABLES,
    status,
};

fn status(version_output: &str, login: &ToolAnswer) -> ServiceToolStatus {
    let Some((version, major)) = version_in(version_output) else {
        return ServiceToolStatus::Unreadable {
            said: first_line(version_output),
        };
    };
    if major < FIRST_MAJOR_WITH_RUNS {
        return ServiceToolStatus::TooOld {
            version,
            minimum: FIRST_MAJOR_WITH_RUNS.to_string(),
        };
    }
    if !login.succeeded {
        return login_failure(&login.everything_said());
    }
    ServiceToolStatus::Ready {
        version,
        account: None,
    }
}

fn login_failure(said: &str) -> ServiceToolStatus {
    match failure_in(said) {
        ServiceReadFailure::LoggedOut => ServiceToolStatus::LoggedOut,
        ServiceReadFailure::Said(said) => ServiceToolStatus::Unreadable { said },
        _ => ServiceToolStatus::Unreadable {
            said: first_line(said),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VERSION: &str = "circleci 1.11.0 (cee106974671)\n";

    fn failing(error: &str) -> ToolAnswer {
        ToolAnswer {
            error: error.to_owned(),
            ..ToolAnswer::default()
        }
    }

    #[test]
    fn a_logged_in_cli_is_ready_and_one_before_the_run_commands_too_old() {
        let logged_in = ToolAnswer {
            output: "{}".to_owned(),
            succeeded: true,
            ..ToolAnswer::default()
        };
        assert_eq!(
            status(VERSION, &logged_in),
            ServiceToolStatus::Ready {
                version: "1.11.0".to_owned(),
                account: None,
            }
        );
        assert_eq!(
            status("0.1.31425+7ba21d2\n", &logged_in),
            ServiceToolStatus::TooOld {
                version: "0.1.31425+7ba21d2".to_owned(),
                minimum: "1".to_owned(),
            }
        );
    }

    #[test]
    fn a_missing_login_is_read_from_plain_words_or_from_the_error_code() {
        for said in [
            "Error: not authenticated. Run circleci auth login.",
            r#"{"error":true,"code":"auth.required","message":"No token"}"#,
        ] {
            assert_eq!(
                status(VERSION, &failing(said)),
                ServiceToolStatus::LoggedOut
            );
        }
    }

    #[test]
    fn another_failure_is_passed_on_in_the_clis_own_words() {
        let error = r#"{"error":true,"code":"server.error","message":"Service unavailable"}"#;
        assert_eq!(
            status(VERSION, &failing(error)),
            ServiceToolStatus::Unreadable {
                said: "Service unavailable".to_owned()
            }
        );
    }
}
