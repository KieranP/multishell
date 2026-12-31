//! Which of a checkout's candidates `gh` would take, decided where `gh` runs
//! as only it knows its logins. See docs/develop/services.md.

use std::path::Path;

use multishell_daemon::{GITHUB_HOST, GitHubCandidate, GitHubRepository};

use crate::readings::ServiceReadFailure;
use crate::tool_runner::InstalledTool;

/// Set where `gh` runs, it takes a remote on no other host.
const GITHUB_HOST_VARIABLE: &str = "GH_HOST";

/// `gh` is run only where a host is not GitHub's own.
pub(crate) async fn chosen_repository(
    in_order: &[GitHubCandidate],
    gh: &InstalledTool,
    runs_in: &Path,
) -> Result<GitHubRepository, ServiceReadFailure> {
    if in_order.is_empty() {
        return Err(ServiceReadFailure::NotHosted);
    }
    if let Some(only) = own_host(gh) {
        let is_there = |it: &&GitHubCandidate| it.repository.host.eq_ignore_ascii_case(only);
        return preferred(in_order.iter().filter(is_there)).ok_or_else(|| {
            ServiceReadFailure::Said(format!(
                "none of the git remotes configured for this repository correspond to the \
                 {GITHUB_HOST_VARIABLE} environment variable"
            ))
        });
    }
    if in_order.iter().all(|it| it.repository.host == GITHUB_HOST) {
        return preferred(in_order.iter()).ok_or(ServiceReadFailure::NotHosted);
    }
    let mut hosts: Vec<&str> = Vec::new();
    for candidate in in_order {
        if !hosts.contains(&candidate.repository.host.as_str()) {
            hosts.push(&candidate.repository.host);
        }
    }
    let mut signed_in = Vec::new();
    for host in hosts {
        if is_signed_in_to(host, gh, runs_in).await? {
            signed_in.push(host);
        }
    }
    let is_signed_in = |it: &&GitHubCandidate| signed_in.contains(&it.repository.host.as_str());
    // `gh` takes a remote on this host whether signed in to it or not.
    let is_on_github = |it: &&GitHubCandidate| it.repository.host == GITHUB_HOST;
    preferred(in_order.iter().filter(is_signed_in))
        .or_else(|| preferred(in_order.iter().filter(is_on_github)))
        .ok_or(ServiceReadFailure::NotHosted)
}

/// The set default, else the first.
fn preferred<'a>(
    candidates: impl Iterator<Item = &'a GitHubCandidate> + Clone,
) -> Option<GitHubRepository> {
    candidates
        .clone()
        .find(|it| it.is_set_default)
        .or_else(|| candidates.clone().next())
        .map(|it| it.repository.clone())
}

fn own_host(gh: &InstalledTool) -> Option<&str> {
    let set = gh.environment()?.variables.get(GITHUB_HOST_VARIABLE)?;
    Some(set.as_str()).filter(|it| !it.is_empty())
}

