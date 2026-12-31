//! Taking a worktree away once asked: the pre-delete hook, the Trash and git's record, the
//! post-delete hook, then its branch; see docs/design/worktrees/removing.md.

use gpui::{App, AsyncApp, Task};
use multishell_core::model::project::Project;
use multishell_core::model::worktree::{Worktree, WorktreeRowId};
use multishell_daemon::worktrees::{
    AskedDeletion, BranchOutcome, BranchRemoval, FoundAtPath, HookFailure, WorktreeRemoval,
};
use multishell_daemon::{Client, ClientError};
use multishell_git::BranchDeletion;

use super::base_update::base_update_step;
use super::hooks::{
    HookStage, HookWorktree, first_removal_stage, hook_outcome, hook_report, run_stage_hook,
};
use super::refresh_project;
use super::stages::{self, Stage, StageClaim, StageFailure};
use crate::dialogs::alert_words::{
    AlertWords, branch_deletion_cut_off, connection_dropped, failure_then_status,
    refusal_then_status, removal_cut_off, worktree_not_removed,
};
use crate::dialogs::ask_failure::{client_or_away_alert, host_away_alert};
use crate::hosts::Hosts;
use crate::services;
use crate::shared_settings::project_in_force;
use crate::words::t;
use crate::workspace::close_name_field_of;
use crate::workspace_state::saved_workspace;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RemovalOrder {
    pub(crate) row: WorktreeRowId,
    /// As the question or the request found it, `None` where detached: a `git checkout`
    /// since must not get another branch deleted.
    pub(crate) branch: Option<String>,
    /// `None` keeps the branch.
    pub(crate) deletes_branch: Option<BranchDeletion>,
    pub(crate) moves_to_trash: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RemovalFailure {
    NoWorktree,
    /// The project's own checkout, or a bare repository.
    NotRemovable,
    /// Being created, removed or checked out by git, or holding a failed stage.
    NotReady,
    /// Its base is being fetched, merged in or rebased onto.
    UpdateUnderWay,
    /// The pre-delete hook refused, in its words.
    Vetoed(String),
    /// The pre-delete hook was stopped.
    Stopped,
    Refused(AlertWords),
}

/// What the removal leaves to say once the worktree is gone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RemovalNotice {
    pub(crate) words: AlertWords,
    /// A branch `git branch -d` refused, which Force Deletion deletes with `-D`.
    pub(super) force_deletion: Option<BranchRemoval>,
}

/// Whether Remove may start now; its menu item is greyed where not.
pub(crate) fn can_remove(worktree: &Worktree, cx: &App) -> bool {
    refusal_to_begin_removal(worktree, cx).is_none()
}

/// Why its removal cannot start now, before anything is asked of git.
pub(crate) fn refusal_to_begin_removal(worktree: &Worktree, cx: &App) -> Option<RemovalFailure> {
    if !worktree.is_removable() {
        Some(RemovalFailure::NotRemovable)
    } else if base_update_step(worktree.id(), cx).is_some() {
        Some(RemovalFailure::UpdateUnderWay)
    } else if worktree.is_initializing || stages::has_stage(worktree.id(), cx) {
        Some(RemovalFailure::NotReady)
    } else {
        None
    }
}

pub(crate) fn remove_worktree(
    order: RemovalOrder,
    cx: &mut App,
) -> Task<Result<Vec<RemovalNotice>, RemovalFailure>> {
    let found = saved_workspace(cx).and_then(|workspace| {
        let mut worktree = workspace.worktree_in_row(&order.row)?.clone();
        worktree.branch.clone_from(&order.branch);
        let project = workspace.project(&worktree.project_id)?.clone();
        Some((worktree, project))
    });
    let Some((worktree, project)) = found else {
        return Task::ready(Err(RemovalFailure::NoWorktree));
    };
    if let Some(refusal) = refusal_to_begin_removal(&worktree, cx) {
        return Task::ready(Err(refusal));
    }
    let client = match client_or_away_alert(project.host.as_deref(), cx) {
        Ok(client) => client,
        Err(words) => return Task::ready(Err(RemovalFailure::Refused(words))),
    };
    let in_force = project_in_force(&project, cx);
    let has_post_delete_hook = HookStage::PostDelete.script(&in_force).is_some();
    let first = first_removal_stage(&in_force, order.moves_to_trash);
    let Some(claim) = stages::begin(worktree.id(), project.id(), first, cx) else {
        return Task::ready(Err(RemovalFailure::NotReady));
    };
    close_name_field_of(worktree.id(), cx);
    let merged_head = services::landed_pull_request(&worktree, cx).map(|it| it.head_commit.clone());
    let removal = Removal {
        order,
        merged_head,
        worktree,
        claim,
        project,
        has_post_delete_hook,
        client,
    };
    if let Some(host) = &removal.project.host {
        Hosts::begin_work_on(host, cx);
    }
    cx.spawn(async move |cx| {
        let removed = removal.run(cx).await;
        cx.update(|cx| {
            if !matches!(removed, Err(RemovalFailure::Vetoed(_))) {
                stages::end(&removal.claim, cx);
            }
            refresh_project(removal.project.id().clone(), cx)
        })
        .await;
        if let Some(host) = &removal.project.host {
            cx.update(|cx| Hosts::end_work_on(host, cx));
        }
        removed
    })
}

