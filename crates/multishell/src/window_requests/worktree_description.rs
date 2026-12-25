//! The helper's JSON of a worktree: its line in `worktrees list`, and what
//! `worktrees show` adds of git, its stage and its services.

use multishell_core::model::settings::ServiceIntegration;
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::model::worktree::Worktree;
use multishell_core::shared::utc_time::UtcTime;
use multishell_daemon::control::control_id;
use multishell_git::{MergeState, UpdateMethod, WorktreeStatus};
use multishell_services::{BranchServices, CiRun, PullRequest};
use serde_json::{Value, json};

use crate::git_state::status_summary;
use crate::worktrees::{BaseUpdateStep, UpdateStop, WorktreeStage, WorktreeTabs, display_name};

/// One line of `worktrees list`.
pub(super) fn worktree_entry(
    workspace: &SavedWorkspace,
    worktree: &Worktree,
    tabs: WorktreeTabs,
    is_busy: bool,
) -> Value {
    let path = worktree.id().display().to_string();
    let mut entry = json!({
        "id": control_id::worktree(worktree.id()),
        "project": control_id::project(&worktree.project_id),
        "name": display_name(workspace, worktree),
        "path": path,
        "isPrimary": worktree.is_primary,
        "isInView": tabs.is_in_view,
        "isBusy": is_busy,
        "tabCount": tabs.tab_count,
    });
    if let Some(branch) = &worktree.branch {
        entry["branch"] = json!(branch);
    }
    if let Some(state) = tabs.state {
        entry["state"] = json!(state.word());
    }
    entry
}

/// What `worktrees show` adds of git's state to the list line.
pub(super) struct GitDescription<'a> {
    pub(super) status: Option<&'a WorktreeStatus>,
    /// Read for this answer; `false` where git failed or the worktree is busy,
    /// `status` then being the last read.
    pub(super) is_status_fresh: bool,
    pub(super) merge: Option<&'a MergeState>,
    /// Seconds since the epoch.
    pub(super) last_commit: Option<i64>,
    pub(super) stop: Option<UpdateStop>,
    pub(super) base_update_step: Option<BaseUpdateStep>,
    /// What its row's pull request and run are, `None` before they are known.
    pub(super) services: Option<&'a BranchServices>,
}

/// `worktrees show`'s answer: the list line, the port
/// its shells get, its git state and any stage under way or failed.
pub(super) fn worktree_description(
    entry: Value,
    port: Option<u16>,
    stage: Option<&WorktreeStage>,
    git: &GitDescription,
) -> Value {
    let mut description = entry;
    if let Some(port) = port {
        description["port"] = json!(port);
    }
    if let Some(status) = git.status {
        description["status"] = status_record(status, git.stop);
    }
    description["isStatusFresh"] = json!(git.is_status_fresh);
    description["merge"] = json!(match git.merge {
        Some(MergeState::Merged { .. }) => "merged",
        Some(MergeState::Unmerged) => "unmerged",
        None => "unknown",
    });
    if let Some(MergeState::Merged { into, .. }) = git.merge {
        description["mergedInto"] = json!(into);
    }
    if let Some(seconds) = git.last_commit.and_then(|it| u64::try_from(it).ok()) {
        description["lastCommit"] = json!(UtcTime::from_unix_seconds(seconds).iso_8601());
    }
    if let Some(stage) = stage {
        description["operation"] = operation_record(stage);
    }
    if let Some(step) = git.base_update_step {
        description["baseUpdateStep"] = json!(base_update_step_word(step));
    }
    if let Some(services) = git.services {
        if let Some(pull_request) = &services.pull_request {
            let is_outgrown = services.is_pull_request_outgrown;
            description["pullRequest"] = pull_request_record(pull_request, is_outgrown);
        }
        if let Some(run) = &services.ci_run {
            description["ci"] = ci_run_record(run);
        }
    }
    description
}

fn base_update_step_word(step: BaseUpdateStep) -> &'static str {
    match step {
        BaseUpdateStep::Checking => "checking",
        BaseUpdateStep::Fetching => "fetching",
        BaseUpdateStep::Updating(UpdateMethod::Merge) => "merging",
        BaseUpdateStep::Updating(UpdateMethod::Rebase) => "rebasing",
        BaseUpdateStep::Aborting(_) => "aborting",
    }
}

/// The counts the row's badge reads, the words for them, and a stop there.
fn status_record(status: &WorktreeStatus, stop: Option<UpdateStop>) -> Value {
    let mut record = json!({
        "changedFiles": status.changed_files,
        "insertions": status.insertions,
        "deletions": status.deletions,
        "unscoredFiles": status.unscored_files,
        "ahead": status.ahead,
        "behind": status.behind,
        "summary": status_summary(status),
    });
    if let Some(branch) = &status.branch {
        record["branch"] = json!(branch);
    }
    if let Some(stop) = stop {
        record["unfinishedUpdate"] = json!({
            "conflicts": stop.conflicts,
            "method": stop.method.subcommand(),
        });
    }
    record
}

