//! What `circleci version` and `circleci auth me` say, as one status.

use multishell_core::model::settings::ServiceIntegration;
use serde::Deserialize;

use super::{ServiceTool, ServiceToolStatus, ToolAnswer, first_line};

pub(super) const TOOL: ServiceTool = ServiceTool {
    integration: ServiceIntegration::CircleCi,
    version_arguments: &["version"],
    login_arguments: &["auth", "me"],
    quiet: &[
        ("NO_COLOR", "1"),
        ("CIRCLECI_CLI_SKIP_UPDATE_CHECK", "true"),
    ],
    status,
};

/// The run commands came with 1.0; the 0.1 CLI before it has none of them.
const FIRST_MAJOR_WITH_RUNS: u64 = 1;
const LOGGED_OUT_CODES: [&str; 3] = ["auth.", "unauthorized", "unauthenticated"];
/// Its logged-out wording has not been seen, so plain text is matched too.
const LOGGED_OUT_PHRASES: [&str; 3] = ["auth login", "not authenticated", "unauthorized"];

/// The error 1.11 prints as JSON.
#[derive(Deserialize)]
struct PrintedError {
    code: Option<String>,
    message: Option<String>,
}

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

/// `circleci 1.11.0 (cee106974671)`; the 0.1 CLI printed the bare number.
fn version_in(output: &str) -> Option<(String, u64)> {
    let version = output
        .split_whitespace()
        .find(|word| word.starts_with(|it: char| it.is_ascii_digit()))?;
    let major = version.split('.').next()?.parse().ok()?;
    Some((version.to_owned(), major))
}

fn login_failure(said: &str) -> ServiceToolStatus {
    let (is_logged_out, reason) = match serde_json::from_str::<PrintedError>(said.trim()) {
        Ok(error) => {
            let code = error.code.unwrap_or_default().to_lowercase();
            let is_logged_out = LOGGED_OUT_CODES.iter().any(|it| code.starts_with(it));
            (
                is_logged_out,
                error.message.unwrap_or_else(|| said.to_owned()),
            )
        }
        Err(_) => {
            let folded = said.to_lowercase();
            let is_logged_out = LOGGED_OUT_PHRASES.iter().any(|it| folded.contains(it));
            (is_logged_out, said.to_owned())
        }
    };
    match is_logged_out {
        true => ServiceToolStatus::LoggedOut,
        false => ServiceToolStatus::Unreadable {
            said: first_line(&reason),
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
