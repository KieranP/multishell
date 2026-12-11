//! What the Files panel keeps of each worktree for the run: its last listing,
//! what has been opened and filtered, and its search.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::Task;
use multishell_daemon::{
    FileListing, FileListingOrder, FolderEntry, TextSearchQuery, TextSearchResults, WorktreeStatus,
};
use uuid::Uuid;

use super::file_tree::{FileTreeChanges, FileTreeRow};
use super::pane_toggle::PanelPage;
use super::search_rows::HitId;
use crate::words::t;

/// What a listing was read for: a change to either reads it again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ListingKey {
    pub(crate) order: FileListingOrder,
    /// The worktree's status as the watch last heard it, which moves as its
    /// files do.
    pub(crate) status: Option<WorktreeStatus>,
}

#[derive(Default)]
pub(crate) struct WorktreePanel {
    pub(crate) listing: Option<(FileListing, FileTreeChanges)>,
    /// The last read failed, the listing before it kept.
    pub(crate) listing_failed: bool,
    /// The key of the read under way or last landed; cleared by a failure,
    /// so the next change reads again.
    pub(crate) listed_key: Option<ListingKey>,
    /// Dropping it drops the read's answer.
    pub(crate) reading: Option<Task<()>>,
    pub(crate) expanded: HashSet<String>,
    pub(crate) collapsed: HashSet<String>,
    pub(crate) filter: String,
    pub(crate) read_folders: HashMap<String, Vec<FolderEntry>>,
    /// Built from the rest for a page, and dropped when any of it changes.
    pub(crate) built_rows: Option<(PanelPage, Rc<Vec<FileTreeRow>>)>,
    pub(crate) search: SearchState,
}

impl WorktreePanel {
    /// A large worktree's listing and rows hold tens of megabytes, so only
    /// the one in view keeps them; what was opened and filtered stays.
    pub(crate) fn forget_listing(&mut self) {
        self.listing = None;
        self.listing_failed = false;
        self.listed_key = None;
        self.reading = None;
        self.read_folders.clear();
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
    /// The status the last search began under, so files written since are
    /// searched again.
    pub(crate) searched_status: Option<Option<WorktreeStatus>>,
    pub(crate) collapsed: HashSet<String>,
    pub(crate) selected: Option<HitId>,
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
