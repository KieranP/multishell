//! What an update from the base says: its row's step, its question, and the
//! alert where it was refused or failed.

use multishell_daemon::worktrees::{BaseUpdateRefusal, LISTED_CHANGES};
use multishell_daemon::{ClientError, RequestFailure};
use multishell_git::UpdateMethod;

use super::{BaseUpdateStep, Question, UpdateStop};
use crate::dialogs::alert_words::{
    AlertWords, connection_dropped, failure_or_status, git_not_found,
};
use crate::projects::fetch_timed_out;
use crate::words::t;

/// The row's spinner's tooltip.
pub(crate) fn step_words(step: BaseUpdateStep) -> String {
    match step {
        BaseUpdateStep::Checking => t!("base-update-checking"),
        BaseUpdateStep::Fetching => t!("base-update-fetching"),
        BaseUpdateStep::Updating(UpdateMethod::Merge) => t!("base-update-merging-from-base"),
        BaseUpdateStep::Updating(UpdateMethod::Rebase) => t!("base-update-rebasing-onto-base"),
        BaseUpdateStep::Aborting(_) => t!("base-update-aborting"),
    }
}

/// "Rebasing · 2 conflicts", in place of the row's counts.
pub(crate) fn stop_text(stop: UpdateStop) -> String {
    let doing = match stop.method {
        UpdateMethod::Merge => t!("base-update-merging"),
        UpdateMethod::Rebase => t!("base-update-rebasing"),
    };
    if stop.conflicts == 0 {
        return doing;
    }
    t!(
        "base-update-doing-with-conflicts",
        doing = doing,
        conflicts = t!("base-update-conflicts", count = stop.conflicts)
    )
}

/// That text's tooltip.
pub(crate) fn stop_help(stop: UpdateStop) -> String {
    if stop.conflicts == 0 {
        t!(
            "base-update-unfinished-help",
            command = stop.method.continue_command()
        )
    } else {
        t!("base-update-unfinished-conflicts-help")
    }
}

/// The stop's menu item, and the button that confirms it.
pub(crate) fn abort_label(method: UpdateMethod) -> String {
    match method {
        UpdateMethod::Merge => t!("base-update-abort-merge"),
        UpdateMethod::Rebase => t!("base-update-abort-rebase"),
    }
}

pub(super) fn abort_question(method: UpdateMethod, name: &str, agent: &str) -> AlertWords {
    AlertWords::new(
        t!(
            "base-update-abort-title",
            update = in_a_sentence(method),
            name = name
        ),
        t!("base-update-abort-agent-working-message", agent = agent),
    )
}

pub(super) fn abort_skipped_alert(name: &str) -> AlertWords {
    AlertWords::new(
        t!("base-update-abort-skipped-title", name = name),
        t!("base-update-abort-skipped-message"),
    )
}

pub(super) fn question_title(method: UpdateMethod, branch: &str, base: &str) -> String {
    match method {
        UpdateMethod::Merge => t!("base-update-merge-title", branch = branch, base = base),
        UpdateMethod::Rebase => t!("base-update-rebase-title", branch = branch, base = base),
    }
}

/// Each reason that applies, a paragraph of its own.
pub(super) fn question_message(method: UpdateMethod, question: &Question) -> String {
    let pushed = question
        .rewrites_pushed_branch
        .then(|| t!("base-update-pushed-message"));
    let working = question.working_agent.as_deref().map(|agent| {
        t!(
            "base-update-agent-working-message",
            agent = agent,
            update = in_a_sentence(method)
        )
    });
    let paragraphs: Vec<String> = pushed.into_iter().chain(working).collect();
    paragraphs.join("\n\n")
}

pub(super) fn action_label(method: UpdateMethod) -> String {
    match method {
        UpdateMethod::Merge => t!("base-update-merge"),
        UpdateMethod::Rebase => t!("base-update-rebase"),
    }
}

/// "the merge" or "the rebase".
fn in_a_sentence(method: UpdateMethod) -> String {
    match method {
        UpdateMethod::Merge => t!("base-update-the-merge"),
        UpdateMethod::Rebase => t!("base-update-the-rebase"),
    }
}

