//! What a worktree's search of its text asked, what it has found so far, and which lines are
//! collapsed and selected.

use std::collections::HashSet;
use std::rc::Rc;

use gpui::Task;
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_daemon::ClientError;
use multishell_git::{FileMarks, TextSearchFileHits, TextSearchQuery, TextSearchResults};
use uuid::Uuid;

use super::search_rows::{HitId, SearchRow, search_rows, stepped_hit};
use crate::words::t;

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

/// What a search found, all of it unless `failure` cut it short.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SearchAnswer {
    pub(crate) results: TextSearchResults,
    pub(crate) failure: Option<SearchFailure>,
}

impl SearchAnswer {
    fn unfailed(results: TextSearchResults) -> SearchAnswer {
        SearchAnswer {
            results,
            failure: None,
        }
    }
}

struct AnsweredQuery {
    query: TextSearchQuery,
    /// What it has found so far, or in all.
    answer: SearchAnswer,
}

#[derive(Default)]
pub(super) struct SearchState {
    pub(super) query: TextSearchQuery,
    /// Kept while the next query's search has found nothing yet.
    answered: Option<AnsweredQuery>,
    /// The search under way, by the operation that stops it on the daemon.
    pub(super) running: Option<Uuid>,
    /// Waits out the typing pause, then git; dropping it drops the answer.
    pub(super) pending: Option<Task<()>>,
    /// The marks the last search began under, so files written since are searched
    /// again; `None` too where the connection cut it off.
    pub(super) searched_marks: Option<Option<FileMarks>>,
    collapsed: HashSet<String>,
    selected: Option<HitId>,
    /// Built from the answer, `collapsed` and `selected`, and dropped as one changes.
    built_rows: Option<Rc<Vec<SearchRow>>>,
    /// Return came before the query's rows, so its first line opens as they land.
    pub(super) opens_on_landing: bool,
}

impl SearchState {
    pub(super) fn is_searching(&self) -> bool {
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
    pub(super) fn results(&self) -> Option<&TextSearchResults> {
        self.answered.as_ref().map(|it| &it.answer.results)
    }

    pub(super) fn forget_rows(&mut self) {
        self.built_rows = None;
    }

    /// The page's rows, built again only after what they come from moved.
    pub(super) fn rows(&mut self) -> Rc<Vec<SearchRow>> {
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
    pub(super) fn take_answer(&mut self, query: TextSearchQuery, answer: SearchAnswer) {
        if self.answered_query() != Some(&query) {
            self.forget_answer();
        }
        if answer.failure == Some(SearchFailure::Disconnected) {
            self.searched_marks = None;
        }
        self.answered = Some(AnsweredQuery { query, answer });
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
        self.take_answer(query.clone(), SearchAnswer::unfailed(results));
    }

    /// Takes out what has landed of `query`, for its search to add to.
    pub(super) fn landed_results(&mut self, query: &TextSearchQuery) -> TextSearchResults {
        match &mut self.answered {
            Some(answered) if answered.query == *query => {
                std::mem::take(&mut answered.answer.results)
            }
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

    pub(super) fn select(&mut self, hit: HitId) {
        self.selected = Some(hit);
        self.built_rows = None;
    }

    /// Up or Down from the field: the row it selects, `None` with none to.
    pub(super) fn step(&mut self, direction: CycleDirection) -> Option<usize> {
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
    pub(super) fn failure(&self) -> Option<&SearchFailure> {
        let answered = self.answered.as_ref()?;
        let failure = &answered.answer.failure;
        failure.as_ref().filter(|_| answered.query == self.query)
    }
}

#[cfg(test)]
mod tests {
    use multishell_git::TextSearchHit;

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
        search.take_answer(query, SearchAnswer::unfailed(TextSearchResults::default()));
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
        search.take_answer(query("x"), SearchAnswer::unfailed(found.clone()));

        let landed = search.rows();
        search.running = Some(Uuid::new_v4());
        assert!(Rc::ptr_eq(&landed, &search.rows()));

        assert_eq!(search.step(CycleDirection::Next), Some(1));
        assert_eq!(selected_rows(&mut search), [1]);
        search.toggle_file("a");
        assert_eq!(search.rows().len(), 1);
        search.toggle_file("a");
        search.take_answer(query("x"), SearchAnswer::unfailed(found.clone()));
        assert_eq!(selected_rows(&mut search), [1]);
        search.take_answer(query("X"), SearchAnswer::unfailed(found));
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
        search.take_answer(TextSearchQuery::default(), SearchAnswer::unfailed(found));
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
}
