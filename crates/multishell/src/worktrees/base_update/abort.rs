//! Abort Merge and Abort Rebase from a stop's menu, asked first where an agent
//! works there: it may be resolving the conflicts the abort throws away.

use multishell_core::model::worktree::WorktreeId;

use gpui::{AnyWindowHandle, App, AsyncApp};
use multishell_daemon::ClientError;
use multishell_daemon::worktrees::{UpdateAbort, UpdateAbortOutcome};
use multishell_git::{UnfinishedUpdate, UpdateMethod};

use super::{BaseUpdateStep, Target, wording};
use crate::agent_launch::working_agent_in;
use crate::hosts::Hosts;
use crate::questions::{Confirmation, is_confirmed};
use crate::workspace_state::saved_workspace;

/// `method` is the stop the menu's label named.
pub(crate) fn ask_to_abort(
    worktree: &WorktreeId,
    method: UpdateMethod,
    window: AnyWindowHandle,
    cx: &mut App,
) {
    let Some(asked) = AskedAbort::of(worktree, method, cx) else {
        return;
    };
    cx.spawn(async move |cx| {
        if let Err(not_aborted) = asked.abort_asking_first(window, cx).await {
            asked.tell(not_aborted, cx);
        }
    })
    .detach();
}

#[derive(Debug)]
enum NotAborted {
    /// The stop ended, or was never of the kind the menu named.
    NotStopped,
    /// Another stop took its place and was left; `name` is the worktree's.
    AnotherStopped {
        name: String,
    },
    Failed {
        during: BaseUpdateStep,
        error: ClientError,
    },
    Busy,
    /// Cancelled, taken down with its worktree, or beeped at under another question.
    Declined,
}

struct AskedAbort {
    target: Target,
    method: UpdateMethod,
    working_agent_in: fn(&WorktreeId, &App) -> Option<String>,
}

impl AskedAbort {
    fn of(worktree: &WorktreeId, method: UpdateMethod, cx: &App) -> Option<AskedAbort> {
        let listed = saved_workspace(cx)?.worktree(worktree)?;
        Some(AskedAbort {
            target: Target::of(listed, cx)?,
            method,
            working_agent_in,
        })
    }

    async fn abort_asking_first(
        &self,
        window: AnyWindowHandle,
        cx: &mut AsyncApp,
    ) -> Result<(), NotAborted> {
        self.begin(BaseUpdateStep::Checking, cx)?;
        let read = self.read_stop(cx).await;
        self.target.end(cx);
        let stop = read?;
        let worktree = &self.target.worktree;
        if let Some(agent) = cx.update(|cx| (self.working_agent_in)(worktree, cx)) {
            let name = cx.update(|cx| self.target.name(stop.rebased_branch, cx));
            let question = wording::abort_question(self.method, &name, &agent);
            let action = wording::abort_label(self.method);
            let abort = Confirmation::AbortUpdate(worktree.clone());
            if !is_confirmed(abort, question, &action, window, cx).await {
                return Err(NotAborted::Declined);
            }
        }
        self.begin(BaseUpdateStep::Aborting(self.method), cx)?;
        let aborted = self.abort(stop.mark, cx).await;
        self.target.end(cx);
        aborted
    }

    /// The stop the menu named. The row is read again where it is not there.
    async fn read_stop(&self, cx: &mut AsyncApp) -> Result<UnfinishedUpdate, NotAborted> {
        let failed = failed_during(BaseUpdateStep::Checking);
        let stop = Hosts::client_now(self.target.host.as_deref(), cx)
            .map_err(&failed)?
            .read_unfinished_update(self.target.worktree.to_path_buf())
            .await
            .map_err(&failed)?
            .filter(|stop| stop.method == self.method);
        if stop.is_none() {
            self.target.read_again(cx).await;
        }
        stop.ok_or(NotAborted::NotStopped)
    }

    async fn abort(&self, mark: String, cx: &mut AsyncApp) -> Result<(), NotAborted> {
        let failed = failed_during(BaseUpdateStep::Aborting(self.method));
        let abort = UpdateAbort {
            worktree: self.target.worktree.to_path_buf(),
            method: self.method,
            mark,
        };
        let outcome = Hosts::client_now(self.target.host.as_deref(), cx)
            .map_err(failed_during(BaseUpdateStep::Checking))?
            .abort_update(abort)
            .await
            .map_err(&failed);
        self.target.read_again(cx).await;
        match outcome? {
            UpdateAbortOutcome::Aborted => Ok(()),
            UpdateAbortOutcome::NothingStopped => Err(NotAborted::NotStopped),
            UpdateAbortOutcome::AnotherStopped { rebased_branch } => {
                let name = cx.update(|cx| self.target.name(rebased_branch, cx));
                Err(NotAborted::AnotherStopped { name })
            }
        }
    }

