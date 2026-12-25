//! What the Files panel keeps of each worktree for the run: its last listing,
//! what has been opened and filtered, and its search.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::Task;
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_daemon::ClientError;
use multishell_git::{
    ChangesSince, FileListing, FileListingOrder, FileMarks, FolderContents, TextSearchFileHits,
    TextSearchQuery, TextSearchResults,
};
use uuid::Uuid;

use super::file_tree::{FileTreeChanges, FileTreeRow, IgnoredRoots, folder_and_those_above};
use super::ignored_folders::OwedFolders;
use super::pane_toggle::PanelPage;
use super::search_rows::{HitId, SearchRow, search_rows, stepped_hit};
use crate::files::ReadPace;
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

pub(super) struct LandedListing {
    pub(crate) files: FileListing,
    pub(crate) ignored_roots: IgnoredRoots,
    pub(crate) changes: FileTreeChanges,
    /// What its changes were counted from.
    pub(crate) since: ChangesSince,
}

impl LandedListing {
    pub(crate) fn new(files: FileListing, since: ChangesSince) -> LandedListing {
        LandedListing {
            ignored_roots: IgnoredRoots::of(&files),
            changes: FileTreeChanges::new(&files.changes),
            files,
            since,
        }
    }
}

/// Rows built for a page whose changes count from `since`.
pub(super) struct BuiltRows {
    pub(crate) page: PanelPage,
    pub(crate) since: Option<ChangesSince>,
    pub(crate) rows: Rc<Vec<FileTreeRow>>,
}

#[derive(Default)]
pub(super) struct WorktreePanel {
    pub(crate) listing: Option<LandedListing>,
    /// What the last read was to count from, where it failed; the listing
    /// before it is kept.
    pub(crate) failed_since: Option<ChangesSince>,
    /// The key of the read under way or last ended, one that failed too.
    pub(crate) listed_key: Option<ListingKey>,
    /// The read under way, or the pause before one. Dropping it drops the read's answer.
    pub(crate) reading: Option<Task<()>>,
    pub(crate) list_pace: ReadPace,
    pub(crate) expanded: HashSet<String>,
    pub(crate) collapsed: HashSet<String>,
    pub(crate) filter: String,
    pub(crate) read_folders: HashMap<String, FolderContents>,
    /// Where each open folder that is a link last led, kept while what it leads to is gone.
    pub(super) linked_folders: HashMap<String, String>,
    /// Each opened submodule or nested clone, listed as a repository of its own.
    pub(crate) read_repositories: HashMap<String, FileListing>,
    /// The reads under way of both, each dropped as its folder is read again.
    pub(crate) folder_reads: HashMap<String, Task<()>>,
    pub(crate) repository_reads: HashMap<String, Task<()>>,
    pub(crate) owed_folders: OwedFolders,
    /// Built from the rest, and dropped when any of it changes.
    pub(crate) built_rows: Option<BuiltRows>,
    pub(crate) search: SearchState,
    #[cfg(test)]
    pub(super) open_folder_searches: std::cell::Cell<usize>,
}

impl WorktreePanel {
    /// Whether a read for `key` is under way or landed, and none failed since the last landed.
    pub(super) fn has_read(&self, key: &ListingKey) -> bool {
        self.failed_since.is_none() && self.listed_key.as_ref() == Some(key)
    }

    /// Whether its listing is what a read for `key` would land. Without git's
    /// mark nothing says that the files have not moved since.
    pub(super) fn answers(&self, key: &ListingKey) -> bool {
        self.reading.is_none() && key.listing_mark.is_some() && self.has_read(key)
    }

    /// A large worktree's listing and rows hold tens of megabytes, so only the one in
    /// view keeps them, while a page lists them; what was opened and filtered stays.
    pub(super) fn forget_listing(&mut self) {
        self.listing = None;
        self.failed_since = None;
        self.listed_key = None;
        self.reading = None;
        self.read_folders.clear();
        self.linked_folders.clear();
        self.read_repositories.clear();
        self.folder_reads.clear();
        self.repository_reads.clear();
        self.owed_folders.forget();
        self.built_rows = None;
        self.search.built_rows = None;
    }

