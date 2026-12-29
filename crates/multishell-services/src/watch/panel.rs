//! Which services' page the Files panel shows, and of which worktree.

use std::path::Path;

use multishell_core::shared::files_panel::ServicePage;
use tokio::time::Instant;

use super::{ProjectWatch, ServiceWatch};
use crate::service_order::{ServicePanel, ServiceWorktree};

impl ServiceWatch {
    /// Only the row the selection rests on is read, and only its threads and its
    /// runs' details are kept.
    pub(super) fn take_panel(&mut self, panel: Option<ServicePanel>) {
        let worktree = |panel: &Option<ServicePanel>| panel.as_ref().map(|it| it.worktree.clone());
        let (from, to) = (worktree(&self.panel), worktree(&panel));
        self.panel = panel;
        if from != to {
            self.panel_settles_at = Some(Instant::now() + self.pace.settle);
            if let Some(left) = from {
                self.change_pull_request_page(&left, |reading| reading.threads = None);
                self.forget_ci_run_details(&left);
            }
        }
        self.read_shown_page_if_due();
    }

    pub(super) fn read_settled_panel(&mut self, now: Instant) {
        if self.panel_settles_at.is_some_and(|due| due <= now) {
            self.panel_settles_at = None;
            self.read_shown_page_if_due();
        }
    }

    pub(super) fn read_shown_page_if_due(&mut self) {
        self.read_pull_request_page_if_due();
        self.read_ci_page_if_due();
    }

    pub(super) fn is_on_panel(&self, worktree: &Path) -> bool {
        let panel = self.panel.as_ref();
        panel.is_some_and(|it| it.worktree == worktree)
    }

    /// The worktree the panel shows `page` of, `None` while it shows another or
    /// nothing may be asked.
    pub(super) fn worktree_showing(
        &self,
        page: ServicePage,
    ) -> Option<(&Path, &ProjectWatch, &ServiceWorktree)> {
        if !self.may_read() || self.panel_settles_at.is_some() {
            return None;
        }
        let panel = self.panel.as_ref().filter(|it| it.page == Some(page))?;
        self.worktree_in_panel(panel)
    }

    /// The panel's worktree with its project's folder and watch, where one is ordered.
    pub(super) fn worktree_in_panel(
        &self,
        panel: &ServicePanel,
    ) -> Option<(&Path, &ProjectWatch, &ServiceWorktree)> {
        self.projects.iter().find_map(|(project, watch)| {
            let mut worktrees = watch.order.worktrees.iter();
            let worktree = worktrees.find(|it| it.folder == panel.worktree)?;
            Some((project.as_path(), watch, worktree))
        })
    }
}
