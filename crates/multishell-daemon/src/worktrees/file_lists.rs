//! Puts a project's listed files into a new worktree, for what git does not
//! carry: one path per line, `*` and `?` allowed. See Docs/design/hooks.md.

mod copy;
mod pattern;

use std::collections::HashSet;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Component, Path, PathBuf};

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
    /// As the user typed it in the project's settings.
    pub list: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PathNotPlaced {
    pub path: String,
    /// The system's own words for what it refused.
    pub said: String,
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

/// A list's entries, without blanks, `#` lines or repeats, each trimmed.
pub fn listed_paths(list: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    list.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter(|line| seen.insert(*line))
        .map(str::to_owned)
        .collect()
}

/// Links or copies each listed path, placing all it can before failing, and
/// returns the entries skipped for naming somewhere else.
pub(crate) fn place_files(
    placing: &FilePlacing,
    is_stop_requested: &dyn Fn() -> bool,
) -> Result<Vec<String>, FilesNotPlaced> {
    let (contained, mut skipped): (Vec<String>, Vec<String>) = listed_paths(&placing.list)
        .into_iter()
        .partition(|path| is_inside_lexically(path, &placing.repository));
    let worktree = fs::canonicalize(&placing.worktree).unwrap_or_default();
    let mut failures = Vec::new();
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
        if !lands_inside(&destination, &worktree) {
            skipped.push(path);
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
                said: error.to_string(),
            }),
        }
    }
    match failures.is_empty() {
        true => Ok(skipped),
        false => Err(not_placed(failures, skipped, false)),
    }
}

/// Spelled to stay strictly under `root`, `..` resolved rather than counted,
/// without asking the disk; `~` and variables are never expanded.
fn is_inside_lexically(path: &str, root: &Path) -> bool {
    if path.starts_with(['/', '~', '$']) {
        return false;
    }
    let mut depth: usize = 0;
    for component in Path::new(path).components() {
        match component {
            Component::Normal(_) => depth += 1,
            Component::CurDir => {}
            Component::ParentDir => match depth.checked_sub(1) {
                Some(shallower) => depth = shallower,
                None => return false,
            },
            Component::RootDir | Component::Prefix(_) => return false,
        }
    }
    depth > 0 && !root.as_os_str().is_empty()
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
        }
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
    fn a_list_drops_blanks_comments_and_repeats() {
        assert_eq!(
            listed_paths("  .env \n\n# local only\nnode_modules\n.env\n"),
            [".env", "node_modules"]
        );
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
        assert!(!failed.failures[0].said.is_empty());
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
}
