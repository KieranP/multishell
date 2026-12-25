//! What the panel's CI page reads past the list, only while it shows. See
//! docs/design/services/marks-and-pages.md.

mod run_details;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use multishell_core::shared::files_panel::ServicePage;
use multishell_git::BranchUpstream;

use super::{Finished, ProjectWatch, ServicePace, ServiceWatch};
use crate::branch_matching::{ServiceAnswers, ran_where_pushed};
use crate::ci_run::{CiRun, CiRunDetails};
use crate::ci_run_history::CiRunHistory;
use crate::readings::{BranchServices, CiPageReading, ServiceReadFailure, ServiceStanding};
use crate::repository_address::CircleCiAddress;
use crate::service_order::{ServiceEvent, ServiceWorktree};
use crate::tool_runner::InstalledTool;
use crate::{circleci, has_not_passed};
use run_details::{RunRead, read_details, unread_details};

const HISTORY_LENGTH: usize = 10;

#[derive(Default)]
pub(super) struct CiPageRead {
    reading: CiPageReading,
    history: HistoryRead,
    /// By the run's id.
    runs: HashMap<String, RunRead>,
}

#[derive(Default)]
struct HistoryRead {
    /// `None` where it is due however recent the last read, and the answer of
    /// one under way is dropped.
    asked_at: Option<SystemTime>,
    is_reading: bool,
}

pub(super) struct HistoryAnswer {
    upstream: BranchUpstream,
    asked_for_run: Option<String>,
    runs: Result<Vec<CiRun>, ServiceReadFailure>,
}

pub(super) enum CiPagePart {
    History(HistoryAnswer),
    Run(CiRunDetails),
}

impl CiPageRead {
    fn is_history_due(
        &self,
        services: &BranchServices,
        pace: &ServicePace,
        now: SystemTime,
    ) -> bool {
        if self.history.is_reading {
            return false;
        }
        let history = self.reading.history.as_ref();
        let history = history.filter(|it| it.is_of(services));
        let (Some(history), Some(asked_at)) = (history, self.history.asked_at) else {
            return true;
        };
        let rows_run = services.ci_run.as_ref();
        let has_row_another =
            rows_run.is_some_and(|it| history.asked_for_run.as_ref() != Some(&it.id));
        let interval = match history.listed().first().is_some_and(CiRun::is_under_way) {
            true => pace.under_way,
            false => pace.poll,
        };
        has_row_another || !has_not_passed(interval, asked_at, now)
    }

    /// The newest, whose workflows the page opens on, and each the user opened.
    fn runs_to_read(&self, services: &BranchServices, opened_runs: &[String]) -> Vec<CiRun> {
        let history = self.reading.history.as_ref();
        let earlier = services.earlier_runs(history).into_iter();
        let opened = earlier.filter(|it| opened_runs.contains(&it.id));
        let newest = services.newest_run(history).into_iter();
        newest.chain(opened).cloned().collect()
    }

    /// Of a run no longer listed, and of one rerun since, whose details tell of
    /// the attempt before. Whether there were any.
    fn forget_outdated_details(&mut self, services: &BranchServices) -> bool {
        let history = self.reading.history.as_ref();
        let newest = services.newest_run(history).into_iter();
        let listed: HashMap<&str, &CiRun> = newest
            .chain(services.earlier_runs(history))
            .map(|it| (it.id.as_str(), it))
            .collect();
        let is_outdated = |id: &str, read: Option<&RunRead>| {
            listed
                .get(id)
                .is_none_or(|run| read.is_some_and(|it| it.is_before_rerun(run)))
        };
        let kept_before = self.reading.details.len();
        self.reading
            .details
            .retain(|it| !is_outdated(&it.run, self.runs.get(&it.run)));
        for (id, read) in &mut self.runs {
            if is_outdated(id, Some(read)) {
                read.asked = None;
            }
        }
        self.runs
            .retain(|_, read| read.is_reading || read.asked.is_some());
        self.reading.details.len() != kept_before
    }

