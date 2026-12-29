//! Each worktree's review comments, read once as it is first listed and gone
//! with it; see docs/design/files/review-comments.md.

pub(crate) mod chip;
pub(crate) mod count_badge;
pub(crate) mod line_label;
pub(crate) mod review_groups;
mod review_handoff;
pub(crate) use review_handoff::review_offer;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

use gpui::{App, AppContext, Global};
use multishell_core::model::review_comment::{ReviewComment, ReviewCommentId};
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_core::shared::path_id::file_name;
use multishell_core::store::{ReviewFile, ReviewSaveError, UnreadableReviewFile};

use crate::account_folders::state_paths;
use crate::app::log_error;
use crate::dialogs::alert_words::{AlertWords, something_went_wrong};
use crate::dialogs::alerts::alert_in_main_window;
use crate::words::t;
use crate::workspace_state::{is_worktree_listed, saved_workspace, yields_to_running_copy};

struct Review {
    file: Arc<ReviewFile>,
    comments: Vec<ReviewComment>,
}

impl Review {
    /// On the calling thread. A file no change is waiting on is left as it is.
    fn write_unsaved(&self) -> Result<(), ReviewSaveError> {
        if !self.file.has_unsaved_changes() {
            return Ok(());
        }
        self.file.save(&self.comments, &self.file.issue_ticket())
    }
}

pub(crate) struct ReviewComments {
    directory: PathBuf,
    /// Only worktrees with a file or a comment, so a removal deletes nothing for the rest.
    by_worktree: HashMap<WorktreeId, Review>,
    worktrees_read: HashSet<WorktreeId>,
    /// The comment last clicked on each worktree's Review page.
    selected_by_worktree: HashMap<WorktreeId, ReviewCommentId>,
    /// Each worktree's last Send, until another comment is written.
    receipts: HashMap<WorktreeId, SendReceipt>,
    /// Stops repeat alerts until a save lands. Apart from the state file's, so
    /// one file's success cannot reopen the other's alert.
    has_reported_save_failure: bool,
}

impl Global for ReviewComments {}

impl ReviewComments {
    fn new(directory: PathBuf) -> ReviewComments {
        ReviewComments {
            directory,
            by_worktree: HashMap::new(),
            worktrees_read: HashSet::new(),
            selected_by_worktree: HashMap::new(),
            receipts: HashMap::new(),
            has_reported_save_failure: false,
        }
    }

    /// Reads the file of each worktree not read yet, answering those unreadable.
    /// A sent comment past its week is dropped, the file left as read.
    fn read_new<'a>(
        &mut self,
        worktrees: impl Iterator<Item = &'a WorktreeId>,
        now: SystemTime,
    ) -> Vec<UnreadableReviewFile> {
        let mut unreadable = Vec::new();
        for worktree in worktrees {
            if !self.worktrees_read.insert(worktree.clone()) {
                continue;
            }
            // One whose deletion is still to land keeps the order of its writes.
            let file = match self.by_worktree.get(worktree) {
                Some(review) => review.file.clone(),
                None => Arc::new(ReviewFile::new(worktree, &self.directory)),
            };
            let mut comments = match file.load() {
                Ok(comments) => comments,
                Err(error) => {
                    unreadable.push(error);
                    continue;
                }
            };
            if comments.is_empty() && !file.may_be_on_disk() {
                continue;
            }
            comments.retain(|comment| !comment.outlives_its_sent_file(now));
            let review = Review { file, comments };
            self.by_worktree.insert(worktree.clone(), review);
        }
        unreadable
    }

    /// The files of worktrees gone, each to be saved with no comments.
    fn empty(&mut self, worktrees: &[WorktreeId]) -> Vec<Arc<ReviewFile>> {
        worktrees
            .iter()
            .filter_map(|worktree| {
                self.forget_shown(worktree);
                let review = self.by_worktree.get_mut(worktree)?;
                review.comments.clear();
                Some(review.file.clone())
            })
            .collect()
    }

    /// Lets the worktrees' files go as written, so each is read again once listed.
    fn release(&mut self, worktrees: &[WorktreeId]) -> Vec<Result<(), ReviewSaveError>> {
        worktrees
            .iter()
            .filter_map(|worktree| {
                self.forget_shown(worktree);
                let review = self.by_worktree.remove(worktree)?;
                Some(review.write_unsaved())
            })
            .collect()
    }

    fn forget_shown(&mut self, worktree: &WorktreeId) {
        self.worktrees_read.remove(worktree);
        self.selected_by_worktree.remove(worktree);
        self.receipts.remove(worktree);
    }

    /// What to alert: the first failure since a save last landed.
    fn record_save(&mut self, outcome: Result<(), ReviewSaveError>) -> Option<ReviewSaveError> {
        let was_reported = self.has_reported_save_failure;
        self.has_reported_save_failure = outcome.is_err();
        outcome.err().filter(|_| !was_reported)
    }
}

