//! Which repositories a branch pushed to a remote is a branch of.

use std::collections::HashMap;

use multishell_daemon::RemoteRepository;
use multishell_git::GitRemote;

/// Where a remote's pushes land: the repository its URL names and, where
/// GitHub renamed or moved it since, its name today.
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

/// Both tools find the repository from its remotes, so one whose remotes name
/// none is on neither service, and is not worth a run to hear it.
pub(super) fn has_hosted_remote(remotes: &[GitRemote]) -> bool {
    remotes.iter().any(|remote| {
        RemoteRepository::from_remote_url(&remote.url)
            .or_else(|| RemoteRepository::pushed_by(remote))
            .is_some()
    })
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

    #[test]
    fn a_remote_pushing_elsewhere_than_it_fetches_from_is_known_by_where_it_pushes() {
        let remotes = [GitRemote {
            name: "origin".to_owned(),
            url: "git@github.com:team/demo.git".to_owned(),
            push_url: Some("git@github.com:me/demo.git".to_owned()),
        }];

        assert_eq!(
            pushed_repositories("origin", &remotes, &HashMap::new()),
            [repository("me", "demo")]
        );
    }
}