    fn event_of(&self, worktree: &Path) -> ServiceEvent {
        ServiceEvent::CiPage {
            worktree: worktree.to_path_buf(),
            reading: self.reading.clone(),
        }
    }

    fn forget_details(&mut self) {
        self.reading.details.clear();
        for read in self.runs.values_mut() {
            read.asked = None;
        }
    }

    fn forget_all(&mut self) {
        self.reading.history = None;
        self.history.asked_at = None;
        self.forget_details();
    }

    /// `project_answers` is `None` where it was asked of tools or integrations
    /// the project no longer has.
    fn take(&mut self, part: CiPagePart, project_answers: Option<&ServiceAnswers>) {
        match part {
            CiPagePart::History(answer) => {
                self.history.is_reading = false;
                match project_answers {
                    None => self.history.asked_at = None,
                    Some(_) if self.history.asked_at.is_none() => {}
                    Some(project_answers) => self.take_history(answer, project_answers),
                }
            }
            CiPagePart::Run(details) => {
                let Some(read) = self.runs.get_mut(&details.run) else {
                    return;
                };
                read.is_reading = false;
                if project_answers.is_none() {
                    read.asked = None;
                }
                if read.asked.is_some() {
                    self.file_details(details);
                }
            }
        }
    }

    /// In its run's own place, as another order would read as a change.
    fn file_details(&mut self, details: CiRunDetails) {
        let filed = &mut self.reading.details;
        match filed.iter_mut().find(|it| it.run == details.run) {
            Some(before) => *before = details,
            None => filed.push(details),
        }
    }

    fn take_history(&mut self, answer: HistoryAnswer, project_answers: &ServiceAnswers) {
        let HistoryAnswer {
            upstream,
            asked_for_run,
            runs,
        } = answer;
        let before = self.reading.history.take();
        let before = before.filter(|it| it.branch == upstream.branch);
        let mut last_read = before.map(|it| it.runs).unwrap_or_default();
        last_read.take(runs.map(|mut runs| {
            runs.retain(|run| ran_where_pushed(run, &upstream, project_answers));
            runs
        }));
        self.reading.history = Some(CiRunHistory {
            branch: upstream.branch,
            runs: last_read,
            asked_for_run,
        });
    }
}

impl ServiceWatch {
    pub(super) fn read_ci_page_if_due(&mut self) {
        let Some((page, services)) = self.ci_page_shown() else {
            return;
        };
        let Some(services) = services else {
            self.forget_ci_page(&page.worktree);
            return;
        };
        let read = self.ci_page_reads.entry(page.worktree.clone()).or_default();
        if read.forget_outdated_details(&services) {
            let event = read.event_of(&page.worktree);
            self.outbox.push(event);
        }
        self.read_ci_history_if_due(&page, &services);
        self.read_ci_runs_if_due(&page, &services);
    }

    fn read_ci_history_if_due(&mut self, page: &ShownCiPage, services: &BranchServices) {
        let now = SystemTime::now();
        let (Some(read), Some(upstream)) = (
            self.ci_page_reads.get_mut(&page.worktree),
            services.upstream.clone(),
        ) else {
            return;
        };
        if !read.is_history_due(services, &self.pace, now) {
            return;
        }
        read.history = HistoryRead {
            asked_at: Some(now),
            is_reading: true,
        };
        let asked_for_run = services.ci_run.as_ref().map(|it| it.id.clone());
        let (page, finished) = (page.clone(), self.finished.clone());
        tokio::spawn(async move {
            let (circleci, branch) = (&page.circleci, &upstream.branch);
            let address = &page.address;
            let runs = circleci::runs_on(circleci, address, branch, HISTORY_LENGTH).await;
            let answer = HistoryAnswer {
                upstream,
                asked_for_run,
                runs,
            };
            let _watch_ended = finished.send(page.finished(CiPagePart::History(answer)));
        });
    }

