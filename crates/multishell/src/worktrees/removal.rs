//! Taking a worktree away once asked: the pre-delete hook, the Trash and
//! git's record, the post-delete hook, then its branch; see
//! Docs/design/worktrees/creating-and-removing.md.

use gpui::{App, AsyncApp, Task};
use multishell_core::model::project::Project;
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_daemon::worktrees::{
    BranchOutcome, BranchRemoval, FoundAtPath, HookFailure, WorktreeRemoval,
};
use multishell_daemon::{BranchDeletion, Client, ClientError};

use super::base_update::{base_update_step, can_update};
use super::hooks::{
    HookStage, HookWorktree, first_removal_stage, hook_outcome, hook_report, run_stage_hook,
};
use super::refresh_project;
use super::stages::{self, Stage, StageFailure};
use crate::alert_words::worktree_not_removed;
use crate::hosts::Hosts;
use crate::services;
use crate::shared_settings::project_in_force;
use crate::words::t;
use crate::workspace_state::saved_workspace;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RemovalOrder {
    pub(crate) worktree: WorktreeId,
    /// `None` keeps the branch.
    pub(crate) deletes_branch: Option<BranchDeletion>,
    /// Goes ahead over commits on no branch, which the dialog has asked about.
    pub(crate) force: bool,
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
    /// `None` where git could not count them.
    CommitsOnNoBranch(Option<usize>),
    /// The pre-delete hook refused, in its words.
    Vetoed(String),
    /// The pre-delete hook was stopped.
    NotRemoved,
    Refused {
        title: String,
        message: String,
    },
}

/// What the removal leaves to say once the worktree is gone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RemovalNotice {
    pub(crate) title: String,
    pub(crate) message: String,
    /// A branch `git branch -d` refused, which Force Deletion deletes with `-D`.
    pub(crate) force_deletion: Option<BranchRemoval>,
}

/// Whether Remove may start now; its menu item is greyed where not.
pub(crate) fn can_remove(worktree: &Worktree, cx: &App) -> bool {
    worktree.is_removable() && !worktree.is_initializing && can_update(worktree.id(), cx)
}

pub(crate) fn remove_worktree(
    order: RemovalOrder,
    cx: &mut App,
) -> Task<Result<Vec<RemovalNotice>, RemovalFailure>> {
    let found = saved_workspace(cx).and_then(|workspace| {
        let worktree = workspace.worktree(&order.worktree)?.clone();
        let project = workspace.project(&worktree.project_id)?.clone();
        Some((worktree, project, workspace.trashes_removed_worktrees))
    });
    let Some((worktree, project, moves_to_trash)) = found else {
        return Task::ready(Err(RemovalFailure::NoWorktree));
    };
    let Some(client) = Hosts::client(project.host.as_deref(), cx) else {
        return Task::ready(Err(RemovalFailure::NoWorktree));
    };
    if !worktree.is_removable() {
        return Task::ready(Err(RemovalFailure::NotRemovable));
    }
    if base_update_step(worktree.id(), cx).is_some() {
        return Task::ready(Err(RemovalFailure::UpdateUnderWay));
    }
    let branch = worktree.branch.clone().unwrap_or_default();
    let first = first_removal_stage(&project_in_force(&project, cx), moves_to_trash);
    if worktree.is_initializing || !stages::begin(worktree.id(), project.id(), &branch, first, cx) {
        return Task::ready(Err(RemovalFailure::NotReady));
    }
    let merged_head = services::landed_pull_request(&worktree, cx).map(|it| it.head_commit.clone());
    let removal = Removal {
        order,
        merged_head,
        worktree,
        project,
        moves_to_trash,
        client,
    };
    cx.spawn(async move |cx| {
        let removed = removal.run(cx).await;
        let folder = removal.worktree.id().clone();
        cx.update(|cx| {
            if !matches!(
                removed,
                Err(RemovalFailure::Vetoed(_) | RemovalFailure::Refused { .. })
            ) {
                stages::end(&folder, cx);
            }
            refresh_project(removal.project.id().clone(), cx)
        })
        .await;
        removed
    })
}

struct Removal {
    order: RemovalOrder,
    /// Where a merged pull request proves the branch landed, that far and no further.
    merged_head: Option<String>,
    worktree: Worktree,
    project: Project,
    moves_to_trash: bool,
    client: Client,
}

