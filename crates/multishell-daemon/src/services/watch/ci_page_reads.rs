//! What the panel's CI page reads past the list: the newest run's workflows and,
//! once it ends failed, its report, for its own worktree and only while the page
//! shows. See Docs/design/services/marks-and-pages.md.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use multishell_core::shared::files_panel::ServicePage;

use super::{Finished, ServicePace, ServiceWatch};
use crate::git_watch::GitStateEvent;
use crate::services::ci_run::{CiRun, CiRunDetails};
use crate::services::readings::{CiPageReading, ServiceReadFailure};
use crate::services::tool_runner::InstalledTool;
use crate::services::{circleci, has_not_passed};

#[derive(Default)]
pub(super) struct CiPageRead {
    reading: CiPageReading,
    /// The run as it stood when last asked about; `None` where it is due
    /// however recent the last read.
    asked: Option<(CiRun, SystemTime)>,
    is_reading: bool,
}

impl CiPageRead {
    fn is_due(&self, newest: &CiRun, pace: &ServicePace, now: SystemTime) -> bool {
        if self.is_reading {
            return false;
        }
        let Some((asked_about, asked_at)) = &self.asked else {
            return true;
        };
        // Another run, or this one further on: its end is read once more.
        if asked_about != newest {
            return true;
        }
        let interval = match newest.is_under_way() {
            true => pace.under_way,
            false => pace.poll,
        };
        !self.has_read_to_the_end(newest) && !has_not_passed(interval, *asked_at, now)
    }

    /// A finished run's jobs no longer change, nor what it reports.
    fn has_read_to_the_end(&self, newest: &CiRun) -> bool {
        let Some(details) = &self.reading.newest_run else {
            return false;
        };
        let has_workflows = details.workflows.is_some() && details.failure.is_none();
        let has_report = details.report.is_some() && details.report_failure.is_none();
        newest.is_finished && has_workflows && (has_report || !newest.has_failure_report())
    }

    /// What a read starts from: what was read of the run before, unless it has
    /// been rerun since, when that tells of the attempt before.
    fn details_so_far(&self, newest: &CiRun) -> CiRunDetails {
        let asked_about = self.asked.as_ref().map(|(run, _)| run);
        let is_rerun = asked_about.is_some_and(|it| it.is_finished) && !newest.is_finished;
        let kept = self.reading.newest_run.as_ref();
        kept.filter(|it| it.run == newest.id && !is_rerun)
            .cloned()
            .unwrap_or_else(|| CiRunDetails {
                run: newest.id.clone(),
                workflows: None,
                failure: None,
                report: None,
                report_failure: None,
            })
    }
}

impl ServiceWatch {
    pub(super) fn read_ci_page_if_due(&mut self) {
        let Some(page) = self.ci_page_shown() else {
            return;
        };
        let ShownCiPage {
            project,
            worktree,
            generation,
            circleci,
            newest_run,
        } = page;
        let Some(newest_run) = newest_run else {
            self.forget_ci_page(&worktree);
            return;
        };
        let now = SystemTime::now();
        let read = self.ci_page_reads.entry(worktree.clone()).or_default();
        if !read.is_due(&newest_run, &self.pace, now) {
            return;
        }
        let so_far = read.details_so_far(&newest_run);
        let reads_report = newest_run.has_failure_report();
        read.asked = Some((newest_run, now));
        read.is_reading = true;
        self.change_ci_page(&worktree, |reading| {
            reading.newest_run = Some(so_far.clone());
        });
        let finished = self.finished.clone();
        tokio::spawn(async move {
            let newest_run = read_details(&circleci, &project, so_far, reads_report).await;
            let _watch_ended = finished.send(Finished::CiPage {
                project,
                worktree,
                generation,
                newest_run,
            });
        });
    }

    fn ci_page_shown(&self) -> Option<ShownCiPage> {
        let (project, watch, worktree) = self.worktree_showing(ServicePage::CiRuns)?;
        let branch = worktree.branch.as_ref();
        let services = branch.and_then(|it| watch.reported.as_ref()?.branches.get(it));
        Some(ShownCiPage {
            project: project.to_path_buf(),
            worktree: worktree.folder.clone(),
            generation: watch.generation,
            circleci: self.tools.for_project(&watch.order.integrations).circleci?,
            newest_run: services.and_then(|it| it.ci_run.clone()),
        })
    }

    pub(super) fn take_ci_page(
        &mut self,
        project: &Path,
        worktree: &Path,
        generation: u64,
        newest_run: CiRunDetails,
    ) {
        let Some(read) = self.ci_page_reads.get_mut(worktree) else {
            return;
        };
        read.is_reading = false;
        // Else asked of tools or integrations the project no longer has.
        let watch = self.projects.get(project);
        let is_current = watch.is_some_and(|it| it.generation == generation);
        if !is_current {
            read.asked = None;
        } else if self.is_panels(worktree) {
            self.change_ci_page(worktree, |reading| reading.newest_run = Some(newest_run));
        }
        self.read_ci_page_if_due();
    }

    /// Nothing read is kept, so its return does not draw the old as current.
    pub(super) fn forget_ci_page(&mut self, worktree: &Path) {
        self.change_ci_page(worktree, |reading| *reading = CiPageReading::default());
        if let Some(read) = self.ci_page_reads.get_mut(worktree) {
            read.asked = None;
        }
    }

    fn change_ci_page(&mut self, worktree: &Path, change: impl FnOnce(&mut CiPageReading)) {
        let Some(read) = self.ci_page_reads.get_mut(worktree) else {
            return;
        };
        let before = read.reading.clone();
        change(&mut read.reading);
        if read.reading != before {
            self.outbox.push(GitStateEvent::CiPage {
                worktree: worktree.to_path_buf(),
                reading: read.reading.clone(),
            });
        }
    }
}

struct ShownCiPage {
    project: PathBuf,
    worktree: PathBuf,
    generation: u64,
    circleci: InstalledTool,
    newest_run: Option<CiRun>,
}

async fn read_details(
    circleci: &InstalledTool,
    project: &Path,
    mut details: CiRunDetails,
    reads_report: bool,
) -> CiRunDetails {
    let run = details.run.clone();
    let reading_report = async {
        match reads_report {
            true => Some(circleci::failure_report_of(circleci, project, &run).await),
            false => None,
        }
    };
    let (workflows, report) = tokio::join!(
        circleci::workflows_of(circleci, project, &run),
        reading_report,
    );
    keep_last_read(&mut details.workflows, &mut details.failure, workflows);
    match report {
        Some(report) => keep_last_read(&mut details.report, &mut details.report_failure, report),
        None => (details.report, details.report_failure) = (None, None),
    }
    details
}

/// A failed read leaves what was read before it.
fn keep_last_read<Read>(
    last_read: &mut Option<Read>,
    failure: &mut Option<ServiceReadFailure>,
    read: Result<Read, ServiceReadFailure>,
) {
    match read {
        Ok(read) => (*last_read, *failure) = (Some(read), None),
        Err(why) => *failure = Some(why),
    }
}
