//! `worktrees update`: an update from the base as its menu runs it, what the
//! menu would ask about refused unless the order's flags go past it.

use gpui::{App, AsyncApp};
use multishell_daemon::control::{ControlRefusal, WorktreeControlId, WorktreeUpdateOrder};
use multishell_daemon::worktrees::BaseUpdateRefusal;
use multishell_daemon::{ClientError, RequestFailure};

use super::{
    AskedUpdate, BaseUpdateStep, ConflictTab, Consent, EndedUpdate, NotUpdated, Question, Target,
    wording,
};
use crate::hosts::Hosts;
use crate::workspace_state::saved_workspace;
use crate::worktrees::{base_update_step, stage_of, worktree_with_control_id};

/// `is_withdrawn` is asked after the fetch and before git writes. Conflicts the
/// project sends on that opened no tab are refused in that alert's words.
pub(crate) async fn update_on_request(
    order: &WorktreeUpdateOrder,
    is_withdrawn: &dyn Fn() -> bool,
    cx: &mut AsyncApp,
) -> Result<EndedUpdate, ControlRefusal> {
    let id = &order.worktree;
    let no_worktree = || ControlRefusal::NoWorktree { id: id.clone() };
    let target = relisted_if_detached(id, cx).await.ok_or_else(no_worktree)?;
    if !cx.update(|cx| target.is_listed(cx)) {
        return Err(no_worktree());
    }
    if let Some(refusal) = cx.update(|cx| busy_refusal(&target, id, cx)) {
        return Err(refusal);
    }
    let Some(asked) = cx.update(|cx| AskedUpdate::of(&target.worktree, order.method, cx)) else {
        return Err(refusal_without_a_base(&target, id, cx).await);
    };
    let consent = Consent {
        over_working_agent: order.force,
        rewriting_pushed_branch: order.allows_rewriting_pushed_branch,
    };
    match asked.update_within(consent, is_withdrawn, cx).await {
        Ok(EndedUpdate {
            conflict_tab: ConflictTab::NotOpened(words),
            ..
        }) => Err(words.into()),
        Ok(ended) => Ok(ended),
        Err(_) if !cx.update(|cx| target.is_listed(cx)) => Err(no_worktree()),
        Err(not_updated) => {
            Err(cx.update(|cx| asked.control_refusal(&not_updated, consent, id, cx)))
        }
    }
}

/// A rebase that just ended leaves the branch off the list until its next read,
/// which would refuse the update as having no base.
async fn relisted_if_detached(id: &WorktreeControlId, cx: &mut AsyncApp) -> Option<Target> {
    let (target, is_detached) = cx.update(|cx| {
        let listed = worktree_with_control_id(saved_workspace(cx)?, id)?;
        Some((Target::of(listed, cx)?, listed.is_detached()))
    })?;
    if is_detached {
        target.read_again(cx).await;
    }
    Some(target)
}

fn busy_refusal(target: &Target, id: &WorktreeControlId, cx: &App) -> Option<ControlRefusal> {
    let id = id.to_owned();
    if stage_of(&target.worktree, cx).is_some() {
        return Some(ControlRefusal::WorktreeNotReady { id });
    }
    base_update_step(&target.worktree, cx).map(|_| ControlRefusal::UpdateUnderWay { id })
}

/// A stopped rebase detaches the branch, which offers no base, so it is named.
async fn refusal_without_a_base(
    target: &Target,
    id: &WorktreeControlId,
    cx: &mut AsyncApp,
) -> ControlRefusal {
    let stop = match Hosts::client_now(target.host.as_deref(), cx) {
        Ok(client) => {
            client
                .read_unfinished_update(target.worktree.to_path_buf())
                .await
        }
        Err(error) => Err(error),
    };
    let id = id.to_owned();
    match stop {
        Ok(Some(stop)) => ControlRefusal::UnfinishedUpdate {
            id,
            method: stop.method,
        },
        Ok(None) => ControlRefusal::BaseUpdateUnavailable { id },
        Err(error) => cx.update(|cx| failure_refusal(target, BaseUpdateStep::Checking, &error, cx)),
    }
}

impl AskedUpdate {
    /// Checked before the fetch too, so a refusal costs no network.
    async fn update_within(
        &self,
        consent: Consent,
        is_withdrawn: &dyn Fn() -> bool,
        cx: &mut AsyncApp,
    ) -> Result<EndedUpdate, NotUpdated> {
        let (base_ref, question) = self.check_first(cx).await?;
        if question.exceeds(consent) {
            return Err(NotUpdated::Asks(question));
        }
        self.update(&base_ref, consent, is_withdrawn, cx).await
    }