    /// The open ignored folders with none shut above them that git ignores too. A plain folder
    /// shut above one hides its files until that opens or a filter finds them.
    pub(super) fn followed_ignored_folders(&self) -> Vec<String> {
        #[cfg(test)]
        self.open_folder_searches
            .set(self.open_folder_searches.get() + 1);
        let Some(LandedListing { ignored_roots, .. }) = &self.listing else {
            return Vec::new();
        };
        let mut followed = ignored_roots.opened_folders(&self.expanded);
        followed.retain(|it| ignored_roots.is_open_from_its_root(it, &self.expanded));
        followed
    }

    /// Those whose files the Files page lists now.
    pub(super) fn drawn_ignored_folders(&self) -> Vec<String> {
        let mut drawn = self.followed_ignored_folders();
        if self.filter.is_empty() {
            drawn.retain(|it| folder_and_those_above(it).all(|it| self.expanded.contains(it)));
        }
        drawn
    }

    /// What was read inside a folder that has gone goes with it. `false` where nothing moved.
    pub(super) fn take_folder_contents(
        &mut self,
        folder: String,
        contents: FolderContents,
    ) -> bool {
        match &contents.linked_path {
            Some(linked) => {
                self.linked_folders.insert(folder.clone(), linked.clone());
            }
            None if contents.entries.is_empty() => {}
            None => {
                self.linked_folders.remove(&folder);
            }
        }
        if self.read_folders.get(&folder) == Some(&contents) {
            return false;
        }
        let inside = format!("{folder}/");
        self.read_folders.retain(|path, _| {
            let name = path
                .strip_prefix(&inside)
                .and_then(|it| it.split('/').next());
            name.is_none_or(|name| {
                contents
                    .entries
                    .iter()
                    .any(|it| it.is_folder && it.name == name)
            })
        });
        self.read_folders.insert(folder, contents);
        self.built_rows = None;
        true
    }
}

/// The folders `listing` names as repositories of their own, a submodule or a
/// nested clone, under `folder` where the listing is an opened one's.
fn repositories_named_by(
    listing: &FileListing,
    folder: Option<&str>,
) -> impl Iterator<Item = String> {
    let untracked = listing
        .untracked
        .iter()
        .filter_map(|it| it.strip_suffix('/'));
    let named = listing.submodules.iter().map(String::as_str);
    named.chain(untracked).map(move |path| match folder {
        Some(folder) => format!("{folder}/{path}"),
        None => path.to_owned(),
    })
}

/// Those of them that are open.
pub(super) fn opened_repositories(
    expanded: &HashSet<String>,
    listing: &FileListing,
    folder: Option<&str>,
) -> Vec<String> {
    let mut opened: Vec<String> = repositories_named_by(listing, folder)
        .filter(|path| expanded.contains(path))
        .collect();
    opened.sort();
    opened.dedup();
    opened
}

/// Every repository `listing` names, and each that the last read of one of them names in turn.
pub(super) fn listed_repositories(
    listing: &FileListing,
    folder: Option<&str>,
    read: &HashMap<String, FileListing>,
) -> HashSet<String> {
    let mut listed = HashSet::new();
    let mut unwalked: Vec<String> = repositories_named_by(listing, folder).collect();
    while let Some(path) = unwalked.pop() {
        if let Some(inside) = read.get(&path) {
            unwalked.extend(repositories_named_by(inside, Some(&path)));
        }
        listed.insert(path);
    }
    listed
}

/// Why a search ended early.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SearchFailure {
    NoGit,
    /// Searched again once the host is back.
    Disconnected,
    /// git's refusal, or the daemon's, in its own words.
    Said(String),
}

impl SearchFailure {
    pub(crate) fn text(&self) -> String {
        match self {
            SearchFailure::NoGit => t!("files-panel-git-not-found"),
            SearchFailure::Disconnected => ClientError::Disconnected.to_string(),
            SearchFailure::Said(text) => text.clone(),
        }
    }
}

/// What a search has found of its query so far, or in all.
struct AnsweredQuery {
    query: TextSearchQuery,
    results: TextSearchResults,
    failure: Option<SearchFailure>,
}

pub(crate) type SearchAnswer = Result<TextSearchResults, SearchFailure>;

