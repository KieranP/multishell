//! The Search page's query, git's search for it, and the line it opens. See
//! docs/design/files/project-search.md.

use std::time::Duration;

use gpui::{Context, prelude::*};
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_daemon::{ClientError, RequestFailure};
use multishell_git::{
    TextSearchEnd, TextSearchFailure, TextSearchFileHits, TextSearchQuery, TextSearchResults,
};
use tokio::sync::oneshot;
use uuid::Uuid;

use super::pane_toggle::PanelPage;
use super::search_rows::{self, HitId, changed_span};
use super::worktree_panel::{SearchAnswer, SearchFailure};
use super::{FileOpening, FilesPanel, FilesPanelEvent, SearchWaiter};
use crate::app::log_error;
use crate::git_state;
use crate::hosts::Hosts;
use crate::words::t;

/// How long typing pauses before git searches.
const SEARCH_PAUSE: Duration = Duration::from_millis(150);

impl FilesPanel {
    pub(super) fn edit_query(
        &mut self,
        edit: impl FnOnce(&mut TextSearchQuery),
        cx: &mut Context<FilesPanel>,
    ) {
        let Some((worktree, state)) = self.shown_state_mut() else {
            return;
        };
        let mut query = state.search.query.clone();
        edit(&mut query);
        if query == state.search.query {
            return;
        }
        self.set_query(worktree, query, SEARCH_PAUSE, cx);
    }

    pub(super) fn set_query(
        &mut self,
        worktree: WorktreeId,
        query: TextSearchQuery,
        pause: Duration,
        cx: &mut Context<FilesPanel>,
    ) {
        self.search_waiters
            .retain(|waiter| waiter.worktree != worktree || waiter.query == query);
        self.worktrees
            .entry(worktree.clone())
            .or_default()
            .search
            .query = query;
        self.search(worktree, pause, cx);
    }

    /// The helper's `files search` on the worktree in view: the receiver gets
    /// git's answer, or is dropped where the search was.
    pub(crate) fn search_now(
        &mut self,
        query: TextSearchQuery,
        cx: &mut Context<FilesPanel>,
    ) -> Option<(WorktreeId, oneshot::Receiver<SearchAnswer>)> {
        let worktree = self.worktree.clone()?;
        self.search_field
            .update(cx, |field, cx| field.set_text(&query.text, cx));
        self.paths_field
            .update(cx, |field, cx| field.set_text(&query.paths, cx));
        let (landed, waiting) = oneshot::channel();
        self.search_waiters.push(SearchWaiter {
            worktree: worktree.clone(),
            query: query.clone(),
            landed,
        });
        self.set_query(worktree.clone(), query, Duration::ZERO, cx);
        Some((worktree, waiting))
    }

    /// Stops any search of the worktree under way and starts its query's, after `pause`. The rows
    /// shown stay until it finds some, or until it ends where they are the same query's.
    fn search(&mut self, worktree: WorktreeId, pause: Duration, cx: &mut Context<FilesPanel>) {
        let client = Hosts::of_worktree(&worktree, cx);
        let marks = git_state::file_marks_of(&worktree, cx);
        let search = &mut self.worktrees.entry(worktree.clone()).or_default().search;
        search.pending = None;
        if let (Some(operation), Some(client)) = (search.running.take(), &client) {
            let stopping = client.stop_operation(operation);
            cx.background_spawn(async move {
                if let Err(error) = stopping.await {
                    log_error("stopping a text search", &error);
                }
            })
            .detach();
        }
        let query = search.query.clone();
        if query.is_empty() {
            search.forget_answer();
            search.opens_on_landing = false;
            self.search_waiters
                .retain(|waiter| waiter.worktree != worktree);
            cx.notify();
            return;
        }
        let Some(client) = client else {
            let nothing = TextSearchResults::default();
            let failure = Some(SearchFailure::Disconnected);
            self.land_search(&worktree, query, nothing, failure, cx);
            return;
        };
        let is_rerun = search.answered_query() == Some(&query);
        let operation = Uuid::new_v4();
        search.running = Some(operation);
        search.searched_marks = Some(marks);
        search.pending = Some(cx.spawn(async move |panel, cx| {
            if !pause.is_zero() {
                cx.background_executor().timer(pause).await;
            }
            let (mut found, end) =
                client.search_text(operation, worktree.to_path_buf(), query.clone());
            let mut held_back = TextSearchResults::default();
            while let Some(files) = found.recv().await {
                if is_rerun {
                    held_back.add_files(files);
                    continue;
                }
                let _gone = panel.update(cx, |panel, cx| {
                    panel.land_files_found(&worktree, operation, &query, files, cx);
                });
            }
            let end = search_end(end.await);
            let _gone = panel.update(cx, |panel, cx| {
                let Some(state) = panel.worktrees.get_mut(&worktree) else {
                    return;
                };
                if state.search.running != Some(operation) {
                    return;
                }
                state.search.running = None;
                let was_cut_off = matches!(end, Some(Err(SearchFailure::Disconnected)));
                match end {
                    Some(end) => {
                        let mut results = match is_rerun {
                            true => held_back,
                            false => state.search.landed_results(&query),
                        };
                        results.is_capped = matches!(end, Ok(end) if end.is_capped);
                        panel.land_search(&worktree, query, results, end.err(), cx);
                    }
                    None => state.search.opens_on_landing = false,
                }
                // Its host is not back yet, and an event of git's follows as it is.
                if !was_cut_off {
                    panel.search_again_if_stale(cx);
                }
            });
        }));
        cx.notify();
    }

