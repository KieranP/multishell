//! Which services' page the panel shows, and what its pull request page reads
//! past the list, for its own worktree and only while it shows. See
//! Docs/design/services/marks-and-pages.md.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use multishell_core::shared::files_panel::ServicePage;
use tokio::time::Instant;

use super::{Finished, ProjectWatch, ReadPlace, ServicePace, ServiceWatch};
use crate::git_watch::{GitStateEvent, WatchedPanel, WatchedWorktree};
use crate::services::github::{checks, review_threads};
use crate::services::has_not_passed;
use crate::services::pull_request::PullRequest;
use crate::services::pull_request_checks::{
    MergeBlocker, PullRequestCheck, PullRequestChecks, merge_blockers,
};
use crate::services::readings::PullRequestPageReading;
use crate::services::review_threads::ReviewThreads;
use crate::services::tool_runner::InstalledTool;

#[derive(Default)]
pub(super) struct PageRead {
    reading: PullRequestPageReading,
    /// `None` where it is due however recent the last read.
    asked_at: Option<SystemTime>,
    is_reading: bool,
}

pub(super) enum PagePart {
    Checks {
        reading: PullRequestChecks,
        /// A push since the list was read, so they are another head's.
        has_head_moved: bool,
    },
    Threads(ReviewThreads),
    Ended,
}

impl PageRead {
    fn is_due(&self, shown: &PullRequest, pace: &ServicePace, now: SystemTime) -> bool {
        let interval = match self.may_have_checks_under_way(shown) {
            true => pace.under_way,
            false => pace.poll,
        };
        let is_recent = |asked| has_not_passed(interval, asked, now);
        !self.is_reading && (!self.asked_at.is_some_and(is_recent) || self.is_of_another(shown))
    }

    fn is_of_another(&self, shown: &PullRequest) -> bool {
        let checks = self.reading.checks.as_ref();
        let threads = self.reading.threads.as_ref();
        let lacks_threads = !threads.is_some_and(|it| it.pull_request == shown.number);
        !checks.is_some_and(|it| it.are_of(shown)) || (!shown.state.is_settled() && lacks_threads)
    }

    /// Straight after a push `gh` lists no required check until GitHub makes the
    /// runs, while the rule requiring them already blocks the merge.
    fn may_have_checks_under_way(&self, shown: &PullRequest) -> bool {
        let checks = self.reading.checks.as_ref().filter(|it| it.are_of(shown));
        checks
            .and_then(|it| it.checks.as_deref())
            .is_some_and(|checks| {
                checks.iter().any(PullRequestCheck::is_under_way)
                    || merge_blockers(shown, Some(checks)) == [MergeBlocker::BlockedByRules]
            })
    }

    /// What a read of the checks starts from; `None` where a settled pull
    /// request's are read and can no longer change.
    fn checks_to_read(&self, shown: &PullRequest) -> Option<PullRequestChecks> {
        let kept = self.reading.checks.as_ref();
        let kept = kept.filter(|it| it.pull_request == shown.number).cloned();
        let mut so_far = kept.unwrap_or_else(|| PullRequestChecks {
            pull_request: shown.number,
            head_commit: shown.head_commit.clone(),
            checks: None,
            failure: None,
        });
        if so_far.head_commit != shown.head_commit {
            so_far.checks = None;
            so_far.head_commit.clone_from(&shown.head_commit);
        }
        let is_complete = |checks: &Vec<PullRequestCheck>| {
            !checks.iter().any(PullRequestCheck::is_under_way) && so_far.failure.is_none()
        };
        let is_final = shown.state.is_settled() && so_far.checks.as_ref().is_some_and(is_complete);
        (!is_final).then_some(so_far)
    }

    /// `None` for a settled pull request, which lists none.
    fn threads_to_read(&self, shown: &PullRequest) -> Option<ReviewThreads> {
        if shown.state.is_settled() {
            return None;
        }
        let kept = self.reading.threads.as_ref();
        let kept = kept.filter(|it| it.pull_request == shown.number).cloned();
        Some(kept.unwrap_or(ReviewThreads {
            pull_request: shown.number,
            threads: None,
            failure: None,
        }))
    }
}

