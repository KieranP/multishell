//! A hosted repository as its owner and name, which a remote's URL, a pull
//! request's head and a run all say.

use multishell_git::GitRemote;
use serde::{Deserialize, Serialize};

/// A remote's URL taken apart.
pub(super) struct RemoteUrl<'a> {
    pub(super) host: &'a str,
    pub(super) is_over_ssh: bool,
    path: &'a str,
}

impl<'a> RemoteUrl<'a> {
    /// `None` for a path of the machine's own.
    pub(super) fn parse(url: &'a str) -> Option<RemoteUrl<'a>> {
        if url.to_lowercase().starts_with("file://") {
            return None;
        }
        let (scheme, authority, path) = match url.split_once("://") {
            Some((scheme, after_scheme)) => {
                let (authority, path) = after_scheme.split_once('/')?;
                (scheme, authority, path)
            }
            None => {
                let (authority, path) = url.split_once(':')?;
                // A colon after the first slash is a local path's.
                (!authority.contains('/')).then_some(("ssh", authority, path))?
            }
        };
        Some(RemoteUrl {
            host: host_in(authority),
            is_over_ssh: is_ssh(scheme),
            path,
        })
    }
}

/// `url` without a login a token may be in. The user ssh connects as stays, being
/// no secret, and `user@host:path` has no place for one.
pub(super) fn without_login(url: &str) -> String {
    let Some((scheme, after_scheme)) = url.split_once("://") else {
        return url.to_owned();
    };
    let path_at = after_scheme.find('/').unwrap_or(after_scheme.len());
    let (authority, path) = after_scheme.split_at(path_at);
    let Some((login, host)) = authority.rsplit_once('@') else {
        return url.to_owned();
    };
    let kept = match is_ssh(scheme) {
        true => format!("{}@", login.split(':').next().unwrap_or_default()),
        false => String::new(),
    };
    format!("{scheme}://{kept}{host}{path}")
}

fn is_ssh(scheme: &str) -> bool {
    ["ssh", "git+ssh"]
        .iter()
        .any(|it| scheme.eq_ignore_ascii_case(it))
}

/// Without the user before it, the port after it or an IPv6 address's brackets.
fn host_in(authority: &str) -> &str {
    let host = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    match host.strip_prefix('[').and_then(|it| it.split_once(']')) {
        Some((address, _)) => address,
        None => host.split_once(':').map_or(host, |(name, _)| name),
    }
}

/// Compared without case by `is_same_as`, as hosts compare them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteRepository {
    /// `octocat`, or a group path such as `team/sub` on hosts that nest them.
    pub owner: String,
    pub name: String,
}

impl RemoteRepository {
    /// `git@host:owner/name.git`, `ssh://host/owner/name` or `https://host/owner/name`;
    /// `None` for a path or fewer than two components after the host.
    pub fn from_remote_url(url: &str) -> Option<RemoteRepository> {
        RemoteRepository::from_owner_and_name(RemoteUrl::parse(url)?.path)
    }

    /// `owner/name`, or `group/sub/name`, a trailing `.git` dropped.
    pub fn from_owner_and_name(path: &str) -> Option<RemoteRepository> {
        let components: Vec<&str> = path.split('/').filter(|it| !it.is_empty()).collect();
        let (name, owner) = components.split_last()?;
        let name = name.strip_suffix(".git").unwrap_or(name);
        if owner.is_empty() || name.is_empty() {
            return None;
        }
        Some(RemoteRepository {
            owner: owner.join("/"),
            name: name.to_owned(),
        })
    }

    /// Named by the URL the remote is pushed to.
    pub fn pushed_by(remote: &GitRemote) -> Option<RemoteRepository> {
        RemoteRepository::from_remote_url(remote.effective_push_url())
    }

    pub fn is_same_as(&self, other: &RemoteRepository) -> bool {
        self.owner.to_lowercase() == other.owner.to_lowercase()
            && self.name.to_lowercase() == other.name.to_lowercase()
    }

    pub fn is_among(&self, repositories: &[RemoteRepository]) -> bool {
        repositories.iter().any(|it| self.is_same_as(it))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repository(owner: &str, name: &str) -> RemoteRepository {
        RemoteRepository {
            owner: owner.to_owned(),
            name: name.to_owned(),
        }
    }

    #[test]
    fn every_spelling_of_a_remote_names_its_owner_and_repository() {
        for url in [
            "git@github.com:octocat/app.git",
            "git@github.com:octocat/app",
            "https://github.com/octocat/app.git",
            "https://github.com/octocat/app",
            "ssh://git@github.com:22/octocat/app.git",
            "git://github.example.com/octocat/app",
        ] {
            assert_eq!(
                RemoteRepository::from_remote_url(url),
                Some(repository("octocat", "app")),
                "{url}"
            );
        }
        assert_eq!(
            RemoteRepository::from_remote_url("https://gitlab.com/team/sub/app.git"),
            Some(repository("team/sub", "app"))
        );
    }

    #[test]
    fn a_urls_host_is_without_its_user_and_port_and_says_whether_ssh_reaches_it() {
        for (url, host, is_over_ssh) in [
            ("git@github.com:octocat/app.git", "github.com", true),
            ("work:octocat/app.git", "work", true),
            ("ssh://git@ghe.corp:2222/octocat/app.git", "ghe.corp", true),
            ("ssh://git@[::1]:22/octocat/app.git", "::1", true),
            (
                "https://me:token@github.com/octocat/app",
                "github.com",
                false,
            ),
            ("https://ghe.corp:8443/octocat/app", "ghe.corp", false),
        ] {
            let parsed = RemoteUrl::parse(url).unwrap();
            assert_eq!(
                (parsed.host, parsed.is_over_ssh),
                (host, is_over_ssh),
                "{url}"
            );
        }
    }

    #[test]
    fn a_url_loses_its_login_and_keeps_the_user_ssh_connects_as() {
        for (url, without) in [
            ("https://me:s3cret@host/a/b", "https://host/a/b"),
            ("HTTPS://s3cret@host:8443/a/b", "HTTPS://host:8443/a/b"),
            ("https://me:s3@cret@host", "https://host"),
            ("https://host/@a/b", "https://host/@a/b"),
            ("ssh://git@host:22/a/b", "ssh://git@host:22/a/b"),
            ("ssh://git:s3cret@host/a/b", "ssh://git@host/a/b"),
            ("git@host:a/b.git", "git@host:a/b.git"),
            ("/srv/a@b", "/srv/a@b"),
        ] {
            assert_eq!(without_login(url), without, "{url}");
        }
    }

    #[test]
    fn a_path_or_a_url_without_an_owner_names_no_repository() {
        for url in [
            "/srv/git/repo.git",
            "/srv/git:x/team/app",
            "../sibling",
            "https://host/only",
            "git@host:repo.git",
            "",
            "file:///srv/git/team/app.git",
        ] {
            assert_eq!(RemoteRepository::from_remote_url(url), None, "{url}");
        }
    }
}