/// Reads every worktree's comments. After the window opens, as a file that
/// will not read is said in an alert over it.
pub(crate) fn start(cx: &mut App) {
    let Some(paths) = state_paths() else {
        return;
    };
    start_in(paths.reviews_directory(), cx);
}

/// Nothing beside a running copy, whose files these are: one that will not read
/// is moved aside, and a comment is saved as it is written.
fn start_in(directory: PathBuf, cx: &mut App) {
    if yields_to_running_copy(cx) {
        return;
    }
    cx.set_global(ReviewComments::new(directory));
    cx.on_app_quit(|cx| {
        for review in cx.global::<ReviewComments>().by_worktree.values() {
            if let Err(error) = review.write_unsaved() {
                log_error("saving review comments at quit", &error);
            }
        }
        async {}
    })
    .detach();
    read_review_files_of_new_worktrees(cx);
}

pub(crate) fn read_review_files_of_new_worktrees(cx: &mut App) {
    let listed: Vec<WorktreeId> = saved_workspace(cx)
        .map(|it| it.worktrees.iter().map(Worktree::id).cloned().collect())
        .unwrap_or_default();
    if !cx.has_global::<ReviewComments>() {
        return;
    }
    let unreadable = cx
        .global_mut::<ReviewComments>()
        .read_new(listed.iter(), SystemTime::now());
    for error in &unreadable {
        log_error("reading a worktree's review comments", error);
    }
    if !unreadable.is_empty() {
        let message: Vec<String> = unreadable.iter().map(unreadable_message).collect();
        let title = t!("error-unreadable-review-title");
        alert_in_main_window(&AlertWords::new(title, message.join("\n\n")), cx);
    }
}

/// Where the file went, or that it stayed, and what the read said.
fn unreadable_message(unreadable: &UnreadableReviewFile) -> String {
    let error = unreadable.failure.to_string();
    match &unreadable.backup {
        Some(backup) => t!(
            "error-unreadable-review-message",
            backup = file_name(backup),
            error = error
        ),
        None => t!(
            "error-unmoved-review-message",
            path = unreadable.path.display().to_string(),
            error = error
        ),
    }
}

pub(crate) fn comments_in<'a>(worktree: &WorktreeId, cx: &'a App) -> &'a [ReviewComment] {
    cx.try_global::<ReviewComments>()
        .and_then(|reviews| reviews.by_worktree.get(worktree))
        .map_or(&[], |review| &review.comments)
}

pub(crate) fn comment_in<'a>(
    worktree: &WorktreeId,
    id: ReviewCommentId,
    cx: &'a App,
) -> Option<&'a ReviewComment> {
    comments_in(worktree, cx).iter().find(|it| it.id == id)
}

/// The worktree's comments waiting to be sent.
fn pending_in<'a>(worktree: &WorktreeId, cx: &'a App) -> impl Iterator<Item = &'a ReviewComment> {
    let comments = comments_in(worktree, cx).iter();
    comments.filter(|comment| comment.is_pending())
}

pub(crate) fn pending_count(worktree: &WorktreeId, cx: &App) -> usize {
    pending_in(worktree, cx).count()
}

/// Those on one of its files.
pub(crate) fn pending_count_on(path: &str, worktree: &WorktreeId, cx: &App) -> usize {
    pending_in(worktree, cx)
        .filter(|comment| comment.path == path)
        .count()
}

/// The files with comments waiting, and how many each has.
pub(crate) fn pending_counts(worktree: &WorktreeId, cx: &App) -> HashMap<String, usize> {
    let mut counts = HashMap::new();
    for comment in pending_in(worktree, cx) {
        *counts.entry(comment.path.clone()).or_default() += 1;
    }
    counts
}