impl Removal {
    async fn run(&self, cx: &mut AsyncApp) -> Result<Vec<RemovalNotice>, RemovalFailure> {
        let folder = self.worktree.id();
        if self.worktree.is_detached() && !self.order.force {
            let facts = self.client.removal_facts(folder.clone(), true).await;
            let count = facts.ok().and_then(|facts| facts.commits_on_no_branch);
            if count != Some(0) {
                return Err(RemovalFailure::CommitsOnNoBranch(count));
            }
        }
        let port = cx.update(|cx| saved_workspace(cx).and_then(|it| it.port_of(folder)));
        let hooked = HookWorktree {
            folder: folder.clone(),
            branch: self.worktree.name(),
            port,
        };
        let project_folder = self.project.folder().to_path_buf();
        let judging = self
            .client
            .judge_removal(project_folder.clone(), folder.clone());
        let judged = judging.await.map_err(|error| self.refused(&error, cx))?;
        if judged != FoundAtPath::AnotherDirectory {
            self.run_pre_delete_hook(&hooked, cx).await?;
        }
        if cx.update(|cx| stages::is_stopped(folder, cx)) {
            return Err(RemovalFailure::NotRemoved);
        }
        let moves_to_trash = self.moves_to_trash;
        cx.update(|cx| {
            stages::advance(folder, Stage::RemovingWorktree { moves_to_trash }, None, cx);
        });
        let removal = WorktreeRemoval {
            project: project_folder,
            folder: folder.clone(),
            moves_to_trash,
            is_judged: judged == FoundAtPath::Checkout,
        };
        let removing = self.client.remove_worktree(removal).await;
        let removed = removing.map_err(|error| self.refused(&error, cx))?;
        let mut notices = Vec::new();
        // The branch goes only after the hook ran, which may have pushed it.
        let post_delete = match removed {
            FoundAtPath::AnotherDirectory => Ok(()),
            FoundAtPath::Checkout | FoundAtPath::Nothing => {
                self.run_hook(HookStage::PostDelete, &hooked, cx).await
            }
        };
        if post_delete.is_ok() {
            notices.extend(self.remove_branch(cx).await);
        }
        let branch_to_delete = self
            .order
            .deletes_branch
            .and(self.worktree.branch.as_deref());
        notices.extend(post_delete_notice(&post_delete, branch_to_delete));
        Ok(notices)
    }

    async fn run_hook(
        &self,
        stage: HookStage,
        hooked: &HookWorktree,
        cx: &mut AsyncApp,
    ) -> Result<(), HookFailure> {
        let stage_key = self.worktree.id();
        run_stage_hook(
            stage,
            self.project.id(),
            hooked,
            stage_key,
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
            Err(HookFailure::Stopped) => return Err(RemovalFailure::NotRemoved),
            Err(failure) => failure,
        };
        let said = hook_report(&failure);
        let did_finish = !matches!(failure, HookFailure::TimedOut { .. });
        cx.update(|cx| {
            let failure = StageFailure::PreDeleteHook {
                did_finish,
                said: said.clone(),
            };
            stages::fail(self.worktree.id(), failure, cx);
        });
        Err(RemovalFailure::Vetoed(said))
    }

    /// Shown on the worktree's pane too.
    fn refused(&self, error: &ClientError, cx: &mut AsyncApp) -> RemovalFailure {
        let words = worktree_not_removed(error, self.project.host.as_deref());
        cx.update(|cx| {
            let failure = StageFailure::NotRemoved(words.clone());
            stages::fail(self.worktree.id(), failure, cx);
        });
        RemovalFailure::Refused {
            title: words.title,
            message: words.message,
        }
    }

    /// Last, so a post-delete hook that pushes the branch still finds it.
    async fn remove_branch(&self, cx: &mut AsyncApp) -> Option<RemovalNotice> {
        let branch = self.worktree.branch.clone()?;
        let deletion = self.order.deletes_branch?;
        let folder = self.worktree.id();
        cx.update(|cx| stages::advance(folder, Stage::DeletingBranch, None, cx));
        // `-d` refuses a squash-merged branch; one moved past its merged head is `-d`'s to judge.
        let (deletion, force_only_at_tip) = match (deletion, &self.merged_head) {
            (BranchDeletion::Merged, Some(head)) => (BranchDeletion::Forced, Some(head.clone())),
            (asked, _) => (asked, None),
        };
        let removal = BranchRemoval {
            project: self.project.folder().to_path_buf(),
            branch,
            deletion,
            force_only_at_tip,
        };
        let outcome = self.client.remove_branch(removal.clone()).await;
        branch_notice(removal, outcome.map_err(|error| error.to_string()))
    }
}