#[derive(Default)]
pub(crate) struct SearchState {
    pub(crate) query: TextSearchQuery,
    /// Kept while the next query's search has found nothing yet.
    answered: Option<AnsweredQuery>,
    /// The search under way, by the operation that stops it on the daemon.
    pub(crate) running: Option<Uuid>,
    /// Waits out the typing pause, then git; dropping it drops the answer.
    pub(crate) pending: Option<Task<()>>,
    /// The marks the last search began under, so files written since are searched
    /// again; `None` too where the connection cut it off.
    pub(crate) searched_marks: Option<Option<FileMarks>>,
    collapsed: HashSet<String>,
    selected: Option<HitId>,
    /// Built from the answer, `collapsed` and `selected`, and dropped as one changes.
    built_rows: Option<Rc<Vec<SearchRow>>>,
    /// Return came before the query's rows, so its first line opens as they land.
    pub(crate) opens_on_landing: bool,
}

impl SearchState {
    pub(crate) fn is_searching(&self) -> bool {
        self.running.is_some()
    }

    /// A query git has not answered yet is under way, as against a rerun of
    /// the one whose rows show.
    pub(super) fn is_searching_new_query(&self) -> bool {
        self.is_searching() && self.answered_query() != Some(&self.query)
    }

    pub(super) fn answered_query(&self) -> Option<&TextSearchQuery> {
        self.answered.as_ref().map(|it| &it.query)
    }

    /// What git has found for the last query it answered, before any failure.
    pub(crate) fn results(&self) -> Option<&TextSearchResults> {
        self.answered.as_ref().map(|it| &it.results)
    }

    /// The page's rows, built again only after what they come from moved.
    pub(crate) fn rows(&mut self) -> Rc<Vec<SearchRow>> {
        if let Some(built) = &self.built_rows {
            return built.clone();
        }
        let rows = Rc::new(self.results().map_or_else(Vec::new, |results| {
            search_rows(results, &self.collapsed, self.selected.as_ref())
        }));
        self.built_rows = Some(rows.clone());
        rows
    }

    /// The answer to another query opens every file, with no line selected.
    pub(crate) fn take_answer(
        &mut self,
        query: TextSearchQuery,
        results: TextSearchResults,
        failure: Option<SearchFailure>,
    ) {
        if self.answered_query() != Some(&query) {
            self.forget_answer();
        }
        if failure == Some(SearchFailure::Disconnected) {
            self.searched_marks = None;
        }
        self.answered = Some(AnsweredQuery {
            query,
            results,
            failure,
        });
        self.built_rows = None;
    }

    /// Adds what a search still under way has found to the rows it has landed,
    /// the first of them replacing the last query's.
    pub(super) fn take_files_found(
        &mut self,
        query: &TextSearchQuery,
        files: Vec<TextSearchFileHits>,
    ) {
        let mut results = self.landed_results(query);
        results.add_files(files);
        self.take_answer(query.clone(), results, None);
    }

    /// Takes out what has landed of `query`, for its search to add to.
    pub(super) fn landed_results(&mut self, query: &TextSearchQuery) -> TextSearchResults {
        match &mut self.answered {
            Some(answered) if answered.query == *query => std::mem::take(&mut answered.results),
            _ => TextSearchResults::default(),
        }
    }

    pub(super) fn forget_answer(&mut self) {
        self.answered = None;
        self.collapsed.clear();
        self.selected = None;
        self.built_rows = None;
    }

    pub(super) fn toggle_file(&mut self, path: &str) {
        if !self.collapsed.remove(path) {
            self.collapsed.insert(path.to_owned());
        }
        self.built_rows = None;
    }

    pub(crate) fn select(&mut self, hit: HitId) {
        self.selected = Some(hit);
        self.built_rows = None;
    }

    /// Up or Down from the field: the row it selects, `None` with none to.
    pub(crate) fn step(&mut self, direction: CycleDirection) -> Option<usize> {
        let lines: Vec<(HitId, bool)> = self
            .results()?
            .files
            .iter()
            .flat_map(|file| {
                let is_shown = !self.collapsed.contains(&file.path);
                file.hits.iter().map(move |hit| {
                    let id = HitId {
                        path: file.path.clone(),
                        line: hit.line,
                    };
                    (id, is_shown)
                })
            })
            .collect();
        let stepped = stepped_hit(&lines, self.selected.as_ref(), direction)?;
        self.select(stepped);
        self.rows().iter().position(SearchRow::is_selected)
    }

