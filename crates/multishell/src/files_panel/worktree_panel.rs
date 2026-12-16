//! What the Files panel keeps of each worktree for the run: its last listing,
//! what has been opened and filtered, and its search.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::rc::Rc;

use gpui::Task;
use multishell_daemon::{
    ChangesSince, FileListing, FileListingOrder, FileMarks, FolderEntry, TextSearchQuery,
    TextSearchResults,
};
use uuid::Uuid;

use super::file_tree::{FileTreeChanges, FileTreeRow};
use super::pane_toggle::PanelPage;
use super::search_rows::HitId;
use crate::words::t;

/// What a listing was read for: a change to any of it reads the listing again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ListingKey {
    pub(crate) order: FileListingOrder,
    /// Both `None` until git has read the worktree's status.
    pub(crate) listing_mark: Option<u64>,
    /// `None` too where the changes count from `HEAD`, which the listing's
    /// mark follows on its own.
    pub(crate) contents_mark: Option<u64>,
}

pub(crate) struct LandedListing {
    pub(crate) files: FileListing,
    pub(crate) changes: FileTreeChanges,
    /// What its changes were counted from.
    pub(crate) since: ChangesSince,
}

impl LandedListing {
    pub(crate) fn new(files: FileListing, since: ChangesSince) -> LandedListing {
        LandedListing {
            changes: FileTreeChanges::new(&files.changes),
            files,
            since,
        }
    }
}

/// Rows built for a page whose changes count from `since`.
pub(crate) struct BuiltRows {
    pub(crate) page: PanelPage,
    pub(crate) since: Option<ChangesSince>,
    pub(crate) rows: Rc<Vec<FileTreeRow>>,
}

#[derive(Default)]
pub(crate) struct WorktreePanel {
    pub(crate) listing: Option<LandedListing>,
    /// What the last read was to count from, where it failed; the listing
    /// before it is kept.
    pub(crate) failed_since: Option<ChangesSince>,
    /// The key of the read under way or last landed; cleared by a failure,
    /// so the next change reads again.
    pub(crate) listed_key: Option<ListingKey>,
    /// Dropping it drops the read's answer.
    pub(crate) reading: Option<Task<()>>,
    pub(crate) expanded: HashSet<String>,
    pub(crate) collapsed: HashSet<String>,
    pub(crate) filter: String,
    pub(crate) read_folders: HashMap<String, Vec<FolderEntry>>,
    /// Each opened submodule or nested clone, listed as a repository of its own.
    pub(crate) read_repositories: HashMap<String, FileListing>,
    /// Built from the rest, and dropped when any of it changes.
    pub(crate) built_rows: Option<BuiltRows>,
    pub(crate) search: SearchState,
}

impl WorktreePanel {
    /// A large worktree's listing and rows hold tens of megabytes, so only
    /// the one in view keeps them; what was opened and filtered stays.
    pub(crate) fn forget_listing(&mut self) {
        self.listing = None;
        self.failed_since = None;
        self.listed_key = None;
        self.reading = None;
        self.read_folders.clear();
        self.read_repositories.clear();
        self.built_rows = None;
    }
}

/// The open folders git ignores whole or that lie in one, which are read
/// from disk; `ignored` ends a whole folder with `/`.
pub(crate) fn opened_ignored_folders(
    expanded: &HashSet<String>,
    ignored: &[String],
) -> Vec<String> {
    let mut opened: Vec<String> = expanded
        .iter()
        .filter(|folder| {
            let inside = format!("{folder}/");
            ignored
                .iter()
                .any(|entry| entry.ends_with('/') && inside.starts_with(entry.as_str()))
        })
        .cloned()
        .collect();
    opened.sort();
    opened
}

/// The open folders `listing` names as repositories of their own, a submodule
/// or a nested clone, under `folder` where the listing is an opened one's.
pub(crate) fn opened_repositories(
    expanded: &HashSet<String>,
    listing: &FileListing,
    folder: Option<&str>,
) -> Vec<String> {
    let untracked = listing
        .untracked
        .iter()
        .filter_map(|it| it.strip_suffix('/'));
    let mut opened: Vec<String> = listing
        .submodules
        .iter()
        .map(String::as_str)
        .chain(untracked)
        .map(|path| match folder {
            Some(folder) => format!("{folder}/{path}"),
            None => path.to_owned(),
        })
        .filter(|path| expanded.contains(path))
        .collect();
    opened.sort();
    opened.dedup();
    opened
}

/// Whether git's top for `folder` of `worktree` is the folder itself: one
/// nobody initialised answers with the worktree's, `git -C` there reading it.
pub(crate) fn is_own_repository(main_worktree: &Path, worktree: &Path, folder: &str) -> bool {
    worktree
        .file_name()
        .is_some_and(|name| main_worktree.ends_with(Path::new(name).join(folder)))
}

/// Why a search found nothing to list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SearchFailure {
    NoGit,
    /// git's refusal, or the connection's, in its own words.
    Said(String),
}

impl SearchFailure {
    pub(crate) fn text(&self) -> String {
        match self {
            SearchFailure::NoGit => t!("files-panel-git-not-found"),
            SearchFailure::Said(text) => text.clone(),
        }
    }
}

