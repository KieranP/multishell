//! A branch's last runs, as the CI page lists them, and which of them is its
//! newest beside the one its row found at another time.

use serde::{Deserialize, Serialize};

use super::ci_run::CiRun;
use super::readings::{BranchServices, ServiceReadFailure};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CiRunHistory {
    /// By its name on the remote.
    pub branch: String,
    /// Newest first, kept through a failed read after it.
    pub runs: Vec<CiRun>,
    pub failure: Option<ServiceReadFailure>,
    /// The id of the run the branch's row had as the last read began.
    pub asked_for_run: Option<String>,
}

impl CiRunHistory {
    /// Not so once its worktree follows another branch.
    pub fn is_of(&self, services: &BranchServices) -> bool {
        let upstream = services.upstream.as_ref();
        upstream.is_some_and(|it| it.branch == self.branch)
    }

    /// Whether it was read since the row found `run`: a failed read asked for it
    /// and had no answer.
    fn answers_for(&self, run: &CiRun) -> bool {
        self.failure.is_none() && self.asked_for_run.as_ref() == Some(&run.id)
    }
}

impl BranchServices {
    /// The history's newest, unless the row has found a newer run since.
    pub fn newest_run<'a>(&'a self, history: Option<&'a CiRunHistory>) -> Option<&'a CiRun> {
        let rows_run = self.ci_run.as_ref();
        let history = history.filter(|it| it.is_of(self));
        let is_current =
            |it: &&CiRunHistory| rows_run.is_none_or(|rows_run| it.answers_for(rows_run));
        let listed = history.filter(is_current).and_then(|it| it.runs.first());
        listed.or(rows_run)
    }

    /// Every other run of the history, newest first.
    pub fn earlier_runs<'a>(&'a self, history: Option<&'a CiRunHistory>) -> Vec<&'a CiRun> {
        let newest = self.newest_run(history).map(|it| &it.id);
        let runs = history.filter(|it| it.is_of(self)).map(|it| &it.runs);
        let earlier = runs.into_iter().flatten();
        earlier.filter(|it| Some(&it.id) != newest).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::BranchUpstream;
    use crate::services::CiRunStatus;

    fn run(id: &str) -> CiRun {
        CiRun {
            id: id.to_owned(),
            branch: "feat".to_owned(),
            commit: "abc1234".to_owned(),
            subject: None,
            status: CiRunStatus::Passed,
            is_finished: true,
            created_at: None,
            repository: None,
        }
    }

    fn history(runs: &[&str], asked_for_run: Option<&str>) -> CiRunHistory {
        CiRunHistory {
            branch: "feat".to_owned(),
            runs: runs.iter().map(|it| run(it)).collect(),
            failure: None,
            asked_for_run: asked_for_run.map(str::to_owned),
        }
    }

    fn shown(rows_run: Option<&str>, history: &CiRunHistory) -> (Option<String>, Vec<String>) {
        let services = BranchServices {
            upstream: Some(BranchUpstream {
                remote: "origin".to_owned(),
                branch: "feat".to_owned(),
                tip: None,
            }),
            ci_run: rows_run.map(run),
            ..BranchServices::default()
        };
        let newest = services.newest_run(Some(history));
        let earlier = services.earlier_runs(Some(history));
        (
            newest.map(|it| it.id.clone()),
            earlier.into_iter().map(|it| it.id.clone()).collect(),
        )
    }

    fn runs(newest: &str, earlier: &[&str]) -> (Option<String>, Vec<String>) {
        let earlier = earlier.iter().map(|it| (*it).to_owned()).collect();
        (Some(newest.to_owned()), earlier)
    }

    #[test]
    fn a_list_read_for_the_rows_run_has_the_newest_though_it_names_a_later_one() {
        let history = history(&["r3", "r2", "r1"], Some("r2"));

        assert_eq!(shown(Some("r2"), &history), runs("r3", &["r2", "r1"]));
    }

    #[test]
    fn a_run_the_row_found_after_the_list_was_read_is_the_newest_over_all_it_lists() {
        let history = history(&["r2", "r1"], Some("r2"));

        assert_eq!(shown(Some("r3"), &history), runs("r3", &["r2", "r1"]));
    }

    #[test]
    fn a_failed_read_asked_for_the_rows_run_and_never_answered_so_the_rows_stays() {
        let history = CiRunHistory {
            failure: Some(ServiceReadFailure::TimedOut),
            ..history(&["r2", "r1"], Some("r3"))
        };

        assert_eq!(shown(Some("r3"), &history), runs("r3", &["r2", "r1"]));
    }

    #[test]
    fn a_row_with_no_run_takes_the_lists_newest_even_from_before_a_failed_read() {
        let read = history(&["r2", "r1"], None);
        let failed_since = CiRunHistory {
            failure: Some(ServiceReadFailure::TimedOut),
            ..read.clone()
        };

        assert_eq!(shown(None, &read), runs("r2", &["r1"]));
        assert_eq!(shown(None, &failed_since), runs("r2", &["r1"]));
    }

    #[test]
    fn an_empty_list_leaves_the_rows_run() {
        assert_eq!(
            shown(Some("r1"), &history(&[], Some("r1"))),
            runs("r1", &[])
        );
    }

    #[test]
    fn a_list_of_the_branch_followed_before_counts_for_nothing() {
        let of_another = CiRunHistory {
            branch: "other".to_owned(),
            ..history(&["r2", "r1"], Some("r1"))
        };

        assert_eq!(shown(Some("r1"), &of_another), runs("r1", &[]));
        assert_eq!(shown(None, &of_another), (None, Vec::new()));
    }
}
