//! A hosted repository as its owner and name, which a remote's URL, a pull
//! request's head and a run all say.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::git::GitRemote;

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
    pub(super) fn from_remote_url(url: &str) -> Option<RemoteRepository> {
        if url.to_lowercase().starts_with("file://") {
            return None;
        }
        let path = match url.split_once("://") {
            Some((_, after_scheme)) => after_scheme.split_once('/')?.1,
            None => {
                let (host, path) = url.split_once(':')?;
                // A colon after the first slash is a local path's.
                (!host.contains('/')).then_some(path)?
            }
        };
        RemoteRepository::from_owner_and_name(path)
    }

    /// `owner/name`, or `group/sub/name`, a trailing `.git` dropped.
    pub(super) fn from_owner_and_name(path: &str) -> Option<RemoteRepository> {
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
    pub(super) fn pushed_by(remote: &GitRemote) -> Option<RemoteRepository> {
        RemoteRepository::from_remote_url(remote.effective_push_url())
    }

    pub(super) fn is_same_as(&self, other: &RemoteRepository) -> bool {
        self.owner.to_lowercase() == other.owner.to_lowercase()
            && self.name.to_lowercase() == other.name.to_lowercase()
    }

    pub(super) fn is_among(&self, repositories: &[RemoteRepository]) -> bool {
        repositories.iter().any(|it| self.is_same_as(it))
    }
}

/// Where a remote's pushes land: the repository its URL names and, where the
/// host renamed or moved it since, its name today.
pub(super) fn pushed_repositories(
    remote: &str,
    remotes: &[GitRemote],
    current_repositories: &HashMap<String, RemoteRepository>,
) -> Vec<RemoteRepository> {
    let Some(found) = remotes.iter().find(|it| it.name == remote) else {
        return Vec::new();
    };
    let named = RemoteRepository::pushed_by(found);
    let current = current_repositories
        .get(found.effective_push_url())
        .filter(|current| {
            !named
                .as_ref()
                .is_some_and(|named| named.is_same_as(current))
        });
    named.into_iter().chain(current.cloned()).collect()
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

    #[test]
    fn a_renamed_repository_is_known_by_both_names_and_one_that_kept_its_by_one() {
        let remotes = [GitRemote {
            name: "origin".to_owned(),
            url: "git@github.com:me/old.git".to_owned(),
            push_url: None,
        }];
        let named = |name| {
            HashMap::from([(
                "git@github.com:me/old.git".to_owned(),
                repository("Me", name),
            )])
        };

        assert_eq!(
            pushed_repositories("origin", &remotes, &named("new")),
            [repository("me", "old"), repository("Me", "new")]
        );
        assert_eq!(
            pushed_repositories("origin", &remotes, &named("OLD")),
            [repository("me", "old")]
        );
        assert_eq!(pushed_repositories("fork", &remotes, &named("new")), []);
    }
}