/// The `operation` of `worktrees show`.
fn operation_record(stage: &WorktreeStage) -> Value {
    let mut record = json!({
        "stage": stage.stage.wire_name(),
        "isRunning": stage.failure.is_none(),
        "didTimeOut": stage.failure.as_ref().is_some_and(|it| it.did_time_out()),
    });
    if let Some(failure) = &stage.failure {
        record["failure"] = json!(failure.said());
    }
    record
}

/// The pull request `worktrees show` prints.
fn pull_request_record(pull_request: &PullRequest, is_outgrown: bool) -> Value {
    let mut record = json!({
        "autoMergesWhenReady": pull_request.auto_merges_when_ready,
        "integration": ServiceIntegration::GitHub,
        "isOutgrown": is_outgrown,
        "number": pull_request.number,
        "review": pull_request.review.word(),
        "state": pull_request.state.word(),
        "title": pull_request.title,
        "url": pull_request.url,
    });
    if let Some(blocker) = pull_request.blocker {
        record["blocker"] = json!(blocker.word());
    }
    record
}

/// The branch's newest run, as `worktrees show` prints it.
fn ci_run_record(run: &CiRun) -> Value {
    json!({
        "branch": run.branch,
        "commit": run.commit,
        "integration": ServiceIntegration::CircleCi,
        "status": run.status.word(),
    })
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use multishell_core::model::project::{Project, ProjectId};
    use multishell_core::model::session::TerminalSession;
    use multishell_core::model::tabs::{PaneNode, TabGroup, TerminalTab};
    use multishell_core::shared::layout::SplitAxis;
    use multishell_daemon::SessionState;
    use multishell_daemon::control::pretty_json;
    use multishell_services::{
        CiRunStatus, PullRequestBlocker, PullRequestReview, PullRequestState,
    };

    use super::*;
    use crate::services::samples;
    use crate::worktrees::{Stage, StageFailure, tabs_by_worktree};

    #[test]
    fn a_worktree_is_listed_with_its_fields_and_no_branch_when_detached() {
        let mut worktree = Worktree::new(
            Path::new("/code/widgets-worktrees/feat"),
            ProjectId::new("/code/widgets"),
            "abc1234def".to_owned(),
        );
        let mut workspace = SavedWorkspace::default();
        workspace
            .custom_worktree_names
            .insert(worktree.id().clone(), "Login".to_owned());
        let tabs = WorktreeTabs {
            tab_count: 2,
            terminal_count: 3,
            state: Some(SessionState::Waiting),
            is_in_view: true,
        };

        let detached = worktree_entry(&workspace, &worktree, tabs, false);
        worktree.branch = Some("feat".to_owned());
        let on_branch = worktree_entry(&workspace, &worktree, WorktreeTabs::default(), true);

        assert_eq!(
            pretty_json(&detached).unwrap(),
            format!(
                "{{\n  \"id\" : \"{}\",\n  \"isBusy\" : false,\n  \"isInView\" : true,\n  \
                 \"isPrimary\" : false,\n  \"name\" : \"Login\",\n  \
                 \"path\" : \"/code/widgets-worktrees/feat\",\n  \"project\" : \"{}\",\n  \
                 \"state\" : \"attention\",\n  \"tabCount\" : 2\n}}",
                control_id::worktree("/code/widgets-worktrees/feat"),
                control_id::project("/code/widgets"),
            )
        );
        assert_eq!(on_branch["branch"], "feat");
        assert!(on_branch.get("state").is_none());
    }

    #[test]
    fn a_split_tab_is_one_tab_to_the_helper() {
        let project = Project::new(Path::new("/code/widgets"));
        let worktree = Worktree::new(project.folder(), project.id().clone(), "a".to_owned());
        let id = worktree.id().clone();
        let sessions =
            [1, 2].map(|_| TerminalSession::new(id.clone(), id.to_path_buf(), String::new()));
        let mut group = TabGroup::new(id.clone());
        let panes = sessions.iter().map(|it| PaneNode::Terminal(it.id));
        let root = PaneNode::split(SplitAxis::Horizontal, panes.collect());
        let tab = TerminalTab::new(id.clone(), group.id, root, sessions[0].id);
        group.tab_order.push(tab.id);
        let workspace = SavedWorkspace {
            projects: vec![project],
            worktrees: vec![worktree.clone()],
            sessions: sessions.to_vec(),
            tabs: vec![tab],
            tab_groups: vec![group],
            ..SavedWorkspace::default()
        };

        let tabs = tabs_by_worktree(&workspace, None, |_, _| None)[&id];

        assert_eq!(
            worktree_entry(&workspace, &worktree, tabs, false)["tabCount"],
            1
        );
    }

    #[test]
    fn a_description_carries_the_status_merge_and_last_commit_beside_the_list_line() {
        let status = WorktreeStatus {
            branch: Some("feat".to_owned()),
            changed_files: 1,
            insertions: 4,
            deletions: 2,
            ..WorktreeStatus::default()
        };
        let merged = MergeState::Merged {
            evidence: multishell_git::MergeEvidence::Ancestor,
            into: "origin/main".to_owned(),
        };
        let git = GitDescription {
            status: Some(&status),
            is_status_fresh: true,
            merge: Some(&merged),
            last_commit: Some(1_700_000_000),
            stop: None,
            base_update_step: None,
            services: None,
        };

        let described = worktree_description(json!({"id": "w"}), Some(3000), None, &git);

        assert_eq!(
            pretty_json(&described).unwrap(),
            "{\n  \"id\" : \"w\",\n  \"isStatusFresh\" : true,\n  \
             \"lastCommit\" : \"2023-11-14T22:13:20Z\",\n  \"merge\" : \"merged\",\n  \
             \"mergedInto\" : \"origin/main\",\n  \"port\" : 3000,\n  \"status\" : {\n    \
             \"ahead\" : 0,\n    \"behind\" : 0,\n    \"branch\" : \"feat\",\n    \
             \"changedFiles\" : 1,\n    \"deletions\" : 2,\n    \"insertions\" : 4,\n    \
             \"summary\" : \"+4 −2\",\n    \"unscoredFiles\" : 0\n  }\n}"
        );
        let unread = GitDescription {
            status: None,
            is_status_fresh: false,
            merge: None,
            last_commit: None,
            stop: None,
            base_update_step: None,
            services: None,
        };
        let described = worktree_description(json!({}), None, None, &unread);
        assert_eq!(described["merge"], "unknown");
        assert!(described.get("status").is_none());
    }

    #[test]
    fn a_description_carries_a_stop_with_its_conflict_count_and_the_step_under_way() {
        use multishell_git::UpdateMethod::{Merge, Rebase};

        let status = WorktreeStatus::default();
        let described = |stop, base_update_step| {
            let git = GitDescription {
                status: Some(&status),
                is_status_fresh: true,
                merge: None,
                last_commit: None,
                stop,
                base_update_step,
                services: None,
            };
            worktree_description(json!({}), None, None, &git)
        };
        let stop = UpdateStop {
            method: Rebase,
            conflicts: 2,
        };

        let stopped = described(Some(stop), None);
        assert_eq!(
            stopped["status"]["unfinishedUpdate"],
            json!({"conflicts": 2, "method": "rebase"})
        );
        assert!(stopped.get("baseUpdateStep").is_none());
        let idle = described(None, None);
        assert!(idle["status"].get("unfinishedUpdate").is_none());
        for (step, word) in [
            (BaseUpdateStep::Checking, "checking"),
            (BaseUpdateStep::Fetching, "fetching"),
            (BaseUpdateStep::Updating(Merge), "merging"),
            (BaseUpdateStep::Updating(Rebase), "rebasing"),
            (BaseUpdateStep::Aborting(Rebase), "aborting"),
        ] {
            assert_eq!(described(None, Some(step))["baseUpdateStep"], word);
        }
    }

    #[test]
    fn a_failed_stage_is_described_as_stopped_with_what_it_said() {
        let stage = WorktreeStage::new(
            ProjectId::new("/code/widgets"),
            "feat",
            Stage::PreDeleteHook,
            Some(StageFailure::PreDeleteHook {
                did_finish: false,
                said: "still building".to_owned(),
            }),
        );

        assert_eq!(
            operation_record(&stage),
            json!({
                "stage": "preDeleteHook",
                "isRunning": false,
                "didTimeOut": true,
                "failure": "still building",
            })
        );
    }

    #[test]
    fn a_pull_request_and_a_run_are_described_in_the_helpers_words() {
        let pull_request = PullRequest {
            review: PullRequestReview::ChangesRequested,
            blocker: Some(PullRequestBlocker::BehindBase),
            ..samples::pull_request(7, PullRequestState::Draft)
        };
        let run = samples::ci_run("abc1234", CiRunStatus::OnHold);

        assert_eq!(
            pull_request_record(&pull_request, true),
            json!({
                "autoMergesWhenReady": false,
                "blocker": "behind-base",
                "integration": "github",
                "isOutgrown": true,
                "number": 7,
                "review": "changes-requested",
                "state": "draft",
                "title": "Read runs",
                "url": "https://github.com/octocat/app/pull/7",
            })
        );
        assert_eq!(
            ci_run_record(&run),
            json!({
                "branch": "feat",
                "commit": "abc1234",
                "integration": "circleci",
                "status": "on-hold",
            })
        );
    }
}