    /// As data a script can read where there is a case for it, else the menu's alert.
    fn control_refusal(
        &self,
        not_updated: &NotUpdated,
        consent: Consent,
        id: &WorktreeControlId,
        cx: &App,
    ) -> ControlRefusal {
        match not_updated {
            NotUpdated::Asks(question) => question_refusal(question, consent, id),
            NotUpdated::Refused(refusal) => self.refusal_as_data(refusal, id),
            NotUpdated::Failed { during, error } => {
                failure_refusal(&self.target, *during, error, cx)
            }
            NotUpdated::Busy => busy_refusal(&self.target, id, cx)
                .unwrap_or_else(|| ControlRefusal::UpdateUnderWay { id: id.to_owned() }),
            NotUpdated::Gone => ControlRefusal::NoWorktree { id: id.to_owned() },
            NotUpdated::Declined | NotUpdated::Withdrawn => {
                ControlRefusal::WorktreeNotReady { id: id.to_owned() }
            }
        }
    }

    fn refusal_as_data(
        &self,
        refusal: &BaseUpdateRefusal,
        id: &WorktreeControlId,
    ) -> ControlRefusal {
        let id = id.to_owned();
        match refusal {
            BaseUpdateRefusal::UnfinishedUpdate(method) => ControlRefusal::UnfinishedUpdate {
                id,
                method: *method,
            },
            BaseUpdateRefusal::PickingCommits => ControlRefusal::PickingCommits { id },
            BaseUpdateRefusal::UncommittedChanges(changes) => ControlRefusal::UncommittedChanges {
                id,
                changes: changes.clone(),
            },
            BaseUpdateRefusal::BranchMoved { .. } | BaseUpdateRefusal::BaseChanged { .. } => {
                wording::refusal_alert(refusal, self.method, &self.branch, &self.base).into()
            }
        }
    }
}

/// The reason the flags did not go past: a working agent, else a pushed branch.
fn question_refusal(
    question: &Question,
    consent: Consent,
    id: &WorktreeControlId,
) -> ControlRefusal {
    if question.working_agent.is_some() && !consent.over_working_agent {
        ControlRefusal::AgentWorking {}
    } else {
        ControlRefusal::RewritesPushedBranch { id: id.to_owned() }
    }
}

fn failure_refusal(
    target: &Target,
    during: BaseUpdateStep,
    error: &ClientError,
    cx: &App,
) -> ControlRefusal {
    match error {
        ClientError::Refused(RequestFailure::NoGit) => ControlRefusal::GitNotFound {},
        error => target.failure_alert(during, error, cx).into(),
    }
}

#[cfg(test)]
mod tests {
    use multishell_core::model::project::ProjectId;
    use multishell_core::model::worktree::WorktreeId;
    use std::cell::RefCell;

    use multishell_daemon::control::control_id;
    use multishell_daemon::worktrees::BaseUpdateOutcome;
    use multishell_git::UpdateMethod;

    use super::super::tests::{Behind, behind, behind_on_a_host};
    use super::*;
    use crate::scratch_project::{cut_link, git, host_not_connected, try_git};
    use crate::worktrees::{Stage, begin_stage_for_test, set_base_update_step_for_test};

    fn id_of(worktree: &WorktreeId) -> WorktreeControlId {
        control_id::worktree(worktree)
    }

    fn order(worktree: &WorktreeId, method: UpdateMethod) -> WorktreeUpdateOrder {
        WorktreeUpdateOrder {
            worktree: id_of(worktree),
            method,
            force: false,
            allows_rewriting_pushed_branch: false,
        }
    }

    fn answer(
        behind: &mut Behind,
        order: WorktreeUpdateOrder,
        is_withdrawn: impl Fn() -> bool + 'static,
    ) -> Result<BaseUpdateOutcome, ControlRefusal> {
        let updating = behind.scratch.cx.update(|cx| {
            cx.spawn(async move |cx| update_on_request(&order, &is_withdrawn, cx).await)
        });
        let answer = behind.scratch.finish(updating);
        assert!(!behind.scratch.cx.has_pending_prompt());
        answer.map(|ended| ended.outcome)
    }

    fn update(
        behind: &mut Behind,
        method: UpdateMethod,
    ) -> Result<BaseUpdateOutcome, ControlRefusal> {
        let order = order(&WorktreeId::new(&behind.feature), method);
        answer(behind, order, || false)
    }

    fn stopped_on_shared() -> Result<BaseUpdateOutcome, ControlRefusal> {
        Ok(BaseUpdateOutcome::Stopped {
            conflicted_paths: vec!["shared.txt".to_owned()],
        })
    }

    #[test]
    fn an_update_fetches_and_takes_in_the_base_with_no_question() {
        let mut behind = behind("from feature\n");

        let updated = update(&mut behind, UpdateMethod::Merge);

        assert_eq!(updated, Ok(BaseUpdateOutcome::Updated));
        assert!(behind.has_taken_in_main());
        assert!(behind.is_idle());
    }