/// The comment whose row is lit and whose card is outlined.
pub(crate) fn selected_comment(worktree: &WorktreeId, cx: &App) -> Option<ReviewCommentId> {
    let reviews = cx.try_global::<ReviewComments>()?;
    reviews.selected_by_worktree.get(worktree).copied()
}

pub(crate) fn select_comment(worktree: &WorktreeId, id: ReviewCommentId, cx: &mut App) {
    if cx.has_global::<ReviewComments>() && selected_comment(worktree, cx) != Some(id) {
        let reviews = cx.global_mut::<ReviewComments>();
        reviews.selected_by_worktree.insert(worktree.clone(), id);
    }
}

/// Delete, or Dismiss once sent.
pub(crate) fn remove_comment(worktree: &WorktreeId, id: ReviewCommentId, cx: &mut App) {
    change_comments(worktree, cx, |comments| comments.retain(|it| it.id != id));
}

pub(crate) fn clear_comments(worktree: &WorktreeId, cx: &mut App) {
    change_comments(worktree, cx, Vec::clear);
}

pub(crate) fn clear_sent_comments(worktree: &WorktreeId, cx: &mut App) {
    change_comments(worktree, cx, |comments| {
        comments.retain(ReviewComment::is_pending);
    });
}

struct SendReceipt {
    count: usize,
    agent_name: String,
}

fn receipt_of<'a>(worktree: &WorktreeId, cx: &'a App) -> Option<&'a SendReceipt> {
    cx.try_global::<ReviewComments>()?.receipts.get(worktree)
}

/// One edited while its note was being written stays waiting: the agent was
/// told its earlier text.
fn mark_sent(
    sent: &[ReviewComment],
    worktree: &WorktreeId,
    agent_name: &str,
    at: SystemTime,
    cx: &mut App,
) {
    change_comments(worktree, cx, |comments| {
        for comment in comments {
            let told = sent.iter().find(|it| it.id == comment.id);
            if told.is_some_and(|it| it.text() == comment.text()) {
                comment.mark_sent(agent_name, at);
            }
        }
    });
    if is_worktree_listed(worktree, cx) && cx.has_global::<ReviewComments>() {
        let receipt = SendReceipt {
            count: sent.len(),
            agent_name: agent_name.to_owned(),
        };
        let reviews = cx.global_mut::<ReviewComments>();
        reviews.receipts.insert(worktree.clone(), receipt);
    }
}

/// Written off the main thread at once, a comment being rarer than a keystroke; the file's ticket
/// keeps the writes in order. `false` where nothing changed, as for a worktree no longer listed.
pub(crate) fn change_comments(
    worktree: &WorktreeId,
    cx: &mut App,
    change: impl FnOnce(&mut Vec<ReviewComment>),
) -> bool {
    if !is_worktree_listed(worktree, cx) || !cx.has_global::<ReviewComments>() {
        return false;
    }
    let before = comments_in(worktree, cx);
    let mut comments = before.to_vec();
    change(&mut comments);
    // Taking the global to write redraws every tab reading it.
    if comments == before {
        return false;
    }
    let is_one_new = comments
        .iter()
        .any(|comment| before.iter().all(|it| it.id != comment.id));
    let reviews = cx.global_mut::<ReviewComments>();
    if is_one_new {
        reviews.receipts.remove(worktree);
    }
    let directory = &reviews.directory;
    let review = reviews
        .by_worktree
        .entry(worktree.clone())
        .or_insert_with(|| Review {
            file: Arc::new(ReviewFile::new(worktree, directory)),
            comments: Vec::new(),
        });
    review.comments.clone_from(&comments);
    let file = review.file.clone();
    save_in_background(file, comments, cx);
    true
}

fn save_in_background(file: Arc<ReviewFile>, comments: Vec<ReviewComment>, cx: &mut App) {
    let ticket = file.issue_ticket();
    let saving = cx.background_spawn(async move { file.save(&comments, &ticket) });
    cx.spawn(async move |cx| {
        let outcome = saving.await;
        cx.update(|cx| report_save(outcome, cx));
    })
    .detach();
}

/// The worktrees are gone from disk, and their comments with them.
pub(crate) fn delete_review_files(worktrees: &[WorktreeId], cx: &mut App) {
    if !cx.has_global::<ReviewComments>() {
        return;
    }
    for file in cx.global_mut::<ReviewComments>().empty(worktrees) {
        save_in_background(file, Vec::new(), cx);
    }
}