/// By the account `gh` keeps for `host`: `gh auth status` would go to the
/// network, and `gh auth token` print the login itself.
async fn is_signed_in_to(
    host: &str,
    gh: &InstalledTool,
    runs_in: &Path,
) -> Result<bool, ServiceReadFailure> {
    let asked = ["config", "get", "user", "--host", host];
    match gh.read(&asked, runs_in).await {
        Ok(account) => Ok(!account.trim_ascii().is_empty()),
        Err(failure @ (ServiceReadFailure::TimedOut | ServiceReadFailure::NotRun)) => Err(failure),
        Err(_) => Ok(false),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::Arc;

    use multishell_daemon::{LoginEnvironment, RemoteRepository};
    use multishell_test_support::scratch::{scratch_dir, set_mode, write_script};
    use tempfile::TempDir;

    use super::*;
    use crate::installed_tools::ToolSource;
    use crate::test_support::tool_calls;

    /// Signed in to the hosts that have a file of their name beside it.
    const GH: &str = r#"
here=${0%/*}
echo "$*" >> "$here/calls"
[ "$1 $2 $3 $4" = "config get user --host" ] || exit 9
if [ -e "$here/$5" ]; then echo octocat; exit 0; fi
echo 'could not find key "user"' >&2
exit 1
"#;

    struct Gh(TempDir);

    impl Gh {
        fn signed_in_to(hosts: &[&str]) -> Gh {
            let bin = scratch_dir("repository-choice");
            write_script(GH, &bin.path().join("gh")).unwrap();
            for host in hosts {
                std::fs::write(bin.path().join(host), "").unwrap();
            }
            Gh(bin)
        }

        async fn choose(
            &self,
            candidates: &[GitHubCandidate],
            own_host: Option<&str>,
        ) -> Result<String, ServiceReadFailure> {
            let path = ("PATH".to_owned(), self.0.path().display().to_string());
            let own_host = own_host.map(|it| ("GH_HOST".to_owned(), it.to_owned()));
            let environment = LoginEnvironment {
                shell: PathBuf::from("/bin/sh"),
                variables: HashMap::from_iter([path].into_iter().chain(own_host)),
                fallback_reason: None,
            };
            let source = ToolSource::LoginShell(Arc::new(environment));
            let gh = source.tools().await.unwrap().gh().unwrap();
            chosen_repository(candidates, &gh, self.0.path())
                .await
                .map(|it| format!("{}/{}", it.host, it.repository.owner))
        }

        fn calls(&self) -> usize {
            tool_calls(self.0.path()).lines().count()
        }
    }

    /// Each as `host/owner`, a set default starred.
    fn candidates(named: &[&str]) -> Vec<GitHubCandidate> {
        let candidate = |it: &&str| {
            let (host, owner) = it.trim_end_matches('*').split_once('/').unwrap();
            GitHubCandidate {
                repository: GitHubRepository {
                    host: host.to_owned(),
                    repository: RemoteRepository {
                        owner: owner.to_owned(),
                        name: "app".to_owned(),
                    },
                },
                is_set_default: it.ends_with('*'),
            }
        };
        named.iter().map(candidate).collect()
    }

    fn chosen(it: &str) -> Result<String, ServiceReadFailure> {
        Ok(it.to_owned())
    }

    #[tokio::test]
    async fn on_github_alone_the_set_default_or_the_first_is_taken_without_running_gh() {
        let gh = Gh::signed_in_to(&[]);
        let plain = candidates(&["github.com/acme", "github.com/me"]);
        let set = candidates(&["github.com/acme", "github.com/me*"]);

        assert_eq!(gh.choose(&plain, None).await, chosen("github.com/acme"));
        assert_eq!(gh.choose(&set, None).await, chosen("github.com/me"));
        assert_eq!(gh.calls(), 0);
    }

    #[tokio::test]
    async fn a_host_gh_is_not_signed_in_to_is_passed_over_even_where_it_is_the_set_default() {
        let remotes = candidates(&["gitlab.com/acme*", "ghe.corp/me", "github.com/me"]);

        let both = Gh::signed_in_to(&["ghe.corp", "github.com"]);
        assert_eq!(both.choose(&remotes, None).await, chosen("ghe.corp/me"));
        let neither = Gh::signed_in_to(&[]);
        assert_eq!(
            neither.choose(&remotes, None).await,
            chosen("github.com/me")
        );
    }

    #[tokio::test]
    async fn an_enterprise_host_signed_in_to_comes_before_a_github_that_is_not() {
        let remotes = candidates(&["github.com/me", "ghe.corp/me"]);

        let enterprise = Gh::signed_in_to(&["ghe.corp"]);
        assert_eq!(
            enterprise.choose(&remotes, None).await,
            chosen("ghe.corp/me")
        );
        let both = Gh::signed_in_to(&["ghe.corp", "github.com"]);
        assert_eq!(both.choose(&remotes, None).await, chosen("github.com/me"));
    }

    #[tokio::test]
    async fn remotes_on_no_host_gh_knows_are_not_hosted() {
        let gh = Gh::signed_in_to(&["github.com"]);
        let not_hosted = Err(ServiceReadFailure::NotHosted);

        let elsewhere = candidates(&["gitlab.com/acme", "gitlab.com/me"]);
        assert_eq!(gh.choose(&elsewhere, None).await, not_hosted);
        assert_eq!(gh.calls(), 1);
        assert_eq!(gh.choose(&candidates(&[]), None).await, not_hosted);
    }

    #[tokio::test]
    async fn the_host_ghs_own_environment_names_is_the_only_one_taken_and_none_on_it_is_said() {
        let gh = Gh::signed_in_to(&["github.com"]);
        let remotes = candidates(&["github.com/me", "ghe.corp/me"]);

        assert_eq!(
            gh.choose(&remotes, Some("GHE.corp")).await,
            chosen("ghe.corp/me")
        );
        let refused = gh.choose(&remotes, Some("other.corp")).await;
        assert!(
            matches!(&refused, Err(ServiceReadFailure::Said(said)) if said.contains("GH_HOST")),
            "{refused:?}"
        );
        assert_eq!(gh.calls(), 0);
    }

    #[tokio::test]
    async fn a_blank_host_in_ghs_own_environment_names_none() {
        let gh = Gh::signed_in_to(&[]);
        let remotes = candidates(&["github.com/me"]);

        assert_eq!(gh.choose(&remotes, Some("")).await, chosen("github.com/me"));
    }

    #[tokio::test]
    async fn a_gh_that_cannot_be_run_is_no_verdict_on_the_host() {
        let gh = Gh::signed_in_to(&["ghe.corp"]);
        let program = gh.0.path().join("gh");
        std::fs::remove_file(&program).unwrap();
        std::fs::write(&program, "#!/nowhere/interpreter\n").unwrap();
        set_mode(&program, 0o755);

        assert_eq!(
            gh.choose(&candidates(&["ghe.corp/me"]), None).await,
            Err(ServiceReadFailure::NotRun)
        );
    }
}