/// What git refused, with Force Deletion offered where `-d` was the refused one,
/// or judged a branch moved since, to run only while it is where the refusal saw it.
pub(crate) fn branch_notice(
    removal: BranchRemoval,
    outcome: Result<BranchOutcome, String>,
) -> Option<RemovalNotice> {
    let (said, tip) = match outcome {
        Ok(BranchOutcome::Kept | BranchOutcome::Deleted) => return None,
        Ok(BranchOutcome::NotDeleted { said, tip }) => (said, tip),
        Err(said) => (said, None),
    };
    let title = t!("error-branch-not-deleted", branch = removal.branch.clone());
    let refused_at = removal.force_only_at_tip.clone();
    // With no tip read, a forced retry could delete commits nobody was shown.
    let force_deletion = tip
        .filter(|tip| {
            removal.deletion == BranchDeletion::Merged
                || refused_at.is_some_and(|refused_at| refused_at != *tip)
        })
        .map(|tip| BranchRemoval {
            deletion: BranchDeletion::Forced,
            force_only_at_tip: Some(tip),
            ..removal
        });
    Some(RemovalNotice {
        title,
        message: said,
        force_deletion,
    })
}

/// A failed post-delete hook kept the branch, and the notice must say so.
fn post_delete_notice(
    post_delete: &Result<(), HookFailure>,
    branch_to_delete: Option<&str>,
) -> Option<RemovalNotice> {
    let failure = match post_delete {
        Ok(()) | Err(HookFailure::Stopped) => return None,
        Err(failure) => failure,
    };
    let kept = branch_to_delete
        .map(|branch| format!("\n\n{}", t!("removal-branch-was-kept", branch = branch)))
        .unwrap_or_default();
    Some(RemovalNotice {
        title: t!("error-post-delete-hook", outcome = hook_outcome(failure)),
        message: format!("{}{kept}", hook_report(failure)),
        force_deletion: None,
    })
}

#[cfg(test)]
mod tests {
    use multishell_daemon::SessionExit;

    use super::*;

    fn removal(deletion: BranchDeletion) -> BranchRemoval {
        BranchRemoval {
            project: "/repos/widgets".into(),
            branch: "feat".to_owned(),
            deletion,
            force_only_at_tip: None,
        }
    }

    #[test]
    fn a_refused_deletion_offers_force_once_and_a_refused_force_only_says_why() {
        let refused = Ok(BranchOutcome::NotDeleted {
            said: "not fully merged".to_owned(),
            tip: Some("a1b2".to_owned()),
        });

        let merged = branch_notice(removal(BranchDeletion::Merged), refused.clone()).unwrap();
        let forced = branch_notice(removal(BranchDeletion::Forced), refused).unwrap();

        let at_tip = BranchRemoval {
            force_only_at_tip: Some("a1b2".to_owned()),
            ..removal(BranchDeletion::Forced)
        };
        assert_eq!(merged.force_deletion, Some(at_tip));
        assert_eq!(forced.message, "not fully merged");
        assert_eq!(forced.force_deletion, None);
        assert_eq!(
            branch_notice(removal(BranchDeletion::Forced), Ok(BranchOutcome::Deleted)),
            None
        );
    }

    #[test]
    fn force_deletion_is_offered_again_only_where_the_branch_moved_since_the_refusal() {
        let asked = BranchRemoval {
            force_only_at_tip: Some("a1b2".to_owned()),
            ..removal(BranchDeletion::Forced)
        };
        let refused_at = |tip: &str| {
            let outcome = BranchOutcome::NotDeleted {
                said: "not fully merged".to_owned(),
                tip: Some(tip.to_owned()),
            };
            branch_notice(asked.clone(), Ok(outcome)).unwrap()
        };

        let at_new_tip = BranchRemoval {
            force_only_at_tip: Some("c3d4".to_owned()),
            ..removal(BranchDeletion::Forced)
        };
        assert_eq!(refused_at("c3d4").force_deletion, Some(at_new_tip));
        assert_eq!(refused_at("a1b2").force_deletion, None);
    }

    #[test]
    fn a_worktree_mid_stage_or_still_checked_out_by_git_cannot_be_removed_yet() {
        let project = std::path::PathBuf::from("/repos/widgets");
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
            stages::begin(idle.id(), &project, "feat", Stage::PostCreateHook, cx);
            assert!(!can_remove(&idle, cx));
            stages::end(idle.id(), cx);
            assert!(can_remove(&idle, cx));
        });
    }

    #[test]
    fn a_failed_post_delete_hook_says_the_branch_it_kept() {
        let failure = Err(HookFailure::Failed {
            message: "push rejected".to_owned(),
            exit: SessionExit::Code(1),
        });

        let notice = post_delete_notice(&failure, Some("feat")).unwrap();

        assert_eq!(
            notice.message,
            "push rejected\n\nExited with status 1.\n\nThe branch feat was kept."
        );
    }

    #[test]
    fn a_post_delete_hook_that_ran_or_was_stopped_has_no_notice() {
        assert_eq!(post_delete_notice(&Ok(()), Some("feat")), None);
        assert_eq!(
            post_delete_notice(&Err(HookFailure::Stopped), Some("feat")),
            None
        );
    }
}