struct Removal {
    order: RemovalOrder,
    /// Where a merged pull request proves the branch landed, that far and no further.
    merged_head: Option<String>,
    worktree: Worktree,
    claim: StageClaim,
    project: Project,
    has_post_delete_hook: bool,
    client: Client,
}

impl Removal {
    async fn run(&self, cx: &mut AsyncApp) -> Result<Vec<RemovalNotice>, RemovalFailure> {
        let folder = self.worktree.id();
        let port = cx.update(|cx| saved_workspace(cx).and_then(|it| it.port_of(folder)));
        let hooked = HookWorktree {
            folder: folder.clone(),
            branch: match &self.worktree.branch {
                Some(branch) => branch.clone(),
                None => self.worktree.head.clone(),
            },
            port,
        };
        let project_folder = self.project.folder().to_path_buf();
        let judging = self
            .client
            .judge_removal(project_folder.clone(), folder.to_path_buf());
        let judged = match judging.await {
            Ok(judged) => judged,
            Err(error) => return Err(self.host_left(cx).unwrap_or_else(|| self.refused(&error))),
        };
        if judged != FoundAtPath::AnotherDirectory {
            self.run_pre_delete_hook(&hooked, cx).await?;
        }
        if cx.update(|cx| stages::is_stopped(&self.claim, cx)) {
            return Err(RemovalFailure::Stopped);
        }
        if let Some(left) = self.host_left(cx) {
            return Err(left);
        }
        let moves_to_trash = self.order.moves_to_trash;
        cx.update(|cx| {
            stages::advance(
                &self.claim,
                Stage::RemovingWorktree { moves_to_trash },
                None,
                cx,
            );
        });
        let removal = WorktreeRemoval {
            project: project_folder,
            folder: folder.to_path_buf(),
            moves_to_trash,
            is_judged: judged == FoundAtPath::Checkout,
        };
        let removing = self.client.remove_worktree(removal).await;
        let removed = removing.map_err(|error| self.refused(&error))?;
        let mut notices = Vec::new();
        // The branch goes only after the hook ran, which may have pushed it.
        let post_delete = match removed {
            FoundAtPath::AnotherDirectory => Ok(()),
            FoundAtPath::Checkout | FoundAtPath::Nothing => {
                match self.run_hook(HookStage::PostDelete, &hooked, cx).await {
                    // A project gone meanwhile reads as a stop, with no hook there to stop.
                    Err(HookFailure::Stopped { .. }) if !self.has_post_delete_hook => Ok(()),
                    Err(_) if !self.has_post_delete_hook && self.client.is_closed() => Ok(()),
                    ended => ended,
                }
            }
        };
        if post_delete.is_ok() {
            notices.extend(self.remove_branch(cx).await);
        }
        let branch_to_delete = self
            .order
            .deletes_branch
            .and(self.worktree.branch.as_deref());
        let cut_off_host = self.project.host.as_deref().filter(|_| {
            self.client.is_closed() && matches!(post_delete, Err(HookFailure::Unstarted(_)))
        });
        notices.extend(post_delete_notice(
            &post_delete,
            branch_to_delete,
            cut_off_host,
        ));
        Ok(notices)
    }

    async fn run_hook(
        &self,
        stage: HookStage,
        hooked: &HookWorktree,
        cx: &mut AsyncApp,
    ) -> Result<(), HookFailure> {
        run_stage_hook(
            stage,
            self.project.id(),
            hooked,
            &self.claim,
            &self.client,
            cx,
        )
        .await
    }