impl ServiceWatch {
    /// Only the row the selection rests on is read, and only its threads and its
    /// run's details are kept.
    pub(super) fn take_panel(&mut self, panel: Option<WatchedPanel>) {
        let worktree = |panel: &Option<WatchedPanel>| panel.as_ref().map(|it| it.worktree.clone());
        let (from, to) = (worktree(&self.panel), worktree(&panel));
        self.panel = panel;
        if from != to {
            self.panel_settles_at = Some(Instant::now() + self.pace.settle);
            if let Some(left) = from {
                self.change_page(&left, |reading| reading.threads = None);
                self.forget_ci_page(&left);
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
        self.read_page_if_due();
        self.read_ci_page_if_due();
    }

    fn read_page_if_due(&mut self) {
        let Some(page) = self.page_shown() else {
            return;
        };
        let ShownPage {
            project,
            worktree,
            generation,
            gh,
            pull_request,
        } = page;
        let Some(pull_request) = pull_request else {
            self.forget_page(&worktree);
            return;
        };
        let now = SystemTime::now();
        let read = self.page_reads.entry(worktree.clone()).or_default();
        if !read.is_due(&pull_request, &self.pace, now) {
            return;
        }
        read.asked_at = Some(now);
        read.is_reading = true;
        let checks_so_far = read.checks_to_read(&pull_request);
        let threads_so_far = read.threads_to_read(&pull_request);
        if threads_so_far.is_none() {
            self.change_page(&worktree, |reading| reading.threads = None);
        }
        let finished = self.finished.clone();
        tokio::spawn(async move {
            let tell = |part| {
                let _watch_ended = finished.send(Finished::Page {
                    project: project.clone(),
                    worktree: worktree.clone(),
                    generation,
                    part,
                });
            };
            let checks = async {
                if let Some(so_far) = checks_so_far {
                    tell(read_checks(&gh, &worktree, &pull_request, so_far).await);
                }
            };
            let threads = async {
                if let Some(so_far) = threads_so_far {
                    tell(read_threads(&gh, &worktree, &pull_request, so_far).await);
                }
            };
            tokio::join!(checks, threads);
            tell(PagePart::Ended);
        });
    }

    pub(super) fn is_panels(&self, worktree: &Path) -> bool {
        let panel = self.panel.as_ref();
        panel.is_some_and(|it| it.worktree == worktree)
    }

    /// The worktree the panel shows `page` of, `None` while it shows another or
    /// nothing may be asked.
    pub(super) fn worktree_showing(
        &self,
        page: ServicePage,
    ) -> Option<(&Path, &ProjectWatch, &WatchedWorktree)> {
        if !self.may_read() || self.panel_settles_at.is_some() {
            return None;
        }
        let panel = self.panel.as_ref().filter(|it| it.page == Some(page))?;
        self.projects.iter().find_map(|(project, watch)| {
            let mut worktrees = watch.order.worktrees.iter();
            let worktree = worktrees.find(|it| it.folder == panel.worktree)?;
            Some((project.as_path(), watch, worktree))
        })
    }

    fn page_shown(&self) -> Option<ShownPage> {
        let (project, watch, worktree) = self.worktree_showing(ServicePage::PullRequest)?;
        let branch = worktree.branch.as_ref();
        let services = branch.and_then(|it| watch.reported.as_ref()?.branches.get(it));
        Some(ShownPage {
            project: project.to_path_buf(),
            worktree: worktree.folder.clone(),
            generation: watch.generation,
            gh: self.tools.for_project(&watch.order.integrations).gh?,
            pull_request: services.and_then(|it| it.pull_request.clone()),
        })
    }

    pub(super) fn take_page_part(
        &mut self,
        project: &Path,
        worktree: &Path,
        generation: u64,
        part: PagePart,
    ) {
        let Some(watch) = self.projects.get(project) else {
            return;
        };
        // Else asked of tools or integrations the project no longer has.
        let is_current = watch.generation == generation;
        match part {
            PagePart::Ended => {
                if let Some(read) = self.page_reads.get_mut(worktree) {
                    read.is_reading = false;
                    if !is_current {
                        read.asked_at = None;
                    }
                }
                self.read_page_if_due();
            }
            PagePart::Checks {
                reading,
                has_head_moved,
            } if is_current => {
                self.change_page(worktree, |page| page.checks = Some(reading));
                if has_head_moved {
                    self.read(project, true, ReadPlace::AtOnce);
                }
            }
            PagePart::Threads(reading) if is_current => {
                if self.is_panels(worktree) {
                    self.change_page(worktree, |page| page.threads = Some(reading));
                }
            }
            PagePart::Checks { .. } | PagePart::Threads(_) => {}
        }
    }

    /// Nothing read is kept, so its return does not draw the old as current.
    pub(super) fn forget_page(&mut self, worktree: &Path) {
        self.change_page(worktree, |reading| {
            *reading = PullRequestPageReading::default();
        });
        if let Some(read) = self.page_reads.get_mut(worktree) {
            read.asked_at = None;
        }
    }

    fn change_page(&mut self, worktree: &Path, change: impl FnOnce(&mut PullRequestPageReading)) {
        let Some(read) = self.page_reads.get_mut(worktree) else {
            return;
        };
        let before = read.reading.clone();
        change(&mut read.reading);
        if read.reading != before {
            self.outbox.push(GitStateEvent::PullRequestPage {
                worktree: worktree.to_path_buf(),
                reading: read.reading.clone(),
            });
        }
    }
}

struct ShownPage {
    project: PathBuf,
    worktree: PathBuf,
    generation: u64,
    gh: InstalledTool,
    pull_request: Option<PullRequest>,
}

async fn read_checks(
    gh: &InstalledTool,
    worktree: &Path,
    pull_request: &PullRequest,
    mut reading: PullRequestChecks,
) -> PagePart {
    let read = async {
        let checks = checks::checks(gh, worktree, pull_request).await?;
        let head = checks::head_commit(gh, worktree, pull_request).await?;
        Ok((checks, head))
    };
    let mut has_head_moved = false;
    match read.await {
        Ok((checks, head)) => {
            has_head_moved = head != reading.head_commit;
            reading.checks = (!has_head_moved).then_some(checks);
            reading.failure = None;
        }
        Err(failure) => reading.failure = Some(failure),
    }
    PagePart::Checks {
        reading,
        has_head_moved,
    }
}

async fn read_threads(
    gh: &InstalledTool,
    worktree: &Path,
    pull_request: &PullRequest,
    mut reading: ReviewThreads,
) -> PagePart {
    match review_threads::unresolved_threads(gh, worktree, pull_request).await {
        Ok(threads) => {
            reading.threads = Some(threads);
            reading.failure = None;
        }
        Err(failure) => reading.failure = Some(failure),
    }
    PagePart::Threads(reading)
}
