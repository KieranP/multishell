//! The repositories `gh` could mean in a checkout, in the order it prefers
//! them. Which of their hosts it is signed in to is not known here.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::path::Path;

use multishell_git::{GitRemote, RemoteSettings};
use serde::{Deserialize, Serialize};

use super::remote_repository::{RemoteRepository, RemoteUrl};
use super::ssh_aliases::SshAliases;
use crate::login_environment::LoginEnvironment;

/// GitHub's own, where an Enterprise repository names its company's.
pub const GITHUB_HOST: &str = "github.com";
/// The value `gh repo set-default` writes for a remote's own repository.
const RESOLVED_TO_ITSELF: &str = "base";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitHubRepository {
    /// In lower case.
    pub host: String,
    pub repository: RemoteRepository,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitHubCandidate {
    pub repository: GitHubRepository,
    /// Whether `gh repo set-default` chose it.
    pub is_set_default: bool,
}

/// Asks ssh of each remote it reaches, as every run of `gh` there would.
pub(super) async fn candidates_of(
    remotes: &[GitRemote],
    settings: &HashMap<String, RemoteSettings>,
    environment: &LoginEnvironment,
    folder: &Path,
) -> Vec<GitHubCandidate> {
    let mut aliases = SshAliases::new(environment, folder);
    let mut by_name = Vec::new();
    for remote in remotes {
        let Some(own) = repository_of(remote, &mut aliases).await else {
            continue;
        };
        let resolved = settings.get(&remote.name);
        let resolved = resolved.and_then(|it| it.gh_resolved.as_deref());
        by_name.push((remote.name.as_str(), candidate(own, resolved)));
    }
    by_name.sort_by_key(|(name, _)| Reverse(preference(name)));
    by_name.into_iter().map(|(_, it)| it).collect()
}

/// By its fetch URL, or its push URL where that names none.
async fn repository_of(
    remote: &GitRemote,
    aliases: &mut SshAliases<'_>,
) -> Option<GitHubRepository> {
    for url in [Some(&remote.url), remote.push_url.as_ref()] {
        let named = url.and_then(|it| Some((RemoteUrl::parse(it)?, it)));
        let Some((parsed, url)) = named.filter(|(parsed, _)| !parsed.host.is_empty()) else {
            continue;
        };
        let repository = RemoteRepository::from_remote_url(url);
        // GitHub nests no repository deeper than its owner.
        let Some(repository) = repository.filter(|it| !it.owner.contains('/')) else {
            continue;
        };
        let host = match parsed.is_over_ssh {
            true => aliases.host_of(parsed.host).await,
            false => parsed.host.to_owned(),
        };
        let host = host.strip_prefix("www.").unwrap_or(&host).to_lowercase();
        return Some(GitHubRepository { host, repository });
    }
    None
}

/// Another repository it was resolved to is on the remote's host all the same.
fn candidate(own: GitHubRepository, resolved: Option<&str>) -> GitHubCandidate {
    let other = resolved
        .filter(|it| *it != RESOLVED_TO_ITSELF)
        .and_then(owner_and_name_ending);
    let is_set_default = resolved == Some(RESOLVED_TO_ITSELF) || other.is_some();
    GitHubCandidate {
        repository: GitHubRepository {
            repository: other.unwrap_or(own.repository),
            host: own.host,
        },
        is_set_default,
    }
}

/// `owner/name`, a host before it allowed.
fn owner_and_name_ending(text: &str) -> Option<RemoteRepository> {
    let (before_name, _) = text.rsplit_once('/')?;
    let owner_at = before_name.rfind('/').map_or(0, |it| it + 1);
    RemoteRepository::from_owner_and_name(&text[owner_at..])
}

fn preference(remote_name: &str) -> usize {
    ["origin", "github", "upstream"]
        .iter()
        .position(|it| remote_name.eq_ignore_ascii_case(it))
        .map_or(0, |it| it + 1)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use multishell_test_support::scratch::{scratch_dir, write_script};

    use super::*;

    const SSH: &str = r#"case "$2" in work) echo 'hostname GHE.corp' ;; esac"#;

    fn remote(name: &str, url: &str) -> GitRemote {
        GitRemote {
            name: name.to_owned(),
            url: url.to_owned(),
            push_url: None,
        }
    }

    fn resolved(remote: &str, to: &str) -> HashMap<String, RemoteSettings> {
        let settings = RemoteSettings {
            gh_resolved: Some(to.to_owned()),
            ..RemoteSettings::default()
        };
        HashMap::from([(remote.to_owned(), settings)])
    }

    async fn candidates(
        remotes: &[GitRemote],
        settings: &HashMap<String, RemoteSettings>,
    ) -> Vec<GitHubCandidate> {
        let bin = scratch_dir("github-candidates");
        write_script(SSH, &bin.path().join("ssh")).unwrap();
        let path = bin.path().display().to_string();
        let environment = LoginEnvironment {
            shell: PathBuf::from("/bin/sh"),
            variables: HashMap::from([("PATH".to_owned(), path)]),
            fallback_reason: None,
        };
        candidates_of(remotes, settings, &environment, bin.path()).await
    }

    /// Each as `host/owner/name`, a set default starred.
    fn named(candidates: &[GitHubCandidate]) -> Vec<String> {
        let name = |it: &GitHubCandidate| {
            let GitHubRepository { host, repository } = &it.repository;
            let star = if it.is_set_default { "*" } else { "" };
            format!("{host}/{}/{}{star}", repository.owner, repository.name)
        };
        candidates.iter().map(name).collect()
    }

    #[tokio::test]
    async fn remotes_come_upstream_first_then_github_then_origin_then_the_rest_as_listed() {
        let remotes = [
            remote("zed", "https://github.com/z/app"),
            remote("alice", "https://github.com/alice/app"),
            remote("Origin", "https://www.GitHub.com/me/app.git"),
            remote("github", "https://github.com/mirror/app"),
            remote("upstream", "https://github.com/acme/app"),
        ];

        assert_eq!(
            named(&candidates(&remotes, &HashMap::new()).await),
            [
                "github.com/acme/app",
                "github.com/mirror/app",
                "github.com/me/app",
                "github.com/z/app",
                "github.com/alice/app",
            ]
        );
    }

    #[tokio::test]
    async fn an_alias_over_ssh_is_the_host_it_stands_for_and_over_https_is_itself() {
        let remotes = [
            remote("a", "git@work:me/app.git"),
            remote("b", "https://work/me/app.git"),
        ];

        assert_eq!(
            named(&candidates(&remotes, &HashMap::new()).await),
            ["ghe.corp/me/app", "work/me/app"]
        );
    }

    #[tokio::test]
    async fn a_remote_that_names_no_repository_is_known_by_its_push_url_or_left_out() {
        let pushed_elsewhere = GitRemote {
            push_url: Some("https://github.com/me/app".to_owned()),
            ..remote("mirror", "/srv/git/app.git")
        };
        let remotes = [
            pushed_elsewhere,
            remote("nested", "https://gitlab.com/team/sub/app"),
            remote("disk", "/srv/git/app.git"),
        ];

        assert_eq!(
            named(&candidates(&remotes, &HashMap::new()).await),
            ["github.com/me/app"]
        );
    }

    #[tokio::test]
    async fn the_set_default_is_the_remotes_own_repository_or_another_on_its_host() {
        let remotes = [remote("fork", "git@work:me/app.git")];
        for (to, expected) in [
            ("base", "ghe.corp/me/app*"),
            ("acme/app", "ghe.corp/acme/app*"),
            ("github.com/acme/app", "ghe.corp/acme/app*"),
            ("nonsense", "ghe.corp/me/app"),
        ] {
            let found = candidates(&remotes, &resolved("fork", to)).await;
            assert_eq!(named(&found), [expected], "{to}");
        }
    }
}
