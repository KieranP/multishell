//! The create and remove stages under way or failed, keyed by the worktree's path, which a creation
//! has before git makes it. A failed one holds it until Dismiss.

use std::collections::{BTreeMap, BTreeSet};

use gpui::{App, AppContext, Global};
use multishell_core::model::project::ProjectId;
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_core::on_disk::comparable_path;
use uuid::Uuid;

use crate::agent_launch;
use crate::hosts::Hosts;
use crate::workspace_state::saved_workspace;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stage {
    PreCreateHook,
    AddingWorktree,
    LinkingFiles,
    CopyingFiles,
    PostCreateHook,
    PreDeleteHook,
    RemovingWorktree { moves_to_trash: bool },
    PostDeleteHook,
    DeletingBranch,
}

impl Stage {
    fn is_creation(self) -> bool {
        matches!(
            self,
            Stage::PreCreateHook
                | Stage::AddingWorktree
                | Stage::LinkingFiles
                | Stage::CopyingFiles
                | Stage::PostCreateHook
        )
    }

    /// A removal stage that runs on after git has dropped the record.
    fn outlives_the_record(self) -> bool {
        matches!(
            self,
            Stage::RemovingWorktree { .. } | Stage::PostDeleteHook | Stage::DeletingBranch
        )
    }

    /// A setup stage: the worktree's first tab waits for it to end or for its
    /// failure to be dismissed.
    fn holds_back_first_tab(self) -> bool {
        matches!(
            self,
            Stage::LinkingFiles | Stage::CopyingFiles | Stage::PostCreateHook
        )
    }

    /// The sheet is gone by the post-create hook, which the pane's Cancel stops.
    pub(crate) fn is_cancellable_from_sheet(self) -> bool {
        matches!(self, Stage::PreCreateHook | Stage::AddingWorktree)
    }

    /// As `worktrees show` names it.
    pub(crate) fn wire_name(self) -> &'static str {
        match self {
            Stage::PreCreateHook => "preCreateHook",
            Stage::AddingWorktree => "addingWorktree",
            Stage::LinkingFiles => "linkingFiles",
            Stage::CopyingFiles => "copyingFiles",
            Stage::PostCreateHook => "postCreateHook",
            Stage::PreDeleteHook => "preDeleteHook",
            Stage::RemovingWorktree {
                moves_to_trash: true,
            } => "removingWorktree",
            Stage::RemovingWorktree {
                moves_to_trash: false,
            } => "deletingWorktree",
            Stage::PostDeleteHook => "postDeleteHook",
            Stage::DeletingBranch => "deletingBranch",
        }
    }
}

/// What a stage that stopped short says until Dismiss, with what the hook or
/// git said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum StageFailure {
    FilesNotPlaced { said: String },
    PostCreateHook { did_finish: bool, said: String },
    PreDeleteHook { did_finish: bool, said: String },
}

impl StageFailure {
    pub(crate) fn said(&self) -> &str {
        match self {
            StageFailure::PostCreateHook { said, .. }
            | StageFailure::PreDeleteHook { said, .. }
            | StageFailure::FilesNotPlaced { said } => said,
        }
    }