    #[test]
    fn a_rebase_of_a_pushed_branch_is_refused_unless_it_may_rewrite_it() {
        let mut behind = behind("from feature\n");
        let feature = behind.feature.clone();
        git(&feature, &["push", "-q", "origin", "feature"]);
        let forced = WorktreeUpdateOrder {
            force: true,
            ..order(&WorktreeId::new(&feature), UpdateMethod::Rebase)
        };
        let rewriting = WorktreeUpdateOrder {
            allows_rewriting_pushed_branch: true,
            ..order(&WorktreeId::new(&feature), UpdateMethod::Rebase)
        };
        let id = id_of(&WorktreeId::new(&feature));

        let refused = answer(&mut behind, forced, || false);
        assert_eq!(refused, Err(ControlRefusal::RewritesPushedBranch { id }));
        assert!(!behind.has_taken_in_main());

        let updated = answer(&mut behind, rewriting, || false);
        assert_eq!(updated, Ok(BaseUpdateOutcome::Updated));
        assert!(behind.has_taken_in_main());
    }

    #[test]
    fn a_stop_answers_with_its_paths_and_the_next_update_is_refused_naming_it() {
        let mut behind = behind("from main\n");
        let id = id_of(&WorktreeId::new(&behind.feature));

        let stopped = update(&mut behind, UpdateMethod::Rebase);
        let refused = update(&mut behind, UpdateMethod::Merge);

        assert_eq!(stopped, stopped_on_shared());
        let method = UpdateMethod::Rebase;
        assert_eq!(
            refused,
            Err(ControlRefusal::UnfinishedUpdate { id, method })
        );
    }

    #[test]
    fn a_stop_whose_conflict_tab_did_not_open_is_refused_in_that_alerts_words() {
        let mut behind = behind("from main\n");
        behind.scratch.cx.update(|cx| {
            crate::workspace_state::change(cx, |store| {
                store.set_preferred_agent(Some("codex"));
                store.set_sends_conflicts_to_preferred_agent(true);
            });
        });

        let refused = update(&mut behind, UpdateMethod::Merge);

        assert!(
            matches!(
                &refused,
                Err(ControlRefusal::Alert { message, .. })
                    if message.contains("this account has no home directory")
            ),
            "{refused:?}"
        );
    }

    #[test]
    fn an_update_just_after_a_rebase_ended_reads_the_branch_again() {
        let mut behind = behind("from main\n");
        update(&mut behind, UpdateMethod::Rebase).unwrap();
        git(&behind.feature, &["rebase", "--abort"]);

        let stopped = update(&mut behind, UpdateMethod::Merge);

        assert_eq!(stopped, stopped_on_shared());
    }

    #[test]
    fn a_stopped_merge_or_cherry_pick_is_named_where_the_branch_is_still_checked_out() {
        let mut behind = behind("from main\n");
        let (feature, id) = (
            behind.feature.clone(),
            id_of(&WorktreeId::new(&behind.feature)),
        );
        git(&feature, &["fetch", "-q", "origin"]);

        try_git(&feature, &["merge", "origin/main"]);
        let over_merge = update(&mut behind, UpdateMethod::Merge);
        git(&feature, &["merge", "--abort"]);
        try_git(&feature, &["cherry-pick", "origin/main"]);
        let over_pick = update(&mut behind, UpdateMethod::Merge);

        assert_eq!(
            over_merge,
            Err(ControlRefusal::UnfinishedUpdate {
                id: id.clone(),
                method: UpdateMethod::Merge
            })
        );
        assert_eq!(over_pick, Err(ControlRefusal::PickingCommits { id }));
    }

    #[test]
    fn changes_are_refused_as_data_whether_there_before_the_fetch_or_made_during_it() {
        let mut behind = behind("from feature\n");
        let (feature, id) = (
            behind.feature.clone(),
            id_of(&WorktreeId::new(&behind.feature)),
        );
        let notes = feature.join("agent-notes.md");
        let refusal = Err(ControlRefusal::UncommittedChanges {
            id,
            changes: vec!["? agent-notes.md".to_owned()],
        });

        let order = order(&WorktreeId::new(&feature), UpdateMethod::Merge);
        let edited = notes.clone();
        let during = answer(&mut behind, order, move || {
            std::fs::write(&edited, "edit\n").unwrap();
            false
        });
        assert_eq!(during, refusal);

        let before = update(&mut behind, UpdateMethod::Merge);
        assert_eq!(before, refusal);
        assert!(!behind.has_taken_in_main());
    }

    #[test]
    fn a_helper_that_hung_up_during_the_fetch_or_the_checks_after_it_leaves_the_branch_alone() {
        for hung_up in [vec![true], vec![false, true]] {
            let mut behind = behind("from feature\n");
            let order = order(&WorktreeId::new(&behind.feature), UpdateMethod::Merge);
            let answers = RefCell::new(hung_up.into_iter());

            let refused = answer(&mut behind, order, move || {
                answers.borrow_mut().next().unwrap()
            });

            assert!(refused.is_err(), "{refused:?}");
            assert!(!behind.has_taken_in_main());
            assert!(behind.is_idle());
        }
    }

