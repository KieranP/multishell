//! When the quick switcher reads the selected worktree's files, and who waits for them to land.
//! See docs/design/quick-switcher/field-keys-and-look.md.

use gpui::Context;
use multishell_core::model::worktree::WorktreeId;
use tokio::sync::oneshot;

use super::super::files::SwitcherFiles;
use super::super::query::SwitcherQuery;
use super::super::results::EmptyReason;
use super::QuickSwitcher;
use crate::app::log_error;
use crate::files_panel::{PanelPage, listing_key};
use crate::hosts::Hosts;
use crate::workspace_state::saved_workspace;

impl QuickSwitcher {
    /// Once the Files scope or text in All lists them, once an opening and again
    /// as Show Hidden Files turns: a read that failed would fail on every key.
    pub(super) fn read_files_if_listed(
        &mut self,
        query: &SwitcherQuery,
        cx: &mut Context<QuickSwitcher>,
    ) {
        if !self.state.lists_files(query.is_empty()) {
            return;
        }
        let Some(workspace) = saved_workspace(cx) else {
            return;
        };
        let lists_ignored = workspace.shows_ignored_files;
        let Some(selected) = workspace.selected_worktree_id.clone() else {
            return;
        };
        if !self
            .files
            .as_ref()
            .is_some_and(|files| files.answers(&selected, lists_ignored))
        {
            self.read_files(selected, lists_ignored, cx);
        }
        if let Some(files) = &mut self.files {
            files.search(query);
        }
    }

    fn read_files(
        &mut self,
        worktree: WorktreeId,
        lists_ignored: bool,
        cx: &mut Context<QuickSwitcher>,
    ) {
        let held = self.files.take();
        let mut files = match held.filter(|files| *files.worktree() == worktree) {
            Some(files) => files.reading_again(lists_ignored),
            None => SwitcherFiles::reading(worktree.clone(), lists_ignored),
        };
        let panel = self.files_panel.read(cx);
        if let Some(last) = panel.last_listing(&worktree, cx) {
            match last.counts_from_head {
                true => files.land(Some(last.files)),
                false => files.search_meanwhile(last.files),
            }
            if last.is_current {
                self.files = Some(files);
                self._reading = None;
                self.answer_file_waiters();
                return;
            }
            files = files.reading_again(lists_ignored);
        }
        let order = listing_key(&worktree, PanelPage::Files, cx).map(|key| key.order);
        let (Some(order), Some(client)) = (order, Hosts::of_worktree(&worktree, cx)) else {
            files.land(None);
            self.files = Some(files);
            return;
        };
        self.files = Some(files);
        let reading = client.list_files(worktree.to_path_buf(), order);
        self._reading = Some(cx.spawn(async move |switcher, cx| {
            let read = reading.await;
            let _gone = switcher.update(cx, |switcher, cx| {
                let listing = match read {
                    Ok(listing) => Some(listing),
                    Err(error) => {
                        log_error("listing a worktree's files for the quick switcher", &error);
                        None
                    }
                };
                if let Some(files) = switcher
                    .files
                    .as_mut()
                    .filter(|files| *files.worktree() == worktree)
                {
                    files.land(listing.as_ref());
                }
                switcher.answer_file_waiters();
                cx.notify();
            });
        }));
    }

    fn answer_file_waiters(&mut self) {
        for waiter in self.file_waiters.drain(..) {
            let _gone = waiter.send(());
        }
    }

    /// Answered once the files it lists have landed; `None` where none is awaited.
    pub(crate) fn files_landed(
        &mut self,
        cx: &mut Context<QuickSwitcher>,
    ) -> Option<oneshot::Receiver<()>> {
        let results = self.results(cx);
        if results.empty_reason != Some(EmptyReason::ReadingFiles)
            && !self.files.as_ref().is_some_and(SwitcherFiles::is_reading)
        {
            return None;
        }
        let (landed, waiting) = oneshot::channel();
        self.file_waiters.push(landed);
        Some(waiting)
    }
}