    async fn run_pre_delete_hook(
        &self,
        hooked: &HookWorktree,
        cx: &mut AsyncApp,
    ) -> Result<(), RemovalFailure> {
        let failure = match self.run_hook(HookStage::PreDelete, hooked, cx).await {
            Ok(()) => return Ok(()),
            Err(HookFailure::Stopped { .. }) => return Err(RemovalFailure::Stopped),
            Err(failure) => failure,
        };
        if matches!(failure, HookFailure::Unstarted(_))
            && let Some(left) = self.host_left(cx)
        {
            return Err(left);
        }
        let said = hook_report(&failure);
        let has_timed_out = failure.has_timed_out();
        cx.update(|cx| {
            let failure = StageFailure::PreDeleteHook {
                has_timed_out,
                said: said.clone(),
            };
            stages::fail(&self.claim, failure, cx);
        });
        Err(RemovalFailure::Vetoed(said))
    }

    /// The connection dropped before git was asked to remove it, so the host leaves it be.
    fn host_left(&self, cx: &mut AsyncApp) -> Option<RemovalFailure> {
        let host = self.project.host.as_deref();
        self.client
            .is_closed()
            .then(|| RemovalFailure::Refused(cx.update(|cx| host_away_alert(host, cx))))
    }

    fn refused(&self, error: &ClientError) -> RemovalFailure {
        let host = self.project.host.as_deref();
        RemovalFailure::Refused(match (error, host) {
            (ClientError::Disconnected, Some(host)) => removal_cut_off(host, self.worktree.id()),
            _ => worktree_not_removed(error, host),
        })
    }

    /// Last, so a post-delete hook that pushes the branch still finds it.
    async fn remove_branch(&self, cx: &mut AsyncApp) -> Option<RemovalNotice> {
        let branch = self.worktree.branch.clone()?;
        let deletion = self.order.deletes_branch?;
        let host = self.project.host.as_deref();
        if let Some(host) = host.filter(|_| self.client.is_closed()) {
            return Some(RemovalNotice {
                words: AlertWords::new(
                    t!("error-branch-not-deleted", branch = branch),
                    t!("error-connection-dropped", host = host),
                ),
                force_deletion: None,
            });
        }
        cx.update(|cx| stages::advance(&self.claim, Stage::DeletingBranch, None, cx));
        // `-d` refuses a squash-merged branch; one moved past its merged head is `-d`'s to judge.
        let deletion = match (deletion, &self.merged_head) {
            (BranchDeletion::Merged, Some(head)) => AskedDeletion::ForcedAt(head.clone()),
            (BranchDeletion::Merged, None) => AskedDeletion::Merged,
            (BranchDeletion::Forced, _) => AskedDeletion::Forced,
        };
        let removal = BranchRemoval {
            project: self.project.folder().to_path_buf(),
            branch,
            deletion,
        };
        let outcome = self.client.remove_branch(removal.clone()).await;
        branch_notice(removal, outcome, host)
    }
}

/// What git refused, offering Force Deletion where `-d` was refused or the branch moved since, to
/// run only while it is where the refusal saw it. `host` is `None` for this machine.
pub(super) fn branch_notice(
    removal: BranchRemoval,
    outcome: Result<BranchOutcome, ClientError>,
    host: Option<&str>,
) -> Option<RemovalNotice> {
    if let (Err(ClientError::Disconnected), Some(host)) = (&outcome, host) {
        return Some(RemovalNotice {
            words: branch_deletion_cut_off(host, &removal.branch),
            force_deletion: None,
        });
    }
    let (said, tip) = match outcome {
        Ok(BranchOutcome::Kept | BranchOutcome::Deleted) => return None,
        Ok(BranchOutcome::NotDeleted { refusal, tip }) => (refusal_then_status(&refusal), tip),
        Err(error) => (failure_then_status(&error), None),
    };
    let title = t!("error-branch-not-deleted", branch = removal.branch.clone());
    // With no tip read, a forced retry could delete commits nobody was shown.
    let force_deletion = tip
        .filter(|tip| match &removal.deletion {
            AskedDeletion::Merged => true,
            AskedDeletion::Forced => false,
            AskedDeletion::ForcedAt(refused_at) => refused_at != tip,
        })
        .map(|tip| BranchRemoval {
            deletion: AskedDeletion::ForcedAt(tip),
            ..removal
        });
    Some(RemovalNotice {
        words: AlertWords::new(title, said),
        force_deletion,
    })
}

/// A post-delete hook that failed or was stopped kept the branch, and the notice must say so.
/// `cut_off_host` is the host whose connection dropped under the hook, which may run on there.
fn post_delete_notice(
    post_delete: &Result<(), HookFailure>,
    branch_to_delete: Option<&str>,
    cut_off_host: Option<&str>,
) -> Option<RemovalNotice> {
    let failure = post_delete.as_ref().err()?;
    let kept = branch_to_delete
        .map(|branch| format!("\n\n{}", t!("removal-branch-was-kept", branch = branch)))
        .unwrap_or_default();
    let words = match cut_off_host {
        Some(host) => {
            let said = t!("error-post-delete-hook-cut-off");
            connection_dropped(host, format!("{said}{kept}"))
        }
        None => AlertWords::new(
            t!("error-post-delete-hook", outcome = hook_outcome(failure)),
            format!("{}{kept}", hook_report(failure)),
        ),
    };
    Some(RemovalNotice {
        words,
        force_deletion: None,
    })
}