    /// What a search has found since the last of these, unless another has
    /// begun since.
    pub(super) fn land_files_found(
        &mut self,
        worktree: &WorktreeId,
        operation: Uuid,
        query: &TextSearchQuery,
        files: Vec<TextSearchFileHits>,
        cx: &mut Context<FilesPanel>,
    ) {
        let Some(state) = self.worktrees.get_mut(worktree) else {
            return;
        };
        if state.search.running != Some(operation) {
            return;
        }
        let is_new_query = state.search.answered_query() != Some(query);
        state.search.take_files_found(query, files);
        self.show_results_from_the_top(worktree, is_new_query);
        self.open_hit_waited_for(worktree, cx);
        cx.notify();
    }

    pub(super) fn land_search(
        &mut self,
        worktree: &WorktreeId,
        query: TextSearchQuery,
        results: TextSearchResults,
        failure: Option<SearchFailure>,
        cx: &mut Context<FilesPanel>,
    ) {
        let (landed, waiting) = std::mem::take(&mut self.search_waiters)
            .into_iter()
            .partition(|waiter| waiter.worktree == *worktree && waiter.query == query);
        self.search_waiters = waiting;
        for waiter in landed {
            let answer = match &failure {
                None => Ok(results.clone()),
                Some(failure) => Err(failure.clone()),
            };
            let _left = waiter.landed.send(answer);
        }
        let search = &mut self.worktrees.entry(worktree.clone()).or_default().search;
        let is_new_query = search.answered_query() != Some(&query);
        search.take_answer(query, results, failure);
        self.show_results_from_the_top(worktree, is_new_query);
        self.open_hit_waited_for(worktree, cx);
        cx.notify();
    }

    /// Opens the first line for a Return typed before any had landed.
    fn open_hit_waited_for(&mut self, worktree: &WorktreeId, cx: &mut Context<FilesPanel>) {
        let Some(state) = self.worktrees.get_mut(worktree) else {
            return;
        };
        if std::mem::take(&mut state.search.opens_on_landing)
            && let Some(hit) = state.search.chosen_hit()
        {
            self.open_hit(worktree.clone(), hit, cx);
        }
    }

    /// Searches the worktree in view again where its files moved since, once
    /// its page shows.
    pub(super) fn search_again_if_stale(&mut self, cx: &mut Context<FilesPanel>) {
        if Self::shown_page(cx) != Some(PanelPage::Search) {
            return;
        }
        let Some(worktree) = self.worktree.clone() else {
            return;
        };
        let marks = git_state::file_marks_of(&worktree, cx);
        let Some(state) = self.worktrees.get(&worktree) else {
            return;
        };
        let search = &state.search;
        if search.query.is_empty() || search.is_searching() || search.searched_marks == Some(marks)
        {
            return;
        }
        self.search(worktree, Duration::ZERO, cx);
    }