pub(crate) type SearchAnswer = Result<TextSearchResults, SearchFailure>;

#[derive(Default)]
pub(crate) struct SearchState {
    pub(crate) query: TextSearchQuery,
    /// The last answer and the query it is for, kept while the next runs.
    pub(crate) answered: Option<(TextSearchQuery, SearchAnswer)>,
    /// The search under way, by the operation that stops it on the daemon.
    pub(crate) running: Option<Uuid>,
    /// Waits out the typing pause, then git; dropping it drops the answer.
    pub(crate) pending: Option<Task<()>>,
    /// The marks the last search began under, so files written since are
    /// searched again.
    pub(crate) searched_marks: Option<Option<FileMarks>>,
    pub(crate) collapsed: HashSet<String>,
    pub(crate) selected: Option<HitId>,
    /// Return came before the query's rows, so its first line opens as they land.
    pub(crate) opens_on_landing: bool,
}

impl SearchState {
    pub(crate) fn is_searching(&self) -> bool {
        self.running.is_some()
    }

    /// A query git has not answered yet is under way, as against a rerun of
    /// the one whose rows show.
    pub(crate) fn is_searching_new_query(&self) -> bool {
        self.is_searching() && self.answered_query() != Some(&self.query)
    }

    pub(crate) fn answered_query(&self) -> Option<&TextSearchQuery> {
        self.answered.as_ref().map(|(query, _)| query)
    }

    /// What git found for the last query it answered.
    pub(crate) fn results(&self) -> Option<&TextSearchResults> {
        match &self.answered {
            Some((_, Ok(results))) => Some(results),
            _ => None,
        }
    }

    /// The line Return opens: the selected one, in a collapsed file too, else
    /// the first shown.
    pub(crate) fn chosen_hit(&self) -> Option<HitId> {
        let files = &self.results()?.files;
        let is_listed = |hit: &&HitId| {
            files.iter().any(|file| {
                file.path == hit.path && file.hits.iter().any(|listed| listed.line == hit.line)
            })
        };
        self.selected
            .as_ref()
            .filter(is_listed)
            .cloned()
            .or_else(|| {
                let file = files
                    .iter()
                    .find(|file| !file.hits.is_empty() && !self.collapsed.contains(&file.path))?;
                Some(HitId {
                    path: file.path.clone(),
                    line: file.hits.first()?.line,
                })
            })
    }

    /// Why the query in the field found nothing to list.
    pub(crate) fn failure(&self) -> Option<&SearchFailure> {
        match &self.answered {
            Some((query, Err(failure))) if *query == self.query => Some(failure),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rerun_of_the_shown_query_spins_the_footer_but_keeps_its_rows() {
        let query = TextSearchQuery {
            text: "x".to_owned(),
            ..TextSearchQuery::default()
        };
        let mut search = SearchState {
            query: query.clone(),
            answered: Some((query, Ok(TextSearchResults::default()))),
            ..SearchState::default()
        };
        assert!(!search.is_searching());

        search.running = Some(Uuid::new_v4());

        assert!(search.is_searching());
        assert!(!search.is_searching_new_query());
    }

    #[test]
    fn the_open_repositories_are_submodules_and_nested_clones_under_their_folder() {
        let listing = FileListing {
            submodules: vec!["vendor".to_owned(), "shut".to_owned()],
            untracked: vec!["clone/".to_owned(), "new.txt".to_owned()],
            ..FileListing::default()
        };
        let expanded: HashSet<String> = ["vendor", "clone", "lib/vendor", "new.txt"]
            .map(str::to_owned)
            .into();

        assert_eq!(
            opened_repositories(&expanded, &listing, None),
            ["clone", "vendor"]
        );
        assert_eq!(
            opened_repositories(&expanded, &listing, Some("lib")),
            ["lib/vendor"]
        );
    }

    #[test]
    fn a_folder_is_its_own_repository_only_where_git_names_it_the_top() {
        let worktree = Path::new("/tmp/pf/repo");
        let physical = Path::new("/private/tmp/pf/repo/vendor");
        assert!(is_own_repository(physical, worktree, "vendor"));
        assert!(is_own_repository(
            Path::new("/private/tmp/pf/repo/lib/inner"),
            worktree,
            "lib/inner"
        ));
        assert!(!is_own_repository(
            Path::new("/private/tmp/pf/repo"),
            worktree,
            "uninit"
        ));
        assert!(!is_own_repository(
            Path::new("/private/tmp/pf/repo"),
            Path::new("/tmp/pf/repo-wt"),
            "uninit"
        ));
    }

    #[test]
    fn the_open_folders_read_again_are_those_in_a_folder_git_ignores_whole() {
        let expanded: HashSet<String> = ["src", "target", "target/debug", "targets"]
            .map(str::to_owned)
            .into();
        let ignored = ["target/".to_owned(), "src/build.log".to_owned()];
        assert_eq!(
            opened_ignored_folders(&expanded, &ignored),
            ["target", "target/debug"]
        );
    }
}