    fn read_ci_runs_if_due(&mut self, page: &ShownCiPage, services: &BranchServices) {
        let now = SystemTime::now();
        let Some(read) = self.ci_page_reads.get_mut(&page.worktree) else {
            return;
        };
        for run in read.runs_to_read(services, &page.opened_runs) {
            let so_far = read.reading.details_of(&run.id);
            let run_read = read.runs.entry(run.id.clone()).or_default();
            if !run_read.is_due(&run, so_far, &self.pace, now) {
                continue;
            }
            let so_far = so_far.cloned().unwrap_or_else(|| unread_details(&run.id));
            let reads_report = run.has_failure_report();
            *run_read = RunRead {
                asked: Some((run, now)),
                is_reading: true,
            };
            let (page, finished) = (page.clone(), self.finished.clone());
            tokio::spawn(async move {
                let details =
                    read_details(&page.circleci, &page.address.runs_in, so_far, reads_report).await;
                let _watch_ended = finished.send(page.finished(CiPagePart::Run(details)));
            });
        }
    }

    /// And its branch's services, `None` where it has no runs to ask for.
    fn ci_page_shown(&self) -> Option<(ShownCiPage, Option<BranchServices>)> {
        let (project, watch, worktree) = self.worktree_showing(ServicePage::CiRuns)?;
        let page = ShownCiPage {
            project: project.to_path_buf(),
            worktree: worktree.folder.clone(),
            generation: watch.generation,
            address: CircleCiAddress {
                slug: self.repositories.circleci_slug_of(project),
                runs_in: watch.order.place.runs_tools_in().to_path_buf(),
            },
            circleci: self.tools.for_project(&watch.order.integrations).circleci?,
            opened_runs: self.panel.as_ref()?.opened_runs.clone(),
        };
        Some((page, services_with_runs(watch, worktree).cloned()))
    }

    pub(super) fn take_ci_page_part(
        &mut self,
        project: &Path,
        worktree: &Path,
        generation: u64,
        part: CiPagePart,
    ) {
        let watch = self.projects.get(project);
        let watch = watch.filter(|it| it.generation == generation);
        let answers = watch.map(|it| it.answers.clone());
        self.change_ci_page(worktree, |read| read.take(part, answers.as_deref()));
        self.read_ci_page_if_due();
    }

    /// Whether nothing the page asked for is still on its way.
    pub(super) fn has_read_ci_page(&self, worktree: &Path) -> bool {
        let read = self.ci_page_reads.get(worktree);
        read.is_some_and(|it| !it.history.is_reading && !it.runs.values().any(|it| it.is_reading))
    }

    /// Nothing read is kept, so its return does not draw the old as current.
    pub(super) fn forget_ci_page(&mut self, worktree: &Path) {
        self.change_ci_page(worktree, CiPageRead::forget_all);
    }

    /// Its list of runs is kept, so its return asks for that only when due.
    pub(super) fn forget_ci_run_details(&mut self, worktree: &Path) {
        self.change_ci_page(worktree, CiPageRead::forget_details);
    }

    fn change_ci_page(&mut self, worktree: &Path, change: impl FnOnce(&mut CiPageRead)) {
        let Some(read) = self.ci_page_reads.get_mut(worktree) else {
            return;
        };
        let before = read.reading.clone();
        change(read);
        if read.reading != before {
            self.outbox.push(read.event_of(worktree));
        }
    }
}

/// Those of a branch that was pushed, in a project on the CI service.
pub(super) fn services_with_runs<'a>(
    watch: &'a ProjectWatch,
    worktree: &ServiceWorktree,
) -> Option<&'a BranchServices> {
    let reported = watch.reported.as_ref()?;
    let is_on_service = reported.ci_service?.standing == ServiceStanding::Read;
    let services = reported.branches.get(worktree.branch.as_ref()?)?;
    (is_on_service && services.upstream.is_some()).then_some(services)
}

#[derive(Clone)]
struct ShownCiPage {
    project: PathBuf,
    worktree: PathBuf,
    generation: u64,
    address: CircleCiAddress,
    circleci: InstalledTool,
    opened_runs: Vec<String>,
}

impl ShownCiPage {
    fn finished(self, part: CiPagePart) -> Finished {
        Finished::CiPage {
            project: self.project,
            worktree: self.worktree,
            generation: self.generation,
            part,
        }
    }
}
