//! What `gh --version` and `gh auth status` say, as one status.

use multishell_core::model::settings::ServiceIntegration;

use super::{ServiceTool, ServiceToolStatus, ToolAnswer, first_line};

pub(super) const TOOL: ServiceTool = ServiceTool {
    integration: ServiceIntegration::GitHub,
    version_arguments: &["--version"],
    login_arguments: &["auth", "status"],
    quiet: &[
        ("CLICOLOR_FORCE", "0"),
        ("GH_NO_UPDATE_NOTIFIER", "1"),
        ("GH_NO_EXTENSION_UPDATE_NOTIFIER", "1"),
        ("GH_PROMPT_DISABLED", "1"),
        ("GH_SPINNER_DISABLED", "1"),
        ("NO_COLOR", "1"),
    ],
    status,
};

const FAILURE_MARK: &str = "X ";
/// The first whose `gh api` takes `--allow-escape-sequences`, which a job's log needs.
const MINIMUM_VERSION: &str = "2.97.0";
const LOGGED_OUT_PHRASES: [&str; 3] = ["gh auth login", "not logged in", "authentication required"];

fn status(version_output: &str, login: &ToolAnswer) -> ServiceToolStatus {
    let mut words = version_output.split_whitespace();
    let (Some("gh"), Some("version"), Some(version)) = (words.next(), words.next(), words.next())
    else {
        return ServiceToolStatus::Unreadable {
            said: first_line(version_output),
        };
    };
    let said = login.everything_said();
    let account = account_in(&said);
    // One host's lapsed login fails the whole status, though the others work. A
    // login is asked first: an older gh still reads all but logs, none without one.
    if account.is_none() && !login.succeeded {
        let folded = said.to_lowercase();
        return match LOGGED_OUT_PHRASES.iter().any(|it| folded.contains(it)) {
            true => ServiceToolStatus::LoggedOut,
            false => ServiceToolStatus::Unreadable {
                said: failure_reason(&said),
            },
        };
    }
    if let (Some(installed), Some(minimum)) = (numbers_of(version), numbers_of(MINIMUM_VERSION))
        && installed < minimum
    {
        return ServiceToolStatus::TooOld {
            version: version.to_owned(),
            minimum: MINIMUM_VERSION.to_owned(),
        };
    }
    ServiceToolStatus::Ready {
        version: version.to_owned(),
        account,
    }
}

/// `2.97` as `[2, 97, 0]`; `None` for `DEV`, a build from source, whose age
/// cannot be told.
fn numbers_of(version: &str) -> Option<[u64; 3]> {
    let mut parts = version.split('.');
    let major = parts.next()?.parse().ok()?;
    let mut later = || {
        parts
            .next()
            .and_then(|it| it.parse().ok())
            .unwrap_or_default()
    };
    Some([major, later(), later()])
}

/// The line `gh` marks failed, without its mark; the first line is the host's
/// name when it reports per host.
fn failure_reason(said: &str) -> String {
    said.lines()
        .find_map(|line| line.trim_start().strip_prefix(FAILURE_MARK))
        .map_or_else(|| first_line(said), str::to_owned)
}

/// The first login named. Older `gh` writes it to its error stream and says
/// "as"; newer to its output and "account".
fn account_in(said: &str) -> Option<String> {
    said.lines().find_map(|line| {
        let words: Vec<&str> = line.split_whitespace().collect();
        let logged = words.iter().position(|it| *it == "Logged")?;
        match words.get(logged + 1..)? {
            ["in", "to", _host, "account" | "as", account, ..] => Some((*account).to_owned()),
            _ => None,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const VERSION: &str =
        "gh version 2.103.2 (2026-10-23)\nhttps://github.com/cli/cli/releases/tag/v2.103.2\n";
    const LOGGED_IN: &str =
        "github.com\n  \u{2713} Logged in to github.com account octocat (keyring)\n";
    const NO_LOGIN: &str =
        "You are not logged into any GitHub hosts. To log in, run: gh auth login\n";

    fn answer(output: &str, error: &str, succeeded: bool) -> ToolAnswer {
        ToolAnswer {
            output: output.to_owned(),
            error: error.to_owned(),
            succeeded,
        }
    }

    fn ready(version: &str, account: Option<&str>) -> ServiceToolStatus {
        ServiceToolStatus::Ready {
            version: version.to_owned(),
            account: account.map(str::to_owned),
        }
    }

    #[test]
    fn a_login_is_read_from_either_stream_in_either_wording() {
        assert_eq!(
            status(VERSION, &answer(LOGGED_IN, "", true)),
            ready("2.103.2", Some("octocat"))
        );
        let older = "github.com\n  Logged in to github.com as octocat (oauth_token)\n";
        assert_eq!(
            status(VERSION, &answer("", older, true)),
            ready("2.103.2", Some("octocat"))
        );
    }

    #[test]
    fn one_host_logged_out_among_several_leaves_the_logged_in_one_ready() {
        let lapsed = "ghe.corp\n  X Failed to log in to ghe.corp\n  - run: gh auth login\n";
        assert_eq!(
            status(VERSION, &answer(LOGGED_IN, lapsed, false)),
            ready("2.103.2", Some("octocat"))
        );
    }

    #[test]
    fn a_gh_before_the_first_this_build_can_use_is_too_old_unless_it_has_no_login() {
        let older = "gh version 2.96.1 (2026-07-20)\n";
        assert_eq!(
            status(older, &answer("", "", true)),
            ServiceToolStatus::TooOld {
                version: "2.96.1".to_owned(),
                minimum: "2.97.0".to_owned(),
            }
        );
        assert_eq!(
            status(older, &answer("", NO_LOGIN, false)),
            ServiceToolStatus::LoggedOut
        );
    }

    #[test]
    fn a_version_at_the_minimum_without_a_patch_or_with_no_number_is_not_too_old() {
        for version in ["2.97.0", "2.97", "DEV"] {
            assert_eq!(
                status(&format!("gh version {version}\n"), &answer("", "", true)),
                ready(version, None)
            );
        }
    }

    #[test]
    fn a_login_that_fails_for_another_reason_says_that_reason_not_the_host() {
        let timeout = "github.com\n  X Timeout trying to log in to github.com\n";
        assert_eq!(
            status(VERSION, &answer(timeout, "", false)),
            ServiceToolStatus::Unreadable {
                said: "Timeout trying to log in to github.com".to_owned()
            }
        );
    }

    #[test]
    fn a_version_line_of_another_shape_is_passed_on() {
        assert_eq!(
            status("hub version 2.14.2\n", &answer("", "", true)),
            ServiceToolStatus::Unreadable {
                said: "hub version 2.14.2".to_owned()
            }
        );
    }
}