/// The worktrees left the sidebar with their project but stay on disk, so
/// their files do, for the project added again.
pub(crate) fn release_review_files(worktrees: &[WorktreeId], cx: &mut App) {
    if !cx.has_global::<ReviewComments>() {
        return;
    }
    for outcome in cx.global_mut::<ReviewComments>().release(worktrees) {
        report_save(outcome, cx);
    }
}

fn report_save(outcome: Result<(), ReviewSaveError>, cx: &mut App) {
    if let Err(error) = &outcome {
        log_error("saving a worktree's review comments", error);
    }
    if let Some(error) = cx.global_mut::<ReviewComments>().record_save(outcome) {
        alert_in_main_window(&something_went_wrong(error.to_string()), cx);
    }
}

/// Comments kept in `directory`, none of them yet.
#[cfg(test)]
pub(crate) fn set_comments_for_test(directory: PathBuf, cx: &mut App) {
    cx.set_global(ReviewComments::new(directory));
}

/// On one line as it is on disk, not yet sent.
#[cfg(test)]
pub(crate) fn comment_for_test(path: &str, line: u32, quote: &str, text: &str) -> ReviewComment {
    use multishell_core::model::review_comment::DiffSide;
    use multishell_core::model::settings::ChangeScope;

    ReviewComment::new(
        path.to_owned(),
        DiffSide::OnDisk,
        ChangeScope::Modified,
        line..=line,
        vec![quote.to_owned()],
        text.to_owned(),
    )
}

