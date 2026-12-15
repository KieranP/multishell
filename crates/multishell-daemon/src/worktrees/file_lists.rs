//! Puts a project's listed files into a new worktree, for what git does not
//! carry: one path per line, `*` and `?` allowed. See Docs/design/hooks.md.

mod copy;
mod pattern;

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use multishell_core::shared::listed_paths::{listed_path_stays_inside, listed_paths};
use serde::{Deserialize, Serialize};

use copy::CopyFailure;

/// What one of a project's two lists does: a link shares the repository's
/// file, a copy duplicates it. Placed in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FilePlacement {
    Link,
    Copy,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilePlacing {
    #[serde(with = "crate::protocol::wire_path")]
    pub repository: PathBuf,
    #[serde(with = "crate::protocol::wire_path")]
    pub worktree: PathBuf,
    pub placement: FilePlacement,
    /// As written in the project's settings or its repository's file.
    pub list: String,
    /// From the repository's file, so held to the checkout at both ends, where
    /// the user's own may name what a link leads to.
    pub is_repository_list: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PathNotPlaced {
    pub path: String,
    pub cause: PlacingFailure,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlacingFailure {
    /// A repository's entry that leads out of the checkout or the worktree.
    LeadsOutside,
    /// The system's own words for what it refused.
    System(String),
}

/// A list that could not be finished. The worktree exists and everything
/// else on the list is in it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[error("{} listed paths were not placed", failures.len())]
pub struct FilesNotPlaced {
    pub placement: FilePlacement,
    pub failures: Vec<PathNotPlaced>,
    /// Entries naming somewhere other than the repository, kept apart from
    /// `failures` as they placed nothing by design.
    pub skipped: Vec<String>,
    /// The user's Cancel, after `failures` had already gone wrong, if any.
    pub was_stopped: bool,
}

/// Links or copies each listed path, placing all it can before failing, and
/// returns the entries skipped for naming somewhere else.
pub(crate) fn place_files(
    placing: &FilePlacing,
    is_stop_requested: &dyn Fn() -> bool,
) -> Result<Vec<String>, FilesNotPlaced> {
    let (contained, escapes): (Vec<String>, Vec<String>) =
        listed_paths(&placing.list).into_iter().partition(|path| {
            !placing.repository.as_os_str().is_empty() && listed_path_stays_inside(path)
        });
    let repository = fs::canonicalize(&placing.repository).unwrap_or_default();
    let worktree = fs::canonicalize(&placing.worktree).unwrap_or_default();
    let mut skipped = Vec::new();
    let mut failures = Vec::new();
    for path in escapes {
        refuse(path, placing, &mut failures, &mut skipped);
    }
    let not_placed = |failures, skipped, was_stopped| FilesNotPlaced {
        placement: placing.placement,
        failures,
        skipped,
        was_stopped,
    };
    let expanded = contained
        .iter()
        .flat_map(|path| pattern::expand(path, &placing.repository));
    for path in expanded {
        if is_stop_requested() {
            return Err(not_placed(failures, skipped, true));
        }
        let source = placing.repository.join(&path);
        let destination = placing.worktree.join(&path);
        // A path the repository does not have is the quiet case.
        if !source.exists() {
            continue;
        }
        let reads_outside = placing.is_repository_list && !leads_inside(&source, &repository);
        if reads_outside || !lands_inside(&destination, &worktree) {
            refuse(path, placing, &mut failures, &mut skipped);
            continue;
        }
        if fs::symlink_metadata(&destination).is_ok() {
            continue;
        }
        let placed = destination
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .map_err(CopyFailure::Failed)
            .and_then(|()| match placing.placement {
                // The repository's path unresolved, so the link reads as the
                // checkout the user sees, and absolute, as git records one.
                FilePlacement::Link => symlink(&source, &destination).map_err(CopyFailure::from),
                FilePlacement::Copy => copy::copy(&source, &destination, is_stop_requested),
            });
        match placed {
            Ok(()) => {}
            Err(CopyFailure::Stopped) => return Err(not_placed(failures, skipped, true)),
            Err(CopyFailure::Failed(error)) => failures.push(PathNotPlaced {
                path,
                cause: PlacingFailure::System(error.to_string()),
            }),
        }
    }
    match failures.is_empty() {
        true => Ok(skipped),
        false => Err(not_placed(failures, skipped, false)),
    }
}

/// A repository's entry that leaves the checkout fails the list; the user's own
/// is a typo worth naming, not worth their post-create hook.
fn refuse(
    path: String,
    placing: &FilePlacing,
    failures: &mut Vec<PathNotPlaced>,
    skipped: &mut Vec<String>,
) {
    match placing.is_repository_list {
        true => failures.push(PathNotPlaced {
            path,
            cause: PlacingFailure::LeadsOutside,
        }),
        false => skipped.push(path),
    }
}

/// Whether `source` and the folder it is in, links resolved, are both in the
/// checkout: a committed link could name the reader's own files.
fn leads_inside(source: &Path, repository: &Path) -> bool {
    let resolves_inside = |path: &Path| {
        !repository.as_os_str().is_empty()
            && fs::canonicalize(path).is_ok_and(|resolved| resolved.starts_with(repository))
    };
    resolves_inside(source) && source.parent().is_some_and(resolves_inside)
}

/// Whether `destination`'s folder, links resolved as far as it exists, is in
/// the worktree: an entry mirrored through a linked folder places nothing.
fn lands_inside(destination: &Path, worktree: &Path) -> bool {
    let mut existing = destination.parent();
    while let Some(folder) = existing {
        if let Ok(resolved) = fs::canonicalize(folder) {
            return !worktree.as_os_str().is_empty() && resolved.starts_with(worktree);
        }
        existing = folder.parent();
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placing(
        repository: &Path,
        worktree: &Path,
        placement: FilePlacement,
        list: &str,
    ) -> FilePlacing {
        FilePlacing {
            repository: repository.to_path_buf(),
            worktree: worktree.to_path_buf(),
            placement,
            list: list.to_owned(),
            is_repository_list: false,
        }
    }

    fn repositorys(
        repository: &Path,
        worktree: &Path,
        placement: FilePlacement,
        list: &str,
    ) -> FilePlacing {
        FilePlacing {
            is_repository_list: true,
            ..placing(repository, worktree, placement, list)
        }
    }

    fn led_outside(failed: &FilesNotPlaced) -> Vec<&str> {
        failed
            .failures
            .iter()
            .filter(|it| it.cause == PlacingFailure::LeadsOutside)
            .map(|it| it.path.as_str())
            .collect()
    }

    fn checkout_and_worktree() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let scratch = tempfile::tempdir().unwrap();
        let repository = scratch.path().join("repo");
        let worktree = scratch.path().join("feature");
        fs::create_dir_all(repository.join("node_modules/pkg")).unwrap();
        fs::write(repository.join("node_modules/pkg/index.js"), "js").unwrap();
        fs::write(repository.join(".env"), "SECRET=1").unwrap();
        fs::create_dir_all(&worktree).unwrap();
        (scratch, repository, worktree)
    }

    #[test]
    fn a_linked_entry_is_an_absolute_link_to_the_checkouts_path() {
        let (_scratch, repository, worktree) = checkout_and_worktree();

        let skipped = place_files(
            &placing(
                &repository,
                &worktree,
                FilePlacement::Link,
                "node_modules\n.missing",
            ),
            &|| false,
        )
        .unwrap();

        assert!(skipped.is_empty());
        assert_eq!(
            fs::read_link(worktree.join("node_modules")).unwrap(),
            repository.join("node_modules")
        );
        assert!(!worktree.join(".missing").exists());
    }

    #[test]
    fn a_copied_entry_is_the_worktrees_own_and_nothing_is_placed_over_what_is_there() {
        let (_scratch, repository, worktree) = checkout_and_worktree();
        fs::create_dir_all(worktree.join("node_modules")).unwrap();

        place_files(
            &placing(
                &repository,
                &worktree,
                FilePlacement::Copy,
                ".env\nnode_modules",
            ),
            &|| false,
        )
        .unwrap();

        assert_eq!(
            fs::read_to_string(worktree.join(".env")).unwrap(),
            "SECRET=1"
        );
        assert!(!worktree.join(".env").is_symlink());
        assert!(!worktree.join("node_modules/pkg").exists());
    }

    #[test]
    fn an_entry_naming_somewhere_else_is_skipped_and_named_while_the_rest_are_placed() {
        let (scratch, repository, worktree) = checkout_and_worktree();
        fs::write(scratch.path().join("outside"), "").unwrap();
        std::os::unix::fs::symlink(scratch.path(), worktree.join("escape")).unwrap();
        fs::create_dir_all(repository.join("escape")).unwrap();
        fs::write(repository.join("escape/outside"), "").unwrap();

        let skipped = place_files(
            &placing(
                &repository,
                &worktree,
                FilePlacement::Copy,
                "~/.aws\n$HOME/x\n../outside\n/etc/hosts\nescape/outside\n.env",
            ),
            &|| false,
        )
        .unwrap();

        assert_eq!(
            skipped,
            [
                "~/.aws",
                "$HOME/x",
                "../outside",
                "/etc/hosts",
                "escape/outside"
            ]
        );
        assert!(worktree.join(".env").exists());
    }

    #[test]
    fn a_path_that_cannot_be_placed_is_named_with_the_systems_words_after_the_rest_are_placed() {
        let (_scratch, repository, worktree) = checkout_and_worktree();
        fs::write(worktree.join("node_modules"), "a file where a folder goes").unwrap();

        let failed = place_files(
            &placing(
                &repository,
                &worktree,
                FilePlacement::Copy,
                "node_modules/pkg\n.env",
            ),
            &|| false,
        )
        .unwrap_err();

        assert_eq!(failed.placement, FilePlacement::Copy);
        assert_eq!(failed.failures.len(), 1);
        assert_eq!(failed.failures[0].path, "node_modules/pkg");
        assert!(matches!(
            &failed.failures[0].cause,
            PlacingFailure::System(said) if !said.is_empty()
        ));
        assert!(!failed.was_stopped);
        assert!(worktree.join(".env").exists());
    }

    #[test]
    fn a_stopped_list_says_so_and_places_nothing_more() {
        let (_scratch, repository, worktree) = checkout_and_worktree();

        let stopped = place_files(
            &placing(&repository, &worktree, FilePlacement::Copy, ".env"),
            &|| true,
        )
        .unwrap_err();

        assert!(stopped.was_stopped);
        assert!(!worktree.join(".env").exists());
    }

    #[test]
    fn a_repositorys_entry_that_leaves_the_checkout_fails_and_the_rest_are_placed() {
        let (_scratch, repository, worktree) = checkout_and_worktree();
        let outside = [
            "~/.aws.json",
            "~",
            "$HOME/.aws.json",
            "/etc/passwd",
            "/",
            "../../../.aws.json",
            "..",
            "a/../../.aws.json",
            ".",
            "./",
        ];

        for placement in [FilePlacement::Copy, FilePlacement::Link] {
            for entry in outside {
                let list = format!("{entry}\n.env");
                let failed = place_files(
                    &repositorys(&repository, &worktree, placement, &list),
                    &|| false,
                )
                .unwrap_err();
                assert_eq!(led_outside(&failed), [entry], "{placement:?}");
                assert!(failed.skipped.is_empty());
            }
            assert_eq!(fs::read_dir(&worktree).unwrap().count(), 1);
            fs::remove_file(worktree.join(".env")).unwrap();
        }
    }

    #[test]
    fn a_committed_link_cannot_lead_a_repositorys_entry_to_the_readers_own_files() {
        let (scratch, repository, worktree) = checkout_and_worktree();
        let outside = scratch.path().join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("key"), "TOP SECRET").unwrap();
        symlink(&outside, repository.join("folder")).unwrap();
        symlink(outside.join("key"), repository.join("file")).unwrap();
        symlink(repository.join(".env"), outside.join("back")).unwrap();

        for placement in [FilePlacement::Copy, FilePlacement::Link] {
            let failed = place_files(
                &repositorys(
                    &repository,
                    &worktree,
                    placement,
                    "folder/key\nfolder\nfile\nfolder/back\nfolder/k*",
                ),
                &|| false,
            )
            .unwrap_err();

            assert_eq!(
                led_outside(&failed),
                ["folder/key", "folder", "file", "folder/back", "folder/key"]
            );
            assert_eq!(fs::read_dir(&worktree).unwrap().count(), 0);
        }
    }

    #[test]
    fn a_repositorys_entry_under_a_folder_the_worktree_links_elsewhere_fails() {
        let (_scratch, repository, worktree) = checkout_and_worktree();
        fs::write(repository.join("node_modules/added"), "").unwrap();
        symlink(
            repository.join("node_modules"),
            worktree.join("node_modules"),
        )
        .unwrap();

        let failed = place_files(
            &repositorys(
                &repository,
                &worktree,
                FilePlacement::Copy,
                "node_modules/added",
            ),
            &|| false,
        )
        .unwrap_err();

        assert_eq!(led_outside(&failed), ["node_modules/added"]);
    }

    #[test]
    fn a_link_that_stays_in_the_checkout_is_placed_for_a_repository() {
        let (_scratch, repository, worktree) = checkout_and_worktree();
        symlink(repository.join(".env"), repository.join(".env.local")).unwrap();

        place_files(
            &repositorys(&repository, &worktree, FilePlacement::Copy, ".env.local"),
            &|| false,
        )
        .unwrap();

        assert_eq!(
            fs::read_to_string(worktree.join(".env.local")).unwrap(),
            "SECRET=1"
        );
    }

    #[test]
    fn the_users_own_entry_may_lead_out_of_the_checkout_through_a_link() {
        let (scratch, repository, worktree) = checkout_and_worktree();
        let outside = scratch.path().join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("shared"), "shared").unwrap();
        symlink(outside.join("shared"), repository.join("shared")).unwrap();

        let skipped = place_files(
            &placing(&repository, &worktree, FilePlacement::Link, "shared"),
            &|| false,
        )
        .unwrap();

        assert!(skipped.is_empty());
        assert_eq!(
            fs::read_to_string(worktree.join("shared")).unwrap(),
            "shared"
        );
    }
}