    pub(super) fn toggle_search_file(&mut self, path: &str, cx: &mut Context<FilesPanel>) {
        let Some((_, state)) = self.shown_state_mut() else {
            return;
        };
        state.search.toggle_file(path);
        cx.notify();
    }

    pub(super) fn step_hit(&mut self, direction: CycleDirection, cx: &mut Context<FilesPanel>) {
        let Some((_, state)) = self.shown_state_mut() else {
            return;
        };
        let Some(index) = state.search.step(direction) else {
            return;
        };
        self.search_list.scroll_to_reveal_item(index);
        cx.notify();
    }

    fn show_results_from_the_top(&mut self, worktree: &WorktreeId, is_new_query: bool) {
        if is_new_query && self.worktree.as_ref() == Some(worktree) {
            self.search_list.reset(0);
            self.search_row_kinds.clear();
        }
    }

    /// Tells the Search page's list where its rows moved, so the rows kept
    /// keep their heights and the scroll stays put.
    pub(super) fn follow_search_rows(&mut self, kinds: Vec<bool>) {
        if let Some((replaced, count)) = changed_span(&self.search_row_kinds, &kinds) {
            self.search_list.splice(replaced, count);
            self.search_row_kinds = kinds;
        }
    }

    /// Return in the field, which waits where the rows shown answer the text before.
    pub(super) fn open_chosen_hit(&mut self, cx: &mut Context<FilesPanel>) {
        let Some((worktree, state)) = self.shown_state_mut() else {
            return;
        };
        if state.search.is_searching_new_query() {
            state.search.opens_on_landing = true;
        } else if let Some(hit) = state.search.chosen_hit() {
            self.open_hit(worktree, hit, cx);
        }
    }

    pub(super) fn open_hit(
        &mut self,
        worktree: WorktreeId,
        hit: HitId,
        cx: &mut Context<FilesPanel>,
    ) {
        let Some(state) = self.worktrees.get_mut(&worktree) else {
            return;
        };
        let found = state
            .search
            .results()
            .and_then(|results| search_rows::first_match(results, &hit));
        state.search.select(hit.clone());
        cx.emit(FilesPanelEvent::OpenFile(FileOpening {
            worktree,
            path: hit.path,
            line: Some(hit.line),
            found,
            page: PanelPage::Search,
        }));
        cx.notify();
    }
}

/// What the page says of a search's reply; `None` for one stopped, which a
/// later search answers.
fn search_end(
    end: Result<Result<TextSearchEnd, TextSearchFailure>, ClientError>,
) -> Option<Result<TextSearchEnd, SearchFailure>> {
    Some(match end {
        Ok(Ok(end)) => Ok(end),
        Ok(Err(failure)) if failure.message.is_empty() => Err(SearchFailure::Said(t!(
            "search-page-git-failed-silently",
            ending = failure.exit.to_string()
        ))),
        Ok(Err(failure)) => Err(SearchFailure::Said(failure.message)),
        Err(ClientError::Refused(RequestFailure::Stopped)) => return None,
        Err(ClientError::Refused(RequestFailure::NoGit)) => Err(SearchFailure::NoGit),
        Err(ClientError::Disconnected) => Err(SearchFailure::Disconnected),
        Err(error) => Err(SearchFailure::Said(error.to_string())),
    })
}

#[cfg(test)]
mod tests {
    use multishell_subprocess::program_exit::ProgramExit;

    use super::*;

    #[test]
    fn a_stopped_search_lands_nothing_and_a_silent_failure_names_its_status() {
        assert_eq!(
            search_end(Err(ClientError::Refused(RequestFailure::Stopped))),
            None
        );
        let silent = TextSearchFailure {
            message: String::new(),
            exit: ProgramExit::Code(2),
        };
        assert_eq!(
            search_end(Ok(Err(silent))),
            Some(Err(SearchFailure::Said(
                "git grep ended with status 2 and said nothing.".to_owned()
            )))
        );
        assert_eq!(
            search_end(Err(ClientError::Refused(RequestFailure::NoGit))),
            Some(Err(SearchFailure::NoGit))
        );
    }
}
