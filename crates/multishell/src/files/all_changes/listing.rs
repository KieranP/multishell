//! The All changes tab's list of changed files, asked for as the worktree or
//! the settings move. See docs/design/files/all-changes-tab.md.

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use gpui::{Context, Task};
use multishell_daemon::{ClientError, FileReadOrder, opens_as_image};
use multishell_git::{ChangesSince, FileListingOrder};

use super::super::file_reads::{failed_for_want_of_git, is_split_chosen, read_order};
use super::reads::image_notice;
use super::{AllChangesTab, ChangedFile, Content};
use crate::app::log_error;
use crate::files_panel::{ListedChange, changes_in_list_order, changes_listing_order};
use crate::hosts::Hosts;
use crate::workspace::open_file_in_tab;

/// A list waited out or under way; dropping it drops the answer.
pub(super) struct Listing {
    /// `None` while it waits.
    asked_with: Option<(FileListingOrder, FileReadOrder)>,
    pub(super) _task: Task<()>,
}

#[cfg(test)]
impl Listing {
    pub(super) fn is_waiting(&self) -> bool {
        self.asked_with.is_none()
    }
}

impl AllChangesTab {
    /// The orders of the list under way, else of the one shown.
    pub(super) fn last_asked_with(&self) -> Option<(&FileListingOrder, &FileReadOrder)> {
        let under_way = self.listing.as_ref().and_then(|it| it.asked_with.as_ref());
        under_way
            .map(|(listed_with, read_with)| (listed_with, read_with))
            .or_else(|| self.listed_with.as_ref().zip(self.read_with.as_ref()))
    }

    pub(super) fn list_soon(&mut self, cx: &mut Context<AllChangesTab>) {
        self.is_list_owed = true;
        if !self.is_on_screen(cx) || self.listing.is_some() {
            return;
        }
        let wait = self.list_pace.wait();
        let task = cx.spawn(async move |view, cx| {
            cx.background_executor().timer(wait).await;
            let _gone = view.update(cx, |view, cx| {
                view.listing = None;
                view.list_now(cx);
            });
        });
        self.listing = Some(Listing {
            asked_with: None,
            _task: task,
        });
    }

    pub(super) fn list_now(&mut self, cx: &mut Context<AllChangesTab>) {
        self.is_list_owed = true;
        if !self.is_on_screen(cx) {
            return;
        }
        let (Some(order), Some(read_with), Some(client)) = (
            changes_listing_order(&self.worktree, cx),
            read_order(&self.worktree, cx),
            Hosts::of_worktree(&self.worktree, cx),
        ) else {
            return;
        };
        self.is_list_owed = false;
        self.is_git_missing = false;
        self.is_split_chosen = is_split_chosen(cx);
        let listing = client.list_files(self.worktree.to_path_buf(), order.clone());
        let started = Instant::now();
        let asked_with = Some((order.clone(), read_with.clone()));
        let task = cx.spawn(async move |view, cx| {
            let listed = listing.await;
            let _gone = view.update(cx, |view, cx| {
                view.listing = None;
                view.list_pace.note_answered(started.elapsed(), &listed);
                match listed {
                    Ok(listing) => {
                        let listed = changes_in_list_order(&listing);
                        view.lists_only_nested_repositories =
                            listed.is_empty() && !listing.changes.is_empty();
                        view.land_list(listed, order, read_with, cx);
                    }
                    Err(error) => view.note_list_failed(&error, order, read_with, cx),
                }
                if view.is_list_owed {
                    view.list_soon(cx);
                }
            });
        });
        self.listing = Some(Listing {
            asked_with,
            _task: task,
        });
    }

    /// A failed Branch read is said in place of the list. Files another order listed go, not being
    /// the changes asked for, and what is waited for a list outlasts this one.
    pub(super) fn note_list_failed(
        &mut self,
        error: &ClientError,
        order: FileListingOrder,
        read_with: FileReadOrder,
        cx: &mut Context<AllChangesTab>,
    ) {
        log_error("listing a worktree's changes", error);
        self.is_git_missing = failed_for_want_of_git(error);
        if self.listed_with.as_ref() != Some(&order) {
            self.lists_only_nested_repositories = false;
            let (reveal, kept_place) = (self.reveal.take(), self.kept_place.take());
            self.keep_found_match();
            let unread_match = self.unread_match.take();
            self.land_list(Vec::new(), order.clone(), read_with, cx);
            (self.reveal, self.kept_place) = (reveal, kept_place);
            self.unread_match = unread_match;
            self.has_listed = false;
        }
        if matches!(order.since, ChangesSince::BranchedFrom(_)) {
            self.failed_branch_read = Some(order);
        }
        cx.notify();
        self.read_queue.note_listed();
        self.pump_reads(cx);
    }

