//! `debug services stand-in` and `clear`: the tools every read goes
//! through changed under it. See docs/design/services/debug-stand-in.md.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use multishell_core::shared::files_panel::ServicePage;
use tokio::sync::oneshot;

use super::ci_page_reads::services_with_runs;
use super::{ReadPlace, ServiceWatch};
use crate::stand_in::ServiceStandIn;

/// A change of tools whose askers wait until what is in view is read again.
pub(super) struct ToolChange {
    askers: Vec<oneshot::Sender<()>>,
    pages_read: HashSet<(PathBuf, ServicePage)>,
}

impl ServiceWatch {
    /// What either side read goes at once, and a read under way is of a
    /// generation past, so its answer is dropped.
    pub(super) fn stand_in(
        &mut self,
        stand_in: Option<Arc<ServiceStandIn>>,
        asker: oneshot::Sender<()>,
    ) {
        if stand_in.is_none() && !self.tools.are_stood_in_for() {
            self.askers_to_answer.push(asker);
            return;
        }
        self.tools.stand_in(stand_in);
        let folders: Vec<PathBuf> = self.projects.keys().cloned().collect();
        for folder in &folders {
            self.forget_what_was_read_of(folder);
        }
        let mut askers = self.tool_change.take().map_or(Vec::new(), |it| it.askers);
        askers.push(asker);
        self.tool_change = Some(ToolChange {
            askers,
            pages_read: HashSet::new(),
        });
        self.check_circleci();
        for folder in &folders {
            if self.projects.get(folder).is_some_and(|it| it.is_in_view()) {
                self.read(folder, true, ReadPlace::AtOnce);
            }
        }
    }

    fn forget_what_was_read_of(&mut self, folder: &Path) {
        let Some(watch) = self.projects.get_mut(folder) else {
            return;
        };
        self.last_generation += 1;
        watch.generation = self.last_generation;
        watch.asked_at = None;
        watch.answers = Default::default();
        let worktrees = watch.worktree_folders();
        self.report(folder);
        for worktree in worktrees {
            self.forget_pull_request_page(&worktree);
            self.forget_ci_page(&worktree);
        }
    }

    /// Behind another app nothing is asked, but for a change of tools someone waits on.
    pub(super) fn may_read(&self) -> bool {
        self.is_frontmost || self.tool_change.is_some()
    }

    pub(super) fn note_page_read(
        &mut self,
        project: &Path,
        worktree: &Path,
        page: ServicePage,
        generation: u64,
    ) {
        let watch = self.projects.get(project);
        let is_current = watch.is_some_and(|it| it.generation == generation);
        if let Some(change) = self.tool_change.as_mut().filter(|_| is_current) {
            change.pages_read.insert((worktree.to_path_buf(), page));
        }
    }

    pub(super) fn end_tool_change_once_read(&mut self) {
        let Some(change) = &self.tool_change else {
            return;
        };
        let checkouts = &self.repositories.checkouts;
        let awaits_project = self.projects.values().any(|watch| {
            // A first scan may not come behind another app, nor of a host that is away.
            let is_away = || checkouts.is_away(watch.order.place.host.as_deref());
            let will_scan = watch.has_scanned || (self.is_frontmost && !is_away());
            watch.is_in_view()
                && will_scan
                && !self.tools.for_project(&watch.order.integrations).is_empty()
                && watch.answered_generation != Some(watch.generation)
        });
        let awaits_page = || {
            self.page_to_read()
                .is_some_and(|page| !change.pages_read.contains(&page))
        };
        if awaits_project || awaits_page() {
            return;
        }
        if let Some(change) = self.tool_change.take() {
            self.askers_to_answer.extend(change.askers);
        }
    }

    /// The services' page the panel shows, where its worktree has one to read.
    fn page_to_read(&self) -> Option<(PathBuf, ServicePage)> {
        let panel = self.panel.as_ref()?;
        let page = panel.page?;
        let (watch, worktree) = self.projects.values().find_map(|watch| {
            let mut worktrees = watch.order.worktrees.iter();
            let worktree = worktrees.find(|it| it.folder == panel.worktree)?;
            Some((watch, worktree))
        })?;
        let branches = &watch.reported.as_ref()?.branches;
        let services = branches.get(worktree.branch.as_ref()?)?;
        let tools = self.tools.for_project(&watch.order.integrations);
        let has_page = match page {
            ServicePage::PullRequest => tools.gh.is_some() && services.pull_request.is_some(),
            ServicePage::CiRuns => {
                tools.circleci.is_some() && services_with_runs(watch, worktree).is_some()
            }
        };
        has_page.then(|| (panel.worktree.clone(), page))
    }
}