    fn tell(&self, not_aborted: NotAborted, cx: &mut AsyncApp) {
        let words = match &not_aborted {
            NotAborted::NotStopped | NotAborted::Busy | NotAborted::Declined => return,
            NotAborted::AnotherStopped { name } => wording::abort_skipped_alert(name),
            NotAborted::Failed { during, error } => {
                cx.update(|cx| self.target.failure_alert(*during, error, cx))
            }
        };
        self.target.alert(&words, cx);
    }

    fn begin(&self, step: BaseUpdateStep, cx: &mut AsyncApp) -> Result<(), NotAborted> {
        self.target
            .begin(step, cx)
            .then_some(())
            .ok_or(NotAborted::Busy)
    }
}

fn failed_during(during: BaseUpdateStep) -> impl Fn(ClientError) -> NotAborted {
    move |error| NotAborted::Failed { during, error }
}

#[cfg(test)]
mod tests {
    use multishell_git::test_repository::commit_file;
    use multishell_platform::beeps_for_test;

    use super::super::tests::{Behind, behind, behind_on_a_host, until_alerted};
    use super::*;
    use crate::scratch_project::{connect_again, cut_link, git, host_not_connected, try_git};
    use crate::worktrees::{base_update_step, update_stop};

    const ABORT_REBASE: &str = "Abort Rebase";

    /// `feature` with its rebase onto main stopped on a conflict, as its row says.
    fn rebase_stopped() -> Behind {
        let mut behind = behind("from main\n");
        behind.update(UpdateMethod::Rebase).unwrap();
        assert_eq!(stop_of(&mut behind), Some(UpdateMethod::Rebase));
        behind
    }

    fn stop_of(behind: &mut Behind) -> Option<UpdateMethod> {
        let feature = behind.feature.clone();
        behind
            .scratch
            .cx
            .update(|cx| update_stop(&WorktreeId::new(&feature), cx).map(|stop| stop.method))
    }

    fn listed_branch(behind: &mut Behind) -> Option<String> {
        let feature = behind.feature.clone();
        behind.scratch.cx.update(|cx| {
            let workspace = saved_workspace(cx).unwrap();
            workspace
                .worktree(&WorktreeId::new(&feature))
                .unwrap()
                .branch
                .clone()
        })
    }

    fn asked(behind: &mut Behind, method: UpdateMethod, agent: Option<&str>) -> AskedAbort {
        let feature = behind.feature.clone();
        let asked = behind
            .scratch
            .cx
            .update(|cx| AskedAbort::of(&WorktreeId::new(&feature), method, cx).unwrap());
        AskedAbort {
            working_agent_in: match agent {
                Some(_) => |_, _| Some("Claude Code".to_owned()),
                None => |_, _| None,
            },
            ..asked
        }
    }

    fn start(behind: &mut Behind, asked: AskedAbort) -> gpui::Task<Result<(), NotAborted>> {
        let window = behind.window;
        behind
            .scratch
            .cx
            .update(|cx| cx.spawn(async move |cx| asked.abort_asking_first(window, cx).await))
    }

    #[test]
    fn an_abort_with_no_agent_at_work_asks_nothing_and_puts_the_branch_back_on_its_row() {
        let mut behind = rebase_stopped();
        assert_eq!(listed_branch(&mut behind), None);

        let asked = asked(&mut behind, UpdateMethod::Rebase, None);
        let aborting = start(&mut behind, asked);
        let aborted = behind.scratch.finish(aborting);

        assert!(aborted.is_ok(), "{aborted:?}");
        assert_eq!(stop_of(&mut behind), None);
        assert_eq!(listed_branch(&mut behind).as_deref(), Some("feature"));
        assert!(behind.is_idle());
    }

    #[test]
    fn over_a_working_agent_it_asks_by_the_branch_and_aborts_only_once_confirmed() {
        let mut behind = rebase_stopped();
        for (answer, stop) in [("Cancel", Some(UpdateMethod::Rebase)), (ABORT_REBASE, None)] {
            let first = asked(&mut behind, UpdateMethod::Rebase, Some("Claude Code"));
            let aborting = start(&mut behind, first);
            assert_eq!(behind.until_asked(), "Abort the rebase of feature?");
            behind.scratch.cx.simulate_prompt_answer(answer);
            let aborted = behind.scratch.finish(aborting);

            assert_eq!(aborted.is_ok(), stop.is_none(), "{aborted:?}");
            assert_eq!(stop_of(&mut behind), stop);
        }
    }

    #[test]
    fn an_abort_confirmed_once_its_host_has_gone_says_the_host_is_away() {
        let (mut behind, daemon) = behind_on_a_host("from main\n");
        behind.update(UpdateMethod::Rebase).unwrap();
        let (asked, window) = (
            asked(&mut behind, UpdateMethod::Rebase, Some("Claude Code")),
            behind.window,
        );
        behind.scratch.cx.update(|cx| {
            cx.spawn(async move |cx| {
                let not_aborted = asked.abort_asking_first(window, cx).await.unwrap_err();
                asked.tell(not_aborted, cx);
            })
            .detach();
        });
        behind.until_asked();

        behind.scratch.cx.update(|cx| cut_link(&daemon, cx));
        behind.scratch.cx.simulate_prompt_answer(ABORT_REBASE);

        let alerts = until_alerted(&mut behind.scratch);
        assert_eq!(alerts, [host_not_connected()]);
    }