    /// The last Branch read failed, and `current` still asks for it.
    pub(super) fn has_failed_read(&self, current: Option<&FileListingOrder>) -> bool {
        self.failed_branch_read.is_some() && self.failed_branch_read.as_ref() == current
    }

    /// The new list, each file keeping its rows where its change and the read
    /// order are as they were.
    pub(super) fn land_list(
        &mut self,
        listed: Vec<ListedChange>,
        listed_with: FileListingOrder,
        read_with: FileReadOrder,
        cx: &mut Context<AllChangesTab>,
    ) {
        let held = self.held_places_among(&listed);
        let is_same_read = self.read_with.as_ref() == Some(&read_with);
        if !is_same_read {
            self.keep_stepped_change();
            self.keep_found_match();
            self.reads.clear();
        }
        let mut kept: HashMap<String, ChangedFile> = self
            .files
            .drain(..)
            .map(|file| (file.change.path.clone(), file))
            .collect();
        let mut owed = Vec::new();
        self.files = listed
            .into_iter()
            .map(|change| {
                let old = kept.remove(&change.path);
                let is_file_gone = old.as_ref().is_some_and(|old| old.is_file_gone);
                let (content, owes_read) = match old {
                    // Up to 32 MiB a side, and its notice says nothing of them.
                    _ if opens_as_image(&change.path) => (image_notice(), false),
                    Some(old) => relisted(old.content, old.change == change, is_same_read),
                    None => (Content::Unread, true),
                };
                if owes_read {
                    owed.push(change.path.clone());
                }
                ChangedFile {
                    change,
                    content,
                    is_file_gone,
                }
            })
            .collect();
        let listed_paths: HashSet<&str> = self
            .files
            .iter()
            .map(|file| file.change.path.as_str())
            .collect();
        self.read_queue.note_listed();
        self.read_queue.retain(|path| listed_paths.contains(path));
        self.reads
            .retain(|path, _| listed_paths.contains(path.as_str()));
        self.column_cache
            .retain(|path, _| listed_paths.contains(path.as_str()));
        self.offsets_x
            .retain(|path, _| listed_paths.contains(path.as_str()));
        for path in owed {
            self.read_queue.push(&path);
        }
        self.unread_change
            .take_if(|(path, _)| !listed_paths.contains(path.as_str()));
        self.lit_by_click
            .take_if(|path| !listed_paths.contains(path.as_str()));
        self.listed_with = Some(listed_with);
        self.read_with = Some(read_with);
        self.has_listed = true;
        self.failed_branch_read = None;
        self.hold_to_row_cap();
        self.drop_unread_selection();
        self.lay_out(held, cx);
        self.put_place_back(cx);
        if let Some(unlisted) = self.reveal.take() {
            open_file_in_tab(&self.worktree, &unlisted, cx);
        }
        self.pump_reads(cx);
    }
}