    /// The line Return opens: the selected one, in a collapsed file too, else
    /// the first shown.
    pub(super) fn chosen_hit(&self) -> Option<HitId> {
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

    /// Why git gave up on the query in the field.
    pub(crate) fn failure(&self) -> Option<&SearchFailure> {
        let answered = self.answered.as_ref()?;
        answered
            .failure
            .as_ref()
            .filter(|_| answered.query == self.query)
    }
}

#[cfg(test)]
mod tests {
    use multishell_git::{TextSearchFileHits, TextSearchHit};

    use super::*;

    #[test]
    fn a_rerun_of_the_shown_query_spins_the_footer_but_keeps_its_rows() {
        let query = TextSearchQuery {
            text: "x".to_owned(),
            ..TextSearchQuery::default()
        };
        let mut search = SearchState {
            query: query.clone(),
            ..SearchState::default()
        };
        search.take_answer(query, TextSearchResults::default(), None);
        assert!(!search.is_searching());

        search.running = Some(Uuid::new_v4());

        assert!(search.is_searching());
        assert!(!search.is_searching_new_query());
    }

    #[test]
    fn the_rows_are_built_again_only_after_their_files_or_the_selection_move() {
        let query = |text: &str| TextSearchQuery {
            text: text.to_owned(),
            ..TextSearchQuery::default()
        };
        let hit = TextSearchHit {
            line: 1,
            text: "x".to_owned(),
            text_offset: 0,
            matches: std::iter::once(0..1).collect(),
            match_count: 1,
            is_cut_at_start: false,
            is_cut_at_end: false,
        };
        let found = TextSearchResults {
            files: vec![TextSearchFileHits {
                path: "a".to_owned(),
                hits: vec![hit],
            }],
            ..TextSearchResults::default()
        };
        let mut search = SearchState::default();
        search.take_answer(query("x"), found.clone(), None);

        let landed = search.rows();
        search.running = Some(Uuid::new_v4());
        assert!(Rc::ptr_eq(&landed, &search.rows()));

        assert_eq!(search.step(CycleDirection::Next), Some(1));
        assert_eq!(selected_rows(&mut search), [1]);
        search.toggle_file("a");
        assert_eq!(search.rows().len(), 1);
        search.toggle_file("a");
        search.take_answer(query("x"), found.clone(), None);
        assert_eq!(selected_rows(&mut search), [1]);
        search.take_answer(query("X"), found, None);
        assert_eq!(selected_rows(&mut search), [0; 0]);
        search.forget_answer();
        assert!(search.rows().is_empty());
    }

    #[test]
    fn return_opens_the_selected_line_of_a_collapsed_file_else_the_first_of_one_open() {
        let hit = |line| TextSearchHit {
            line,
            text: "x".to_owned(),
            text_offset: 0,
            matches: std::iter::once(0..1).collect(),
            match_count: 1,
            is_cut_at_start: false,
            is_cut_at_end: false,
        };
        let file = |path: &str, lines: &[usize]| TextSearchFileHits {
            path: path.to_owned(),
            hits: lines.iter().map(|line| hit(*line)).collect(),
        };
        let found = TextSearchResults {
            files: vec![file("a", &[1, 2]), file("b", &[7])],
            ..TextSearchResults::default()
        };
        let mut search = SearchState::default();
        search.take_answer(TextSearchQuery::default(), found, None);
        let at = |path: &str, line| {
            Some(HitId {
                path: path.to_owned(),
                line,
            })
        };

        search.toggle_file("a");
        assert_eq!(search.chosen_hit(), at("b", 7));
        search.select(at("a", 2).unwrap());
        assert_eq!(search.chosen_hit(), at("a", 2));
        search.toggle_file("b");
        search.select(at("gone", 1).unwrap());
        assert_eq!(search.chosen_hit(), None);
    }

    fn selected_rows(search: &mut SearchState) -> Vec<usize> {
        let rows = search.rows();
        (0..rows.len())
            .filter(|row| rows[*row].is_selected())
            .collect()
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
}