#[cfg(test)]
mod tests {
    use multishell_core::model::project::ProjectId;
    use multishell_git::GitRefusal;
    use multishell_subprocess::program_exit::ProgramExit;

    use super::*;

    fn removal(deletion: AskedDeletion) -> BranchRemoval {
        BranchRemoval {
            project: "/repos/widgets".into(),
            branch: "feat".to_owned(),
            deletion,
        }
    }

    fn refused_at(tip: &str) -> BranchOutcome {
        BranchOutcome::NotDeleted {
            refusal: GitRefusal::Ended {
                arguments: vec!["branch".to_owned(), "-d".to_owned()],
                said: "not fully merged".to_owned(),
                exit: ProgramExit::Code(1),
            },
            tip: Some(tip.to_owned()),
        }
    }

    #[test]
    fn a_refused_deletion_offers_force_once_and_a_refused_force_only_says_why() {
        let refused = refused_at("a1b2");

        let merged =
            branch_notice(removal(AskedDeletion::Merged), Ok(refused.clone()), None).unwrap();
        let forced = branch_notice(removal(AskedDeletion::Forced), Ok(refused), None).unwrap();

        let at_tip = removal(AskedDeletion::ForcedAt("a1b2".to_owned()));
        assert_eq!(merged.force_deletion, Some(at_tip));
        assert_eq!(
            forced.words.message,
            "not fully merged\n\nExited with status 1."
        );
        assert_eq!(forced.force_deletion, None);
        assert_eq!(
            branch_notice(
                removal(AskedDeletion::Forced),
                Ok(BranchOutcome::Deleted),
                None
            ),
            None
        );
    }

    #[test]
    fn a_branch_deletion_cut_off_says_its_end_is_not_known_and_offers_no_force() {
        let cut_off = Err(ClientError::Disconnected);

        let notice = branch_notice(removal(AskedDeletion::Merged), cut_off, Some("box")).unwrap();

        assert_eq!(notice.words.title, "The connection to box dropped");
        assert_eq!(
            notice.words.message,
            "The worktree was removed. Whether its branch feat was deleted is not known."
        );
        assert_eq!(notice.force_deletion, None);
    }

    #[test]
    fn force_deletion_is_offered_again_only_where_the_branch_moved_since_the_refusal() {
        let asked = removal(AskedDeletion::ForcedAt("a1b2".to_owned()));
        let notice_at = |tip| branch_notice(asked.clone(), Ok(refused_at(tip)), None).unwrap();

        let at_new_tip = removal(AskedDeletion::ForcedAt("c3d4".to_owned()));
        assert_eq!(notice_at("c3d4").force_deletion, Some(at_new_tip));
        assert_eq!(notice_at("a1b2").force_deletion, None);
    }

    #[test]
    fn a_worktree_mid_stage_or_still_checked_out_by_git_cannot_be_removed_yet() {
        let project = ProjectId::new("/repos/widgets");
        let idle = Worktree::new(
            std::path::Path::new("/repos/feat"),
            project.clone(),
            "a1".to_owned(),
        );
        let mut checking_out = idle.clone();
        checking_out.is_initializing = true;
        let cx = gpui::TestAppContext::single();

        cx.update(|cx| {
            assert!(can_remove(&idle, cx));
            assert!(!can_remove(&checking_out, cx));
            let claim = stages::begin(idle.id(), &project, Stage::PostCreateHook, cx);
            assert!(!can_remove(&idle, cx));
            stages::end(&claim.unwrap(), cx);
            assert!(can_remove(&idle, cx));
        });
    }

    #[test]
    fn a_failed_post_delete_hook_says_the_branch_it_kept() {
        let failure = Err(HookFailure::Failed {
            message: "push rejected".to_owned(),
            exit: ProgramExit::Code(1),
        });

        let notice = post_delete_notice(&failure, Some("feat"), None).unwrap();

        assert_eq!(
            notice.words.message,
            "push rejected\n\nExited with status 1.\n\nThe branch feat was kept."
        );
    }

    #[test]
    fn a_post_delete_hook_that_ran_has_no_notice() {
        assert_eq!(post_delete_notice(&Ok(()), Some("feat"), None), None);
    }
}