/// What a file listed again shows, and whether it is owed a read. Rows a change
/// outdated stay until the new ones land, as the file may be away from the screen.
fn relisted(old: Content, is_same_change: bool, is_same_read: bool) -> (Content, bool) {
    match old {
        Content::Rows(rows) if is_same_read => (Content::Rows(rows), !is_same_change),
        Content::Notice(notice) if is_same_read && is_same_change => {
            (Content::Notice(notice), false)
        }
        // `hold_to_row_cap` owes it a read once there is room.
        Content::PastRowCap if is_same_read => (Content::PastRowCap, false),
        Content::Unread | Content::Rows(_) | Content::Notice(_) | Content::PastRowCap => {
            (Content::Unread, true)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use multishell_core::model::worktree::WorktreeId;
    use multishell_core::shared::cycle_direction::CycleDirection;
    use multishell_ui::appearance::set_default_appearance_for_test;

    use super::super::super::bar_refusal::BarRefusal;
    use super::super::super::diff::diff_rows::FileRows;
    use super::super::super::notice::Notice;
    use super::super::item_geometry::at_top;
    use super::super::tests::{
        file_at_top, held_after_scrolling_to, land, land_by, listing_order, path, reading_order,
        since_branch, unread_tab,
    };
    use super::*;

    fn rows() -> Content {
        Content::Rows(Arc::new(FileRows::build(&[], false, false)))
    }

    #[test]
    fn a_file_whose_change_moved_keeps_its_rows_until_its_owed_read_lands() {
        let (content, owes_read) = relisted(rows(), false, true);

        assert!(matches!(content, Content::Rows(_)));
        assert!(owes_read);
    }

    #[test]
    fn a_file_listed_unchanged_keeps_what_it_shows_and_owes_no_read() {
        let (content, owes_read) = relisted(Content::Notice(Notice::missing()), true, true);

        assert!(matches!(content, Content::Notice(_)));
        assert!(!owes_read);
    }

    #[test]
    fn a_file_listed_under_another_scope_or_base_is_read_again_from_nothing() {
        let (content, owes_read) = relisted(rows(), true, false);

        assert!(matches!(content, Content::Unread));
        assert!(owes_read);
    }

    #[gpui::test]
    fn the_file_at_the_top_stays_there_when_a_file_is_listed_above_it(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(set_default_appearance_for_test);
        let (view, cx) =
            cx.add_window_view(|_, cx| AllChangesTab::new(WorktreeId::new("/repo"), cx));
        let paths: Vec<String> = (1..30).map(path).collect();
        land(&paths, &view, cx);
        let second_header = view.read_with(cx, |view, _| view.header_of(&path(2)));
        view.update(cx, |view, cx| {
            view.list
                .scroll_to(at_top(second_header.unwrap_or_default()));
            cx.notify();
        });
        cx.run_until_parked();

        land(&[vec![path(0)], paths].concat(), &view, cx);

        assert_eq!(file_at_top(&view, cx), Some(path(2)));
    }

    fn listed_and_scrolled_to(
        file: usize,
        count: usize,
        cx: &mut gpui::TestAppContext,
    ) -> (gpui::Entity<AllChangesTab>, &mut gpui::VisualTestContext) {
        let (view, cx) = unread_tab(0, cx);
        land(&(0..count).map(path).collect::<Vec<_>>(), &view, cx);
        let header = view.read_with(cx, |view, _| view.header_of(&path(file)).unwrap());
        held_after_scrolling_to(header, &view, cx);
        assert_eq!(file_at_top(&view, cx), Some(path(file)));
        (view, cx)
    }

    #[gpui::test]
    fn the_next_file_still_listed_takes_the_top_when_the_one_there_leaves_the_list(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = listed_and_scrolled_to(5, 60, cx);

        let left: Vec<String> = (0..60)
            .filter(|it| ![5, 6].contains(it))
            .map(path)
            .collect();
        land(&left, &view, cx);

        assert_eq!(file_at_top(&view, cx), Some(path(7)));
    }

    #[gpui::test]
    fn the_nearest_file_above_is_scrolled_to_when_none_from_the_top_down_is_listed_again(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = listed_and_scrolled_to(40, 60, cx);

        land(&(0..38).map(path).collect::<Vec<_>>(), &view, cx);

        let is_last_in_sight = view.read_with(cx, |view, _| view.near.contains(&path(37)));
        assert!(is_last_in_sight);
    }

    #[gpui::test]
    fn a_list_at_its_start_stays_there_when_its_first_file_leaves(cx: &mut gpui::TestAppContext) {
        let (view, cx) = unread_tab(0, cx);
        land(&(0..60).map(path).collect::<Vec<_>>(), &view, cx);

        land(&(1..60).map(path).collect::<Vec<_>>(), &view, cx);

        let top = view.read_with(cx, |view, _| view.list.logical_scroll_top().item_ix);
        assert_eq!(top, 0);
    }

    fn fail_branch_read(
        base: &str,
        view: &gpui::Entity<AllChangesTab>,
        cx: &mut gpui::VisualTestContext,
    ) {
        fail_list(since_branch(base), view, cx);
    }

    fn fail_list(
        since: ChangesSince,
        view: &gpui::Entity<AllChangesTab>,
        cx: &mut gpui::VisualTestContext,
    ) {
        view.update(cx, |view, cx| {
            let order = listing_order(since);
            view.note_list_failed(&ClientError::Disconnected, order, reading_order(), cx);
        });
        cx.run_until_parked();
    }

    #[gpui::test]
    fn a_failed_modified_list_after_a_branch_list_leaves_the_tab_unread(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = unread_tab(0, cx);
        land_by(&[path(0)], since_branch("refs/heads/main"), &view, cx);

        fail_list(ChangesSince::Head, &view, cx);

        assert!(cx.debug_bounds("all-changes-file-count").is_none());
        view.read_with(cx, |view, _| {
            assert!(view.files.is_empty());
            assert_eq!(view.refusal_to_find(), Some(BarRefusal::NotRead));
        });
    }

    #[gpui::test]
    fn a_failed_modified_list_again_keeps_the_files_shown(cx: &mut gpui::TestAppContext) {
        let (view, cx) = unread_tab(0, cx);
        land(&[path(0)], &view, cx);

        fail_list(ChangesSince::Head, &view, cx);

        assert_eq!(view.read_with(cx, |view, _| view.files.len()), 1);
        assert_eq!(view.read_with(cx, |view, _| view.refusal_to_find()), None);
    }

    #[gpui::test]
    fn a_file_to_reveal_outlasts_a_failed_first_list(cx: &mut gpui::TestAppContext) {
        let (view, cx) = unread_tab(0, cx);
        view.update(cx, |view, cx| view.reveal(&path(0), cx));

        fail_list(ChangesSince::Head, &view, cx);

        let revealed = view.read_with(cx, |view, _| view.reveal.clone());
        assert_eq!(revealed, Some(path(0)));
    }

    #[gpui::test]
    fn a_step_or_find_on_a_tab_unlisted_for_want_of_git_says_so_until_a_list_lands(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = unread_tab(0, cx);
        let refusals = |cx: &mut gpui::VisualTestContext| {
            view.read_with(cx, |view, _| {
                (
                    view.refusal_to_step(CycleDirection::Next),
                    view.refusal_to_find(),
                )
            })
        };
        assert_eq!(
            refusals(cx),
            (Some(BarRefusal::NotRead), Some(BarRefusal::NotRead))
        );

        view.update(cx, |view, cx| {
            let no_git = ClientError::Refused(multishell_daemon::RequestFailure::NoGit);
            let order = listing_order(ChangesSince::Head);
            view.note_list_failed(&no_git, order, reading_order(), cx);
        });
        assert_eq!(
            refusals(cx),
            (Some(BarRefusal::GitNotFound), Some(BarRefusal::GitNotFound))
        );

        land(&[path(0)], &view, cx);
        assert_eq!(refusals(cx).1, None);
    }

    #[gpui::test]
    fn a_failed_branch_read_after_a_modified_list_leaves_the_tab_unread_and_is_said_for_its_base(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = unread_tab(0, cx);
        land(&[path(0)], &view, cx);

        fail_branch_read("refs/heads/main", &view, cx);

        assert!(cx.debug_bounds("all-changes-file-count").is_none());
        view.read_with(cx, |view, _| {
            assert!(view.files.is_empty());
            let unread = Some(BarRefusal::NotRead);
            assert_eq!(view.refusal_to_step(CycleDirection::Next), unread);
            assert_eq!(view.refusal_to_find(), unread);
            let main = listing_order(since_branch("refs/heads/main"));
            let other = listing_order(since_branch("refs/heads/dev"));
            assert!(view.has_failed_read(Some(&main)));
            assert!(!view.has_failed_read(Some(&other)));
        });
    }

    #[gpui::test]
    fn a_failed_branch_read_again_keeps_the_files_that_base_listed(cx: &mut gpui::TestAppContext) {
        let (view, cx) = unread_tab(0, cx);
        land_by(&[path(0)], since_branch("refs/heads/main"), &view, cx);

        fail_branch_read("refs/heads/main", &view, cx);

        assert_eq!(view.read_with(cx, |view, _| view.files.len()), 1);
        assert!(cx.debug_bounds("all-changes-file-count").is_some());
        assert_eq!(view.read_with(cx, |view, _| view.refusal_to_find()), None);
    }

    #[gpui::test]
    fn a_list_that_lands_lets_the_failed_read_go(cx: &mut gpui::TestAppContext) {
        let (view, cx) = unread_tab(0, cx);
        fail_branch_read("refs/heads/main", &view, cx);

        land_by(&[path(0)], since_branch("refs/heads/main"), &view, cx);

        let main = listing_order(since_branch("refs/heads/main"));
        assert!(!view.read_with(cx, |view, _| view.has_failed_read(Some(&main))));
    }
}