    #[test]
    fn the_default_branch_itself_has_no_base_to_update_from() {
        let mut behind = behind("from feature\n");
        let repository = WorktreeId::new(&behind.scratch.repository);

        let refused = answer(&mut behind, order(&repository, UpdateMethod::Merge), || {
            false
        });

        let id = id_of(&repository);
        assert_eq!(refused, Err(ControlRefusal::BaseUpdateUnavailable { id }));
    }

    #[test]
    fn a_worktree_not_listed_mid_stage_or_mid_update_is_refused_for_that() {
        let mut behind = behind("from feature\n");
        let feature = WorktreeId::new(&behind.feature);
        let id = id_of(&feature);
        let project = ProjectId::new(&behind.scratch.repository);
        let gone = WorktreeUpdateOrder {
            worktree: "w-00000000".into(),
            ..order(&feature, UpdateMethod::Merge)
        };
        assert_eq!(
            answer(&mut behind, gone, || false),
            Err(ControlRefusal::NoWorktree {
                id: "w-00000000".into()
            })
        );

        let step = |step, behind: &mut Behind| {
            let feature = feature.clone();
            behind
                .scratch
                .cx
                .update(|cx| set_base_update_step_for_test(&feature, step, cx));
        };
        step(Some(BaseUpdateStep::Fetching), &mut behind);
        let under_way = update(&mut behind, UpdateMethod::Merge);
        step(None, &mut behind);
        assert_eq!(
            under_way,
            Err(ControlRefusal::UpdateUnderWay { id: id.clone() })
        );

        behind.scratch.cx.update(|cx| {
            begin_stage_for_test(&feature, &project, "feature", Stage::PreDeleteHook, cx);
        });
        let removing = update(&mut behind, UpdateMethod::Merge);
        assert_eq!(removing, Err(ControlRefusal::WorktreeNotReady { id }));
    }

    #[test]
    fn a_fetch_that_fails_is_refused_in_the_menus_alerts_words() {
        let mut behind = behind("from feature\n");
        let origin = behind.scratch.root.join("origin.git");
        std::fs::rename(&origin, behind.scratch.root.join("elsewhere.git")).unwrap();

        let refused = update(&mut behind, UpdateMethod::Merge);

        assert!(
            matches!(
                &refused,
                Err(ControlRefusal::Alert { title, message })
                    if title == "Fetch failed" && message.contains("origin.git")
            ),
            "{refused:?}"
        );
        assert!(behind.is_idle());
    }

    #[test]
    fn each_flag_goes_past_its_own_question_and_the_agent_is_named_before_the_push() {
        let question = Question {
            working_agent: Some("Codex".to_owned()),
            rewrites_pushed_branch: true,
        };
        let id: WorktreeControlId = "w-1".into();
        let refusal = |over_working_agent, rewriting_pushed_branch| {
            let consent = Consent {
                over_working_agent,
                rewriting_pushed_branch,
            };
            question_refusal(&question, consent, &id)
        };

        assert_eq!(refusal(false, false), ControlRefusal::AgentWorking {});
        assert_eq!(refusal(false, true), ControlRefusal::AgentWorking {});
        assert_eq!(
            refusal(true, false),
            ControlRefusal::RewritesPushedBranch { id: id.clone() }
        );
    }

    #[test]
    fn a_host_with_no_git_is_refused_by_name() {
        let error = ClientError::Refused(RequestFailure::NoGit);
        let behind = behind("landed\n");
        let feature = behind.feature.clone();

        let refusal = behind.scratch.cx.update(|cx| {
            let listed = saved_workspace(cx)
                .unwrap()
                .worktree(&WorktreeId::new(feature))
                .unwrap();
            let target = Target::of(listed, cx).unwrap();
            failure_refusal(&target, BaseUpdateStep::Checking, &error, cx)
        });

        assert_eq!(refusal, ControlRefusal::GitNotFound {});
    }

    #[test]
    fn an_update_is_refused_as_its_host_is_away_with_a_base_or_none() {
        let (mut behind, daemon) = behind_on_a_host("landed\n");
        let (feature, main) = (behind.feature.clone(), behind.scratch.repository.clone());
        behind.scratch.cx.update(|cx| cut_link(&daemon, cx));

        for worktree in [feature, main] {
            let refused = answer(
                &mut behind,
                order(&WorktreeId::new(&worktree), UpdateMethod::Merge),
                || false,
            );
            assert_eq!(refused, Err(host_not_connected().into()), "{worktree:?}");
        }
    }
}
