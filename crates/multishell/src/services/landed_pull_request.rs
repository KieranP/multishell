//! When a merged pull request proves its branch landed; see
//! Docs/design/services/branch-matching.md.

use gpui::App;
use multishell_core::model::worktree::Worktree;
use multishell_daemon::{BranchServices, PullRequest, PullRequestState};

use super::of_worktree;
use crate::git_state::{merge_badge_applies, trunk_of};

/// The worktree's pull request where it shows everything its branch holds is
/// in the trunk. A removal deletes the branch with `-D` on this.
pub(crate) fn landed_pull_request<'a>(worktree: &Worktree, cx: &'a App) -> Option<&'a PullRequest> {
    // Not the usual name where no scan has found a trunk: a guess is no proof.
    let trunk = trunk_of(&worktree.project_id, cx)?;
    if !merge_badge_applies(worktree, Some(trunk)) {
        return None;
    }
    landed_in(of_worktree(worktree, cx)?, trunk)
}

fn landed_in<'a>(services: &'a BranchServices, trunk: &str) -> Option<&'a PullRequest> {
    services.pull_request.as_ref().filter(|it| {
        it.state == PullRequestState::Merged
            && it.base_branch == trunk
            && services.local_tip.as_ref() == Some(&it.head_commit)
    })
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use multishell_core::model::settings::ServiceIntegration;
    use multishell_daemon::{
        DefaultBranchName, ServiceReadFailure, ServiceReadProblem, ServiceReadSource,
    };

    use super::*;
    use crate::git_state::hear_default_branch_for_test;
    use crate::services::{hear_branch_for_test, samples};

    fn merged_at_its_tip() -> BranchServices {
        let pull_request = samples::pull_request(9, PullRequestState::Merged);
        BranchServices {
            local_tip: Some(pull_request.head_commit.clone()),
            pull_request: Some(pull_request),
            ..BranchServices::default()
        }
    }

    fn is_proof(services: &BranchServices) -> bool {
        landed_in(services, "main").is_some()
    }

    fn with_pull_request(change: impl FnOnce(&mut PullRequest)) -> BranchServices {
        let mut services = merged_at_its_tip();
        change(services.pull_request.as_mut().unwrap());
        services
    }

    #[test]
    fn a_pull_request_merged_into_the_trunk_at_the_branchs_tip_is_proof() {
        assert!(is_proof(&merged_at_its_tip()));
    }

    #[test]
    fn a_branch_with_any_other_tip_than_the_merged_head_is_not_proven_outgrown_or_not() {
        for is_pull_request_outgrown in [false, true] {
            let moved_on = BranchServices {
                local_tip: Some("def5678".to_owned()),
                is_pull_request_outgrown,
                ..merged_at_its_tip()
            };
            assert!(!is_proof(&moved_on));
        }
        let unread_tip = BranchServices {
            local_tip: None,
            ..merged_at_its_tip()
        };
        assert!(!is_proof(&unread_tip));
    }

    #[test]
    fn one_merged_into_another_branch_than_the_trunk_is_no_proof() {
        assert!(!is_proof(&with_pull_request(
            |it| it.base_branch = "stack".to_owned()
        )));
    }

    #[test]
    fn one_open_draft_or_closed_unmerged_is_no_proof() {
        use PullRequestState::{Closed, Draft, Open};
        for state in [Open, Draft, Closed] {
            assert!(!is_proof(&with_pull_request(|it| it.state = state)));
        }
    }

    #[test]
    fn a_merge_stays_proof_when_a_later_read_of_the_pull_requests_fails() {
        let after_failure = BranchServices {
            read_problem: Some(ServiceReadProblem {
                source: ServiceReadSource::PullRequests,
                integration: ServiceIntegration::GitHub,
                failure: ServiceReadFailure::Said("error connecting".to_owned()),
                answer_age: Some(Duration::from_secs(60)),
            }),
            ..merged_at_its_tip()
        };

        assert!(is_proof(&after_failure));
    }

    #[test]
    fn nothing_is_proven_before_the_services_and_the_trunk_are_read_nor_of_the_trunk_itself() {
        let project = PathBuf::from("/code/widgets");
        let mut feat = Worktree::new(Path::new("/code/feat"), project.clone(), "a".to_owned());
        feat.branch = Some("feat".to_owned());
        let mut main = feat.clone();
        main.branch = Some("main".to_owned());
        let cx = gpui::TestAppContext::single();
        cx.update(|cx| {
            let is_proven =
                |worktree: &Worktree, cx: &App| landed_pull_request(worktree, cx).is_some();
            assert!(!is_proven(&feat, cx));
            hear_branch_for_test(&feat, merged_at_its_tip(), cx);
            assert!(!is_proven(&feat, cx));
            let trunk = DefaultBranchName {
                short_name: "origin/main".to_owned(),
                name_without_remote: "main".to_owned(),
            };
            hear_default_branch_for_test(project, Some(trunk), cx);
            assert!(is_proven(&feat, cx));
            hear_branch_for_test(&main, merged_at_its_tip(), cx);
            assert!(!is_proven(&main, cx));
        });
    }
}