    pub(crate) fn did_time_out(&self) -> bool {
        matches!(
            self,
            StageFailure::PostCreateHook {
                did_finish: false,
                ..
            } | StageFailure::PreDeleteHook {
                did_finish: false,
                ..
            }
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WorktreeStage {
    pub(crate) project: ProjectId,
    pub(crate) branch: String,
    pub(crate) stage: Stage,
    pub(crate) failure: Option<StageFailure>,
    /// The hook or git add running now, for Cancel to stop.
    operation: Option<Uuid>,
    /// Cancelled, so the stage starts nothing more.
    is_stopped: bool,
    /// Where a create asked for the worktree, once git has listed it elsewhere:
    /// whoever asked still cancels it by this.
    asked_folder: Option<WorktreeId>,
}

#[cfg(test)]
impl WorktreeStage {
    pub(crate) fn new(
        project: ProjectId,
        branch: &str,
        stage: Stage,
        failure: Option<StageFailure>,
    ) -> WorktreeStage {
        WorktreeStage {
            project,
            branch: branch.to_owned(),
            stage,
            failure,
            operation: None,
            is_stopped: false,
            asked_folder: None,
        }
    }
}

#[derive(Default)]
pub(crate) struct WorktreeStages {
    by_folder: BTreeMap<WorktreeId, WorktreeStage>,
}

impl Global for WorktreeStages {}

fn stages(cx: &mut App) -> &mut WorktreeStages {
    cx.default_global::<WorktreeStages>()
}

pub(crate) fn stage_of<'a>(folder: &WorktreeId, cx: &'a App) -> Option<&'a WorktreeStage> {
    cx.try_global::<WorktreeStages>()?.by_folder.get(folder)
}

/// A create, a removal or an add in a terminal is writing there, so git would
/// count a half-made tree. A failed stage writes nothing until its Dismiss.
pub(crate) fn is_being_written(folder: &WorktreeId, cx: &App) -> bool {
    stage_of(folder, cx).is_some_and(|it| it.failure.is_none())
        || saved_workspace(cx)
            .and_then(|workspace| workspace.worktree(folder))
            .is_some_and(|it| it.is_initializing)
}

/// The app or a terminal is still creating it: its branch stands where it was
/// started, which would read as merged.
pub(crate) fn is_being_made(worktree: &Worktree, cx: &App) -> bool {
    worktree.is_initializing
        || stage_of(worktree.id(), cx)
            .is_some_and(|it| it.stage.is_creation() && it.failure.is_none())
}

/// `false` where the folder already has a stage, which refuses a second.
pub(crate) fn begin(
    folder: &WorktreeId,
    project: &ProjectId,
    branch: &str,
    stage: Stage,
    cx: &mut App,
) -> bool {
    let stages = stages(cx);
    if stages.by_folder.contains_key(folder) {
        return false;
    }
    stages.by_folder.insert(
        folder.clone(),
        WorktreeStage {
            project: project.clone(),
            branch: branch.to_owned(),
            stage,
            failure: None,
            operation: None,
            is_stopped: false,
            asked_folder: None,
        },
    );
    cx.refresh_windows();
    true
}

/// The next stage, and the operation Cancel stops where it has one.
pub(crate) fn advance(folder: &WorktreeId, stage: Stage, operation: Option<Uuid>, cx: &mut App) {
    if let Some(entry) = stages(cx).by_folder.get_mut(folder) {
        entry.stage = stage;
        entry.operation = operation;
    }
    cx.refresh_windows();
}

/// To the path git listed it at, where that differs from the one asked for.
pub(crate) fn rekey(from: &WorktreeId, to: &WorktreeId, cx: &mut App) {
    if from == to {
        return;
    }
    let stages = stages(cx);
    if let Some(mut entry) = stages.by_folder.remove(from) {
        entry.asked_folder = Some(from.clone());
        stages.by_folder.insert(to.clone(), entry);
    }
}

/// Cancelled, or forgotten with its worktree: a creation starts no hook, add or
/// file list after it, and a removal does not go past its pre-delete hook.
pub(crate) fn is_stopped(folder: &WorktreeId, cx: &App) -> bool {
    stage_of(folder, cx).is_none_or(|it| it.is_stopped)
}

pub(crate) fn fail(folder: &WorktreeId, failure: StageFailure, cx: &mut App) {
    if let Some(entry) = stages(cx).by_folder.get_mut(folder) {
        entry.failure = Some(failure);
        entry.operation = None;
    }
    cx.refresh_windows();
}

/// Done, or dismissed after a failure: the worktree is the user's again.
pub(crate) fn end(folder: &WorktreeId, cx: &mut App) {
    stages(cx).by_folder.remove(folder);
    cx.refresh_windows();
}

/// The pane's Dismiss after a failure: a setup dismissed hands over the first
/// tab as one that ended does.
pub(crate) fn dismiss(folder: &WorktreeId, cx: &mut App) {
    let held_back = stage_of(folder, cx).is_some_and(|it| it.stage.holds_back_first_tab());
    end(folder, cx);
    if held_back {
        agent_launch::open_held_back_tab(folder, cx);
    }
}

/// Stops the stage's hook or add, or the next one where none runs yet; the
/// stage's own task then ends it.
pub(crate) fn cancel(folder: &WorktreeId, cx: &mut App) {
    let by_folder = &mut stages(cx).by_folder;
    let listed = match by_folder.contains_key(folder) {
        true => Some(folder.clone()),
        false => by_folder
            .iter()
            .find(|(_, entry)| entry.asked_folder.as_ref() == Some(folder))
            .map(|(listed, _)| listed.clone()),
    };
    let Some(entry) = listed.and_then(|listed| by_folder.get_mut(&listed)) else {
        return;
    };
    entry.is_stopped = true;
    let Some((operation, project)) = entry.operation.map(|it| (it, entry.project.clone())) else {
        return;
    };
    if let Some(client) = Hosts::of_project(&project, cx) {
        cx.background_spawn(client.stop_operation(operation))
            .detach();
    }
}

/// Forgotten by a refresh: removed outside the app mid-stage. Its hook is
/// stopped, as the pane's Cancel would.
pub(crate) fn forget(folders: &[WorktreeId], cx: &mut App) {
    for folder in folders {
        cancel(folder, cx);
        end(folder, cx);
    }
}

/// Its running creates and hooks stop and its failed stages go, with the
/// project still in the store: the host to stop them on is read from there.
pub(crate) fn stop_in_project(project: &ProjectId, cx: &mut App) {
    let staged: Vec<(WorktreeId, bool)> = stages(cx)
        .by_folder
        .iter()
        .filter(|(_, entry)| entry.project == *project)
        .map(|(folder, entry)| (folder.clone(), entry.failure.is_some()))
        .collect();
    for (folder, has_failed) in staged {
        if has_failed {
            end(&folder, cx);
        } else {
            cancel(&folder, cx);
        }
    }
}

/// Kept listed until the removal ends, though git lists them no more.
pub(crate) fn removals_outliving_their_record(cx: &App) -> BTreeSet<WorktreeId> {
    cx.try_global::<WorktreeStages>()
        .map(|stages| {
            stages
                .by_folder
                .iter()
                .filter(|(_, entry)| entry.failure.is_none() && entry.stage.outlives_the_record())
                .map(|(folder, _)| folder.clone())
                .collect()
        })
        .unwrap_or_default()
}

/// Links resolved, as git lists a path by where it leads. A failed removal runs
/// no more, and its worktree is still there.
pub(crate) fn is_removal_running_at(folder: &WorktreeId, cx: &App) -> bool {
    let Some(stages) = cx.try_global::<WorktreeStages>() else {
        return false;
    };
    let mut removing = stages
        .by_folder
        .iter()
        .filter(|(_, entry)| !entry.stage.is_creation() && entry.failure.is_none())
        .peekable();
    if removing.peek().is_none() {
        return false;
    }
    let folder = comparable_path(folder);
    removing.any(|(it, _)| comparable_path(it) == folder)
}

#[cfg(test)]
pub(crate) fn begin_creation_for_test(folder: &WorktreeId, project: &ProjectId, cx: &mut App) {
    begin(folder, project, "new", Stage::PreCreateHook, cx);
}

#[cfg(test)]
pub(crate) fn folders_for_test(cx: &App) -> Vec<WorktreeId> {
    cx.global::<WorktreeStages>()
        .by_folder
        .keys()
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {

    use super::*;

    #[test]
    fn a_creation_git_lists_elsewhere_is_still_cancelled_by_the_folder_asked_for() {
        let (asked, listed) = (WorktreeId::new("/links/new"), WorktreeId::new("/repos/new"));
        gpui::TestAppContext::single().update(|cx| {
            begin_creation_for_test(&asked, &ProjectId::new("/repos/demo"), cx);

            rekey(&asked, &listed, cx);

            cancel(&asked, cx);
            assert!(is_stopped(&listed, cx));
        });
    }

    #[test]
    fn dismissing_a_failed_post_create_hook_opens_the_first_tab_it_held_back() {
        use std::collections::BTreeSet;

        use multishell_core::model::worktree::Worktree;
        use multishell_core::store::{StateFile, WorkspaceStore};

        let folder = tempfile::tempdir().unwrap();
        let (mut store, _) =
            WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
        let repository = &WorktreeId::new("/repos/demo");
        let project = &ProjectId::new("/repos/demo");
        store.add_project(repository, None);
        store.replace_worktrees(
            vec![Worktree::new(
                repository,
                project.clone(),
                "main".to_owned(),
            )],
            project,
            &BTreeSet::new(),
        );
        let cx = gpui::TestAppContext::single();
        cx.update(|cx| {
            crate::workspace_state::set_store_for_test(store, cx);
            begin(repository, project, "main", Stage::PostCreateHook, cx);
            agent_launch::expect_first_tab(repository, agent_launch::FirstTab::BySettings, cx);
            let failure = StageFailure::PostCreateHook {
                did_finish: true,
                said: "exit 1".to_owned(),
            };
            fail(repository, failure, cx);

            dismiss(repository, cx);

            let workspace = crate::workspace_state::saved_workspace(cx).unwrap();
            assert_eq!(workspace.tabs_in(repository).count(), 1);
            assert!(stage_of(repository, cx).is_none());
        });
    }

    #[test]
    fn removing_a_project_stops_its_creates_and_hooks_and_drops_its_failed_stages() {
        use multishell_core::store::{StateFile, WorkspaceStore};

        let folder = tempfile::tempdir().unwrap();
        let (mut store, _) =
            WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
        let [removed, kept] = ["/repos/removed", "/repos/kept"].map(ProjectId::new);
        store.add_project(&removed, None);
        store.add_project(&kept, None);
        let [adding, deleting, failed, kept_adding] =
            ["adding", "deleting", "failed", "kept-adding"].map(WorktreeId::new);
        let cx = gpui::TestAppContext::single();
        cx.update(|cx| {
            crate::workspace_state::set_store_for_test(store, cx);
            begin(&adding, &removed, "a", Stage::AddingWorktree, cx);
            begin(&deleting, &removed, "b", Stage::PreDeleteHook, cx);
            begin(&failed, &removed, "c", Stage::PostCreateHook, cx);
            begin(&kept_adding, &kept, "d", Stage::AddingWorktree, cx);
            let failure = StageFailure::PostCreateHook {
                did_finish: true,
                said: "exit 1".to_owned(),
            };
            fail(&failed, failure, cx);

            crate::projects::remove_project(&removed, cx);

            assert!(is_stopped(&adding, cx) && is_stopped(&deleting, cx));
            assert!(stage_of(&failed, cx).is_none());
            assert!(!is_stopped(&kept_adding, cx));
        });
    }

    #[test]
    fn a_cancel_while_no_hook_or_add_runs_leaves_the_stage_stopped_for_the_next() {
        let folder = &WorktreeId::new("/repos/demo-worktrees/feat");
        let cx = gpui::TestAppContext::single();
        cx.update(|cx| {
            begin(
                folder,
                &ProjectId::new("/repos/demo"),
                "feat",
                Stage::PreCreateHook,
                cx,
            );

            cancel(folder, cx);

            assert!(is_stopped(folder, cx));
        });
    }

    #[test]
    fn a_setup_whose_worktree_was_forgotten_starts_nothing_more() {
        let folder = &WorktreeId::new("/repos/demo-worktrees/feat");
        let cx = gpui::TestAppContext::single();
        cx.update(|cx| {
            begin(
                folder,
                &ProjectId::new("/repos/demo"),
                "feat",
                Stage::LinkingFiles,
                cx,
            );
            assert!(!is_stopped(folder, cx));

            forget(std::slice::from_ref(folder), cx);

            assert!(is_stopped(folder, cx));
        });
    }

    #[test]
    fn only_the_file_lists_and_post_create_hook_hold_back_the_first_tab_until_dismissed() {
        assert!(Stage::LinkingFiles.holds_back_first_tab());
        assert!(Stage::CopyingFiles.holds_back_first_tab());
        assert!(Stage::PostCreateHook.holds_back_first_tab());
        assert!(!Stage::PreCreateHook.holds_back_first_tab());
        assert!(!Stage::AddingWorktree.holds_back_first_tab());
        assert!(!Stage::PreDeleteHook.holds_back_first_tab());
    }

    #[test]
    fn the_sheet_can_cancel_the_pre_create_hook_and_git_add_but_not_the_post_create_hook() {
        assert!(Stage::PreCreateHook.is_cancellable_from_sheet());
        assert!(Stage::AddingWorktree.is_cancellable_from_sheet());
        assert!(!Stage::PostCreateHook.is_cancellable_from_sheet());
    }
}
