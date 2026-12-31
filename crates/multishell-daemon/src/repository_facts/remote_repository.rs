//! A hosted repository as its owner and name, which a remote's URL, a pull
//! request's head and a run all say.

use multishell_core::shared::text::slash_separated_parts;
use multishell_git::GitRemote;
use serde::{Deserialize, Serialize};

use super::remote_url::RemoteUrl;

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
        let components = slash_separated_parts(path);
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