    #[test]
    fn an_abort_confirmed_once_its_host_is_back_is_done_over_the_new_connection() {
        let (mut behind, daemon) = behind_on_a_host("from main\n");
        behind.update(UpdateMethod::Rebase).unwrap();
        let first = asked(&mut behind, UpdateMethod::Rebase, Some("Claude Code"));
        let aborting = start(&mut behind, first);
        behind.until_asked();

        let _again = behind.scratch.cx.update(|cx| {
            cut_link(&daemon, cx);
            connect_again(&daemon, cx)
        });
        behind.scratch.cx.simulate_prompt_answer(ABORT_REBASE);

        let aborted = behind.scratch.finish(aborting);
        assert!(aborted.is_ok(), "{aborted:?}");
    }

    #[test]
    fn a_second_question_while_one_stands_beeps_and_leaves_the_stop() {
        let mut behind = rebase_stopped();
        let first = asked(&mut behind, UpdateMethod::Rebase, Some("Claude Code"));
        let _first = start(&mut behind, first);
        behind.until_asked();

        let second = asked(&mut behind, UpdateMethod::Rebase, Some("Claude Code"));
        let second = start(&mut behind, second);
        let declined = behind.scratch.finish(second);

        assert!(
            matches!(declined, Err(NotAborted::Declined)),
            "{declined:?}"
        );
        assert_eq!(behind.scratch.cx.update(|cx| beeps_for_test(cx)), 1);
        assert_eq!(stop_of(&mut behind), Some(UpdateMethod::Rebase));
    }

    #[test]
    fn a_stop_that_ended_or_gave_way_to_another_while_it_was_asked_about_is_left() {
        let mut behind = rebase_stopped();
        let feature = behind.feature.clone();
        let first = asked(&mut behind, UpdateMethod::Rebase, Some("Claude Code"));
        let aborting = start(&mut behind, first);
        behind.until_asked();
        git(&feature, &["rebase", "--abort"]);
        commit_file(&feature, "more.txt", "more\n");
        try_git(&feature, &["rebase", "origin/main"]);
        behind.scratch.cx.simulate_prompt_answer(ABORT_REBASE);
        let skipped = behind.scratch.finish(aborting);

        let first = asked(&mut behind, UpdateMethod::Rebase, Some("Claude Code"));
        let aborting = start(&mut behind, first);
        behind.until_asked();
        git(&feature, &["rebase", "--abort"]);
        behind.scratch.cx.simulate_prompt_answer(ABORT_REBASE);
        let ended = behind.scratch.finish(aborting);

        assert!(
            matches!(&skipped, Err(NotAborted::AnotherStopped { name }) if name == "feature"),
            "{skipped:?}"
        );
        assert!(matches!(ended, Err(NotAborted::NotStopped)), "{ended:?}");
        assert_eq!(stop_of(&mut behind), None);
        assert_eq!(listed_branch(&mut behind).as_deref(), Some("feature"));
    }

    #[test]
    fn a_menu_a_poll_stale_that_named_the_other_kind_of_stop_aborts_nothing_and_rereads_the_row() {
        let mut behind = rebase_stopped();
        let feature = behind.feature.clone();
        git(&feature, &["rebase", "--abort"]);
        try_git(&feature, &["merge", "origin/main"]);

        let stale = asked(&mut behind, UpdateMethod::Rebase, None);
        let aborting = start(&mut behind, stale);
        let ended = behind.scratch.finish(aborting);

        assert!(matches!(ended, Err(NotAborted::NotStopped)), "{ended:?}");
        assert_eq!(stop_of(&mut behind), Some(UpdateMethod::Merge));
    }

    #[test]
    fn an_abort_git_fails_says_so_and_leaves_the_stop_and_the_row_idle() {
        let mut behind = rebase_stopped();
        let feature = behind.feature.clone();
        let record = behind.scratch.repository.join(".git/worktrees/feature");
        std::fs::write(record.join("index.lock"), "").unwrap();

        let asked = asked(&mut behind, UpdateMethod::Rebase, None);
        let aborting = start(&mut behind, asked);
        let failed = behind.scratch.finish(aborting);

        assert!(
            matches!(
                &failed,
                Err(NotAborted::Failed {
                    during: BaseUpdateStep::Aborting(UpdateMethod::Rebase),
                    error: ClientError::Refused(multishell_daemon::RequestFailure::IndexLocked(_)),
                })
            ),
            "{failed:?}"
        );
        assert_eq!(stop_of(&mut behind), Some(UpdateMethod::Rebase));
        let step = behind
            .scratch
            .cx
            .update(|cx| base_update_step(&WorktreeId::new(&feature), cx));
        assert_eq!(step, None);
    }
}