pub(super) fn refusal_alert(
    refusal: &BaseUpdateRefusal,
    method: UpdateMethod,
    branch: &str,
    base: &str,
) -> AlertWords {
    match refusal {
        BaseUpdateRefusal::UnfinishedUpdate(stopped) => AlertWords::new(
            t!(
                "base-update-unfinished-title",
                branch = branch,
                update = in_a_sentence(*stopped)
            ),
            t!(
                "base-update-unfinished-message",
                command = stopped.continue_command()
            ),
        ),
        BaseUpdateRefusal::PickingCommits => AlertWords::new(
            t!("base-update-picking-title", branch = branch),
            t!("base-update-picking-message"),
        ),
        BaseUpdateRefusal::UncommittedChanges(changes) => {
            let reason = match method {
                UpdateMethod::Merge => t!("base-update-uncommitted-merge-message", base = base),
                UpdateMethod::Rebase => t!("base-update-uncommitted-rebase-message", base = base),
            };
            AlertWords::new(
                t!("base-update-uncommitted-title", branch = branch),
                format!("{reason}\n\n{}", listed_changes(changes)),
            )
        }
        BaseUpdateRefusal::BranchMoved { to } => AlertWords::new(
            t!("base-update-branch-moved-title", branch = branch),
            t!("base-update-branch-moved-message", to = to.as_str()),
        ),
        BaseUpdateRefusal::BaseChanged { to } => AlertWords::new(
            t!("base-update-base-changed-title", branch = branch),
            match to {
                Some(to) => t!("base-update-base-changed-message", base = to.as_str()),
                None => t!("base-update-base-gone-message"),
            },
        ),
    }
}

fn listed_changes(changes: &[String]) -> String {
    let mut lines: Vec<String> = changes.iter().take(LISTED_CHANGES).cloned().collect();
    let unlisted = changes.len() - lines.len();
    if unlisted > 0 {
        lines.push(t!("base-update-uncommitted-more", count = unlisted));
    }
    lines.join("\n")
}

pub(super) fn failure_alert(
    during: BaseUpdateStep,
    error: &ClientError,
    host: Option<&str>,
) -> AlertWords {
    match error {
        ClientError::Refused(RequestFailure::BaseRemoteMissing(base)) => AlertWords::new(
            t!("base-update-remote-missing-title", base = base.as_str()),
            t!("base-update-remote-missing"),
        ),
        ClientError::Refused(RequestFailure::IndexLocked(said)) => AlertWords::new(
            t!("base-update-index-locked-title"),
            format!("{}\n\n{said}", t!("base-update-index-locked")),
        ),
        ClientError::Refused(RequestFailure::NoGit) => git_not_found(host),
        ClientError::Refused(RequestFailure::RemoteTimedOut) => fetch_timed_out(),
        error => AlertWords::new(failure_title(during), failure_or_status(error)),
    }
}

/// What `host` may still do of a step it was asked for as its connection dropped, `None` for a
/// read, or a fetch the update was to follow.
pub(super) fn cut_off_alert(during: BaseUpdateStep, host: &str) -> Option<AlertWords> {
    let message = match during {
        BaseUpdateStep::Checking | BaseUpdateStep::Fetching => return None,
        BaseUpdateStep::Updating(method) => {
            t!("error-base-update-cut-off", update = in_a_sentence(method))
        }
        BaseUpdateStep::Aborting(method) => {
            t!("error-base-abort-cut-off", update = in_a_sentence(method))
        }
    };
    Some(connection_dropped(host, message))
}

fn failure_title(during: BaseUpdateStep) -> String {
    match during {
        BaseUpdateStep::Checking => t!("error-something-went-wrong"),
        BaseUpdateStep::Fetching => t!("error-fetch-failed-title"),
        BaseUpdateStep::Updating(method) | BaseUpdateStep::Aborting(method) => {
            t!("error-command-failed-title", command = method.command())
        }
    }
}

#[cfg(test)]
mod tests {
    use multishell_git::GitRefusal;

    use super::*;

    const PUSHED: &str = "The branch is on its remote. After the rebase, its next push needs \
                          --force-with-lease. Multishell does not push.";

    fn refused(refusal: BaseUpdateRefusal) -> AlertWords {
        refusal_alert(&refusal, UpdateMethod::Rebase, "feat", "origin/main")
    }

    #[test]
    fn the_question_gives_each_reason_that_applies_a_paragraph() {
        let question = Question {
            working_agent: Some("Claude Code".to_owned()),
            rewrites_pushed_branch: true,
        };

        assert_eq!(
            question_title(UpdateMethod::Rebase, "feat", "origin/main"),
            "Rebase feat onto origin/main?"
        );
        assert_eq!(
            question_message(UpdateMethod::Rebase, &question),
            format!(
                "{PUSHED}\n\nClaude Code is working in this worktree and may edit or commit \
                 during the rebase."
            )
        );
        assert_eq!(
            question_title(UpdateMethod::Merge, "feat", "origin/main"),
            "Merge origin/main into feat?"
        );
    }

    #[test]
    fn a_stop_reads_as_what_is_stopped_with_its_conflicts_counted_and_how_it_ends() {
        let stop = |method, conflicts| UpdateStop { method, conflicts };

        assert_eq!(
            stop_text(stop(UpdateMethod::Rebase, 2)),
            "Rebasing · 2 conflicts"
        );
        assert_eq!(
            stop_text(stop(UpdateMethod::Merge, 1)),
            "Merging · 1 conflict"
        );
        assert_eq!(stop_text(stop(UpdateMethod::Merge, 0)), "Merging");
        assert_eq!(
            stop_help(stop(UpdateMethod::Rebase, 2)),
            "Stopped on conflicts. The worktree's menu sends them to an agent or aborts."
        );
        assert_eq!(
            stop_help(stop(UpdateMethod::Merge, 0)),
            "Stopped with nothing unmerged. Finish it with git merge --continue, or abort it \
             from the worktree's menu."
        );
    }