#[cfg(test)]
pub(crate) fn sent_for_test(mut comment: ReviewComment) -> ReviewComment {
    comment.mark_sent("Codex", SystemTime::now());
    comment
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::time::Duration;

    use gpui::TestAppContext;
    use multishell_core::model::project::ProjectId;
    use multishell_test_support::scratch::scratch_dir;
    use tempfile::TempDir;

    use super::*;
    use crate::projects::remove_project;
    use crate::workspace::tests::{store_with_one_project, window_over};
    use crate::workspace_state::{add_project_for_test, change};

    const REPOSITORY: &str = "/repos/demo";
    const FEATURE: &str = "/repos/feature";

    fn comment(text: &str) -> ReviewComment {
        comment_for_test("a.txt", 1, "one", text)
    }

    fn write(comments: &[ReviewComment], worktree: &str, reviews: &TempDir) {
        let file = ReviewFile::new(&WorktreeId::new(worktree), reviews.path());
        file.save(comments, &file.issue_ticket()).unwrap();
    }

    fn names_in(reviews: &TempDir) -> Vec<String> {
        fs::read_dir(reviews.path())
            .unwrap()
            .map(|it| it.unwrap().file_name().into_string().unwrap())
            .collect()
    }

    fn app_reading(reviews: &TempDir) -> (TempDir, TestAppContext) {
        let (folder, store) = store_with_one_project();
        let (cx, _) = window_over(store);
        cx.update(|cx| {
            cx.set_global(ReviewComments::new(reviews.path().to_owned()));
            read_review_files_of_new_worktrees(cx);
        });
        (folder, cx)
    }

    fn texts_of(worktree: &str, cx: &mut TestAppContext) -> Vec<String> {
        cx.update(|cx| {
            let reviews = &cx.global::<ReviewComments>().by_worktree;
            reviews
                .get(&WorktreeId::new(worktree))
                .map(|it| it.comments.iter().map(|it| it.text().to_owned()).collect())
                .unwrap_or_default()
        })
    }

    #[test]
    fn a_comment_sent_over_a_week_ago_is_dropped_as_read_and_stays_in_the_file() {
        let reviews = scratch_dir("review-comments");
        let mut sent = comment("sent");
        let eight_days = Duration::from_secs(8 * 24 * 60 * 60);
        sent.mark_sent("Codex", SystemTime::now() - eight_days);
        write(&[sent, comment("waiting")], FEATURE, &reviews);
        let before = fs::read(reviews.path().join(&names_in(&reviews)[0])).unwrap();

        let (_folder, mut cx) = app_reading(&reviews);

        assert_eq!(texts_of(FEATURE, &mut cx), ["waiting"]);
        let after = fs::read(reviews.path().join(&names_in(&reviews)[0])).unwrap();
        assert_eq!(after, before);
    }

    #[test]
    fn a_worktrees_file_goes_with_it_and_not_with_its_project_leaving_the_sidebar() {
        let reviews = scratch_dir("review-comments");
        write(&[comment("main")], REPOSITORY, &reviews);
        write(&[comment("feature")], FEATURE, &reviews);
        let (_folder, mut cx) = app_reading(&reviews);

        cx.update(|cx| delete_review_files(&[WorktreeId::new(FEATURE)], cx));
        cx.run_until_parked();
        assert_eq!(names_in(&reviews).len(), 1);
        assert!(texts_of(FEATURE, &mut cx).is_empty());

        cx.update(|cx| remove_project(&ProjectId::new(REPOSITORY), cx));
        cx.run_until_parked();

        assert_eq!(names_in(&reviews).len(), 1);
        assert!(texts_of(REPOSITORY, &mut cx).is_empty());
        cx.update(|cx| {
            change(cx, |store| {
                add_project_for_test(store, Path::new(REPOSITORY), None, &[]);
            });
            read_review_files_of_new_worktrees(cx);
        });
        assert_eq!(texts_of(REPOSITORY, &mut cx), ["main"]);
    }

    #[test]
    fn a_copy_beside_the_running_one_leaves_an_unreadable_file_where_it_is() {
        let reviews = scratch_dir("review-comments");
        write(&[comment("feature")], FEATURE, &reviews);
        let named = names_in(&reviews);
        fs::write(reviews.path().join(&named[0]), "{").unwrap();
        let (_folder, store) = store_with_one_project();
        let (cx, _) = window_over(store);

        cx.update(|cx| {
            crate::workspace_state::yield_to_running_copy(cx);
            start_in(reviews.path().to_owned(), cx);
        });
        cx.run_until_parked();

        assert_eq!(names_in(&reviews), named);
        assert!(!cx.has_pending_prompt());
    }

    #[test]
    fn several_unreadable_files_are_set_aside_and_said_once_in_one_alert() {
        let reviews = scratch_dir("review-comments");
        for worktree in [REPOSITORY, FEATURE] {
            write(&[comment("a")], worktree, &reviews);
        }
        for name in names_in(&reviews) {
            fs::write(reviews.path().join(name), "not json").unwrap();
        }

        let (_folder, cx) = app_reading(&reviews);

        let (title, message) = cx.pending_prompt().unwrap();
        assert_eq!(title, "Review comments could not be read");
        let backups = names_in(&reviews);
        assert_eq!(backups.len(), 2);
        for backup in backups {
            assert!(backup.contains(".broken"), "{backup}");
            assert!(message.contains(&backup), "{message}");
        }
        cx.simulate_prompt_answer("OK");
        cx.run_until_parked();
        assert!(!cx.has_pending_prompt());
    }

    #[test]
    fn a_run_of_failed_saves_is_one_alert_and_the_unsaved_change_lands_on_release() {
        let reviews = scratch_dir("review-comments");
        for worktree in [REPOSITORY, FEATURE] {
            write(&[comment("a")], worktree, &reviews);
        }
        let (_folder, cx) = app_reading(&reviews);
        let gone = [REPOSITORY, FEATURE].map(WorktreeId::new);

        let names = names_in(&reviews);
        let kept = scratch_dir("review-comments");
        for name in &names {
            let file = reviews.path().join(name);
            fs::rename(&file, kept.path().join(name)).unwrap();
            fs::create_dir(file).unwrap();
        }
        cx.update(|cx| delete_review_files(&gone, cx));
        cx.run_until_parked();
        for name in &names {
            let file = reviews.path().join(name);
            fs::remove_dir(&file).unwrap();
            fs::rename(kept.path().join(name), file).unwrap();
        }

        let (title, message) = cx.pending_prompt().unwrap();
        assert_eq!(title, "Something went wrong");
        assert!(message.contains(".json"), "{message}");
        cx.simulate_prompt_answer("OK");
        cx.run_until_parked();
        assert!(!cx.has_pending_prompt());
        assert_eq!(names_in(&reviews).len(), 2);

        cx.update(|cx| release_review_files(&gone, cx));

        assert!(names_in(&reviews).is_empty());
        assert!(!cx.update(|cx| cx.global::<ReviewComments>().has_reported_save_failure));
    }
}
