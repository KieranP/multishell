//! The worktrees the apps watch, by every spelling of their folders, and which holds a directory.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use multishell_core::shared::path_id::path_as_id;
use tokio::sync::mpsc;

use crate::blocking_work::on_blocking_thread;

/// How long a report's directory may take to resolve before the messages behind it go on.
const LINKS_PATIENCE: Duration = Duration::from_millis(250);

/// A worktree as the order names it, and with its links resolved once,
/// where it resolves and its volume has answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct WatchedFolder {
    pub(super) folder: PathBuf,
    pub(super) resolved: Option<PathBuf>,
}

impl WatchedFolder {
    #[cfg(test)]
    pub(super) fn unresolved(folder: PathBuf) -> WatchedFolder {
        WatchedFolder {
            folder,
            resolved: None,
        }
    }

    fn roots(&self) -> impl Iterator<Item = &Path> {
        std::iter::once(self.folder.as_path()).chain(self.resolved.as_deref())
    }
}

pub(super) struct ResolvedLinks {
    pub(super) folder: PathBuf,
    pub(super) resolved: Option<PathBuf>,
}

/// The worktree holding the directory by the deepest root, the matching
/// root's depth, not the written path's: a link can spell a shallow one long.
pub(super) fn deepest_worktree<'a>(
    spellings: &[PathBuf],
    worktrees: impl Iterator<Item = &'a WatchedFolder>,
) -> Option<&'a Path> {
    worktrees
        .filter_map(|worktree| {
            let depth = worktree
                .roots()
                .filter(|root| spellings.iter().any(|spelling| spelling.starts_with(root)))
                .map(|root| root.components().count())
                .max()?;
            Some((worktree.folder.as_path(), depth))
        })
        .max_by_key(|(_, depth)| *depth)
        .map(|(folder, _)| folder)
}

/// Each folder with the links one already `watched` was found to have.
pub(super) fn with_known_links<'a>(
    folders: Vec<PathBuf>,
    watched: impl Iterator<Item = &'a WatchedFolder>,
) -> Vec<WatchedFolder> {
    let known: HashMap<&Path, &Path> = watched
        .filter_map(|it| Some((it.folder.as_path(), it.resolved.as_deref()?)))
        .collect();
    folders
        .into_iter()
        .map(|folder| WatchedFolder {
            resolved: known.get(folder.as_path()).map(|it| it.to_path_buf()),
            folder,
        })
        .collect()
}

pub(super) struct LinkResolver {
    /// Each on a thread of its own, so a mount that has stopped answering holds up nothing else.
    being_resolved: HashSet<PathBuf>,
    resolve_links: fn(&Path) -> Option<PathBuf>,
}

impl Default for LinkResolver {
    fn default() -> LinkResolver {
        LinkResolver::asking(|folder| std::fs::canonicalize(folder).ok())
    }
}

impl LinkResolver {
    pub(super) fn asking(resolve_links: fn(&Path) -> Option<PathBuf>) -> LinkResolver {
        LinkResolver {
            being_resolved: HashSet::new(),
            resolve_links,
        }
    }

    pub(super) fn is_waiting(&self) -> bool {
        !self.being_resolved.is_empty()
    }

    pub(super) fn note_answered(&mut self, folder: &Path) {
        self.being_resolved.remove(folder);
    }

    /// A report's directory as written, `..` taken by spelling, and resolved: an agent may give
    /// either. One that takes too long is taken as written, and resolved once it answers.
    pub(super) async fn spellings(
        &mut self,
        directory: PathBuf,
        answers: &mpsc::UnboundedSender<ResolvedLinks>,
    ) -> Vec<PathBuf> {
        let written = path_as_id(&directory);
        if self.being_resolved.contains(&directory) {
            return vec![written];
        }
        let (resolve_links, folder) = (self.resolve_links, directory.clone());
        // Off this thread, which every session runs on.
        let mut resolving = Box::pin(on_blocking_thread(move || resolve_links(&folder)));
        if let Ok(resolved) = tokio::time::timeout(LINKS_PATIENCE, &mut resolving).await {
            return std::iter::once(written)
                .chain(resolved.ok().flatten())
                .collect();
        }
        self.being_resolved.insert(directory.clone());
        let answers = answers.clone();
        tokio::spawn(async move {
            let _states_gone = answers.send(ResolvedLinks {
                resolved: resolving.await.ok().flatten(),
                folder: directory,
            });
        });
        vec![written]
    }

    pub(super) fn resolve_unknown(
        &mut self,
        worktrees: &[WatchedFolder],
        answers: &mpsc::UnboundedSender<ResolvedLinks>,
    ) {
        for worktree in worktrees.iter().filter(|it| it.resolved.is_none()) {
            let folder = worktree.folder.clone();
            if !self.being_resolved.insert(folder.clone()) {
                continue;
            }
            let (resolve_links, answers) = (self.resolve_links, answers.clone());
            tokio::task::spawn_blocking(move || {
                let resolved = resolve_links(&folder);
                let _states_gone = answers.send(ResolvedLinks { folder, resolved });
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unresolved(folder: &str) -> WatchedFolder {
        WatchedFolder::unresolved(PathBuf::from(folder))
    }

    #[test]
    fn a_directory_marks_the_deepest_worktree_holding_it() {
        let worktrees = [
            unresolved("/w/repo"),
            unresolved("/w/repo/nested"),
            unresolved("/w/other"),
        ];
        let found = |path: &str| {
            deepest_worktree(&[PathBuf::from(path)], worktrees.iter()).map(Path::to_owned)
        };
        assert_eq!(found("/w/repo/src"), Some(PathBuf::from("/w/repo")));
        assert_eq!(
            found("/w/repo/nested/deeper"),
            Some(PathBuf::from("/w/repo/nested"))
        );
        assert_eq!(found("/w/repository"), None);
        assert_eq!(found("/elsewhere"), None);
    }

    #[test]
    fn a_directory_climbing_out_of_a_worktree_marks_the_one_it_lands_in() {
        let worktrees = [
            unresolved("/nowhere-real/repo"),
            unresolved("/nowhere-real/other"),
        ];
        let found = |written: &str| {
            deepest_worktree(&[path_as_id(Path::new(written))], worktrees.iter())
                .map(Path::to_owned)
        };
        assert_eq!(
            found("/nowhere-real/repo/../other"),
            Some(PathBuf::from("/nowhere-real/other"))
        );
        assert_eq!(found("/nowhere-real/repo/../elsewhere"), None);
    }

    #[test]
    fn a_worktree_reached_through_a_link_is_matched_by_its_resolved_root() {
        let linked = WatchedFolder {
            folder: PathBuf::from("/link/repo"),
            resolved: Some(PathBuf::from("/real/place/repo")),
        };
        let worktrees = [linked, unresolved("/real")];
        let found = deepest_worktree(&[PathBuf::from("/real/place/repo/src")], worktrees.iter());
        assert_eq!(found, Some(Path::new("/link/repo")));
    }
}