    #[test]
    fn an_abort_asks_by_the_branch_and_the_agent_and_says_when_it_left_another_stop() {
        assert_eq!(abort_label(UpdateMethod::Merge), "Abort Merge");
        assert_eq!(abort_label(UpdateMethod::Rebase), "Abort Rebase");
        assert_eq!(
            abort_question(UpdateMethod::Rebase, "fix/limit", "Claude Code"),
            AlertWords::new(
                "Abort the rebase of fix/limit?".to_owned(),
                "Claude Code is working in this worktree and may be resolving its conflicts. \
                 Aborting puts the branch back where it was and throws that work away."
                    .to_owned()
            )
        );
        assert_eq!(
            abort_skipped_alert("feat").title,
            "Nothing was aborted in feat"
        );
        assert_eq!(
            step_words(BaseUpdateStep::Aborting(UpdateMethod::Merge)),
            "Putting the branch back where it was"
        );
    }

    #[test]
    fn uncommitted_changes_are_listed_up_to_twelve_and_the_rest_counted() {
        let changes: Vec<String> = (1..=14).map(|it| format!("M {it}.txt")).collect();

        let AlertWords { title, message } = refused(BaseUpdateRefusal::UncommittedChanges(changes));

        assert_eq!(title, "feat has uncommitted changes");
        assert!(
            message.starts_with(
                "Commit them, or ask the worktree's agent to, before rebasing onto origin/main. \
                 Multishell does not stash them.\n\nM 1.txt\n"
            ),
            "{message}"
        );
        assert!(message.ends_with("\nM 12.txt\nand 2 more"), "{message}");
    }

    #[test]
    fn a_stop_is_named_by_its_own_kind_and_the_command_that_finishes_it() {
        let stopped = BaseUpdateRefusal::UnfinishedUpdate(UpdateMethod::Merge);

        assert_eq!(
            refused(stopped),
            AlertWords::new(
                "feat has the merge stopped partway".to_owned(),
                "Finish it with git merge --continue, or abort it from the worktree's menu, \
                 before updating it from the base."
                    .to_owned()
            )
        );
    }

    #[test]
    fn a_branch_or_base_that_moved_is_named_with_what_it_is_now() {
        let moved = refused(BaseUpdateRefusal::BranchMoved {
            to: "other".to_owned(),
        });
        let changed = |to: Option<&str>| {
            refused(BaseUpdateRefusal::BaseChanged {
                to: to.map(str::to_owned),
            })
        };

        assert_eq!(moved.title, "feat is no longer checked out");
        assert!(
            moved.message.contains("moved to other while"),
            "{}",
            moved.message
        );
        assert_eq!(changed(None).title, "feat's base changed");
        assert!(
            changed(Some("develop"))
                .message
                .contains("updates from develop")
        );
        assert!(changed(None).message.contains("has no base to update from"));
    }

    #[test]
    fn an_update_where_git_is_missing_alerts_as_any_other_step_does_naming_its_host() {
        let no_git = ClientError::Refused(RequestFailure::NoGit);
        for host in [None, Some("build-box")] {
            let alert = failure_alert(BaseUpdateStep::Checking, &no_git, host);
            assert_eq!(alert, git_not_found(host));
        }
    }

    #[test]
    fn a_failure_is_titled_by_its_step_unless_the_app_can_say_why() {
        let update = BaseUpdateStep::Updating(UpdateMethod::Merge);
        let failed = |during, failure| failure_alert(during, &ClientError::Refused(failure), None);
        let said = || RequestFailure::Git(GitRefusal::Unanswered("fatal: no".to_owned()));

        assert_eq!(
            failed(update, said()),
            AlertWords::new("git merge failed".to_owned(), "fatal: no".to_owned())
        );
        assert_eq!(
            failed(BaseUpdateStep::Fetching, said()).title,
            "Fetch failed"
        );
        assert_eq!(
            failed(
                BaseUpdateStep::Fetching,
                RequestFailure::BaseRemoteMissing("old/main".to_owned())
            )
            .title,
            "No remote holds old/main"
        );
        assert_eq!(
            failed(BaseUpdateStep::Fetching, RequestFailure::RemoteTimedOut),
            AlertWords::new(
                "Fetch did not finish".to_owned(),
                "The remote did not answer in time, or it asked for a password. Multishell has \
                 no terminal to type one into: use an SSH key or a git credential helper."
                    .to_owned()
            )
        );
        let AlertWords { title, message } = failed(
            update,
            RequestFailure::IndexLocked("fatal: index.lock exists".to_owned()),
        );
        assert_eq!(title, "The index is locked");
        assert!(
            message.ends_with("\n\nfatal: index.lock exists"),
            "{message}"
        );
    }
}
