//! What the worktree tests share: projects as `read_project_now` gives them, and creates and
//! removals over a scratch repository.

use std::path::{Path, PathBuf};

use gpui::Task;
use multishell_core::model::project::{Project, ProjectId};
use multishell_core::model::settings::ProjectSettings;
use multishell_core::model::worktree::WorktreeId;
use multishell_git::BranchDeletion;

use super::creation::{
    BranchChoice, CreatedWorktree, CreationFailure, NewWorktree, create_worktree,
};
use super::removal::{RemovalFailure, RemovalNotice, RemovalOrder, remove_worktree};
use super::stages::stage_of;
use crate::agent_launch::FirstTab;
use crate::shared_settings::ProjectJustRead;
use crate::test_support::scratch_project::{Scratch, git};
use crate::workspace_state::{change_project_settings, listed_worktree};

pub(super) fn read(own: ProjectSettings, in_force: ProjectSettings) -> ProjectJustRead {
    let mut project = Project::new(Path::new("/repos/widgets"));
    project.settings = in_force;
    ProjectJustRead {
        in_force: project,
        own,
    }
}

pub(super) fn settings(set: impl FnOnce(&mut ProjectSettings)) -> ProjectSettings {
    let mut settings = ProjectSettings::default();
    set(&mut settings);
    settings
}

pub(super) fn is_listed_by_git(worktree: &Path, repository: &Path) -> bool {
    git(repository, &["worktree", "list", "--porcelain"])
        .lines()
        .any(|line| line.strip_prefix("worktree ").map(Path::new) == Some(worktree))
}

impl Scratch {
    pub(super) fn change_settings(&mut self, change: impl FnOnce(&mut ProjectSettings)) {
        let project = ProjectId::new(&self.repository);
        self.cx
            .update(|cx| change_project_settings(&project, change, cx));
    }

    pub(super) fn set_own_hook(&mut self, hook: &str) {
        self.change_settings(|it| it.post_create_hook = hook.to_owned());
    }

    pub(crate) fn order(&self, branch: &str) -> NewWorktree {
        NewWorktree {
            project: ProjectId::new(&self.repository),
            branch: BranchChoice::New {
                typed: branch.to_owned(),
                start_point: None,
            },
            selects: true,
            first_tab: FirstTab::BySettings,
        }
    }

    pub(crate) fn start_creating(
        &mut self,
        order: NewWorktree,
    ) -> Task<Result<CreatedWorktree, CreationFailure>> {
        self.cx
            .update(|cx| create_worktree(order, |_, _| {}, std::future::pending(), cx))
    }

    /// As its asker has it, its setup maybe running on.
    pub(super) fn create_in_hand(&mut self, order: NewWorktree) -> CreatedWorktree {
        let creating = self.start_creating(order);
        self.finish(creating).unwrap()
    }

    /// Made, and its setup over or failed.
    pub(crate) fn create(&mut self, branch: &str) -> PathBuf {
        let made = self.create_in_hand(self.order(branch)).id;
        self.until(|cx| {
            cx.update(|cx| stage_of(&made, cx).is_none_or(|stage| stage.failure.is_some()))
        });
        made.to_path_buf()
    }

    pub(super) fn start_removing(
        &mut self,
        worktree: &WorktreeId,
        deletes_branch: Option<BranchDeletion>,
    ) -> Task<Result<Vec<RemovalNotice>, RemovalFailure>> {
        let branch = self
            .cx
            .read(|cx| listed_worktree(worktree, cx)?.branch.clone());
        let order = RemovalOrder {
            row: self.row(worktree),
            branch,
            deletes_branch,
            moves_to_trash: false,
        };
        self.cx.update(|cx| remove_worktree(order, cx))
    }

    pub(super) fn remove(&mut self, worktree: &WorktreeId) -> Result<(), RemovalFailure> {
        let removing = self.start_removing(worktree, None);
        self.finish(removing).map(drop)
    }

    pub(super) fn ran(&self, marker: &str) -> bool {
        self.root.join(marker).exists()
    }

    pub(super) fn marking(&self, marker: &str) -> String {
        format!("touch {}", self.root.join(marker).display())
    }
}
