//! The create and remove stages under way or failed, keyed by the worktree's path, which a creation
//! has before git makes it. A failed one holds it until Dismiss.

use std::collections::{BTreeMap, BTreeSet};

use gpui::{App, AppContext, Global};
use multishell_core::model::project::ProjectId;
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_daemon::worktrees::FilePlacement;
use uuid::Uuid;

use crate::agent_launch;
use crate::hosts::Hosts;
use crate::workspace_state::listed_worktree;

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

    /// The sheet is gone by the post-create hook, which the pane's Cancel stops.
    pub(super) fn is_cancellable_from_sheet(self) -> bool {
        matches!(self, Stage::PreCreateHook | Stage::AddingWorktree)
    }

    /// As `worktrees show` names it.
    pub(crate) fn word(self) -> &'static str {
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
    SharedSettingsNotRead {
        said: String,
    },
    FilesNotPlaced {
        placement: FilePlacement,
        said: String,
    },
    PostCreateHook {
        has_timed_out: bool,
        said: String,
    },
    PreDeleteHook {
        has_timed_out: bool,
        said: String,
    },
}

impl StageFailure {
    pub(crate) fn said(&self) -> &str {
        match self {
            StageFailure::PostCreateHook { said, .. }
            | StageFailure::PreDeleteHook { said, .. }
            | StageFailure::FilesNotPlaced { said, .. }
            | StageFailure::SharedSettingsNotRead { said } => said,
        }
    }

    /// Of a setup: the worktree's first tab waits for its Dismiss.
    fn holds_back_first_tab(&self) -> bool {
        match self {
            StageFailure::SharedSettingsNotRead { .. }
            | StageFailure::FilesNotPlaced { .. }
            | StageFailure::PostCreateHook { .. } => true,
            StageFailure::PreDeleteHook { .. } => false,
        }
    }

    pub(crate) fn has_timed_out(&self) -> bool {
        matches!(
            self,
            StageFailure::PostCreateHook {
                has_timed_out: true,
                ..
            } | StageFailure::PreDeleteHook {
                has_timed_out: true,
                ..
            }
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WorktreeStage {
    project: ProjectId,
    pub(crate) stage: Stage,
    pub(crate) failure: Option<StageFailure>,
    /// The hook or git add running now, for Cancel to stop.
    operation: Option<Uuid>,
    /// Cancelled, so the stage starts nothing more.
    is_stopped: bool,
    /// Where a create asked for the worktree, once git has listed it elsewhere:
    /// whoever asked still cancels it by this.
    asked_folder: Option<WorktreeId>,
    claim: Uuid,
}

/// What the task that began a stage holds, so it never moves or ends the stage of a worktree made
/// again in the same folder.
#[derive(Debug)]
pub(super) struct StageClaim {
    folder: WorktreeId,
    claim: Uuid,
}

impl StageClaim {
    pub(super) fn folder(&self) -> &WorktreeId {
        &self.folder
    }

    fn stage<'a>(&self, cx: &'a App) -> Option<&'a WorktreeStage> {
        stage_of(&self.folder, cx).filter(|it| it.claim == self.claim)
    }

    fn stage_mut<'a>(&self, cx: &'a mut App) -> Option<&'a mut WorktreeStage> {
        let entry = stages(cx).by_folder.get_mut(&self.folder)?;
        (entry.claim == self.claim).then_some(entry)
    }
}

impl WorktreeStage {
    pub(crate) fn new(
        project: ProjectId,
        stage: Stage,
        failure: Option<StageFailure>,
    ) -> WorktreeStage {
        WorktreeStage {
            project,
            stage,
            failure,
            operation: None,
            is_stopped: false,
            asked_folder: None,
            claim: Uuid::new_v4(),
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

/// The app is creating or removing it, or failed to and waits for its Dismiss. The two below
/// leave out a failed stage, and count an add in a terminal.
pub(crate) fn has_stage(folder: &WorktreeId, cx: &App) -> bool {
    stage_of(folder, cx).is_some()
}

/// A create, a removal or an add in a terminal is writing there, so git would
/// count a half-made tree. A failed stage writes nothing until its Dismiss.
pub(crate) fn is_being_written(folder: &WorktreeId, cx: &App) -> bool {
    stage_of(folder, cx).is_some_and(|it| it.failure.is_none())
        || listed_worktree(folder, cx).is_some_and(|it| it.is_initializing)
}

/// The app or a terminal is still creating it: its branch stands where it was
/// started, which would read as merged.
pub(crate) fn is_being_made(worktree: &Worktree, cx: &App) -> bool {
    worktree.is_initializing
        || stage_of(worktree.id(), cx)
            .is_some_and(|it| it.stage.is_creation() && it.failure.is_none())
}

/// `None` where the folder already has a stage, which refuses a second.
pub(super) fn begin(
    folder: &WorktreeId,
    project: &ProjectId,
    stage: Stage,
    cx: &mut App,
) -> Option<StageClaim> {
    let stages = stages(cx);
    if stages.by_folder.contains_key(folder) {
        return None;
    }
    let begun = WorktreeStage::new(project.clone(), stage, None);
    let claim = begun.claim;
    stages.by_folder.insert(folder.clone(), begun);
    cx.refresh_windows();
    Some(StageClaim {
        folder: folder.clone(),
        claim,
    })
}

/// The next stage, and the operation Cancel stops where it has one.
pub(super) fn advance(claim: &StageClaim, stage: Stage, operation: Option<Uuid>, cx: &mut App) {
    if let Some(entry) = claim.stage_mut(cx) {
        entry.stage = stage;
        entry.operation = operation;
    }
    cx.refresh_windows();
}

/// To the path git listed it at, where that differs from the one asked for.
pub(super) fn rekey(claim: &mut StageClaim, to: &WorktreeId, cx: &mut App) {
    if claim.folder == *to || claim.stage(cx).is_none() {
        return;
    }
    let from = std::mem::replace(&mut claim.folder, to.clone());
    let stages = stages(cx);
    if let Some(mut entry) = stages.by_folder.remove(&from) {
        entry.asked_folder = Some(from);
        stages.by_folder.insert(to.clone(), entry);
    }
}

/// Cancelled, or forgotten with its worktree: a creation starts no hook, add or
/// file list after it, and a removal does not go past its pre-delete hook.
pub(super) fn is_stopped(claim: &StageClaim, cx: &App) -> bool {
    claim.stage(cx).is_none_or(|it| it.is_stopped)
}

pub(super) fn fail(claim: &StageClaim, failure: StageFailure, cx: &mut App) {
    if let Some(entry) = claim.stage_mut(cx) {
        entry.failure = Some(failure);
        entry.operation = None;
    }
    cx.refresh_windows();
}

/// Done: the worktree is the user's again.
pub(super) fn end(claim: &StageClaim, cx: &mut App) {
    if claim.stage(cx).is_some() {
        remove(&claim.folder, cx);
    }
}

/// Ends a setup and opens the first tab that waited for it.
pub(super) fn end_setup(claim: &StageClaim, cx: &mut App) {
    if claim.stage(cx).is_some() {
        remove(&claim.folder, cx);
        agent_launch::open_held_back_tab(&claim.folder, cx);
    }
}

fn remove(folder: &WorktreeId, cx: &mut App) {
    stages(cx).by_folder.remove(folder);
    cx.refresh_windows();
}

/// The pane's Dismiss after a failure: a setup dismissed hands over the first
/// tab as one that ended does.
pub(crate) fn dismiss(folder: &WorktreeId, cx: &mut App) {
    let failure = stage_of(folder, cx).and_then(|it| it.failure.as_ref());
    let held_back = failure.is_some_and(StageFailure::holds_back_first_tab);
    remove(folder, cx);
    if held_back {
        agent_launch::open_held_back_tab(folder, cx);
    }
}

/// Stops the stage's hook or add, or the next one where none runs yet; the
/// stage's own task then ends it.
pub(super) fn cancel(folder: &WorktreeId, cx: &mut App) {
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
pub(super) fn forget(folders: &[WorktreeId], cx: &mut App) {
    for folder in folders {
        cancel(folder, cx);
        remove(folder, cx);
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
            remove(&folder, cx);
        } else {
            cancel(&folder, cx);
        }
    }
}

/// Kept listed until the removal ends, though git lists them no more.
pub(super) fn removals_outliving_their_record(cx: &App) -> BTreeSet<WorktreeId> {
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

/// A failed removal runs no more, and its worktree is still there.
pub(super) fn folders_being_removed(cx: &App) -> Vec<&WorktreeId> {
    let Some(stages) = cx.try_global::<WorktreeStages>() else {
        return Vec::new();
    };
    stages
        .by_folder
        .iter()
        .filter(|(_, entry)| !entry.stage.is_creation() && entry.failure.is_none())
        .map(|(folder, _)| folder)
        .collect()
}

#[cfg(test)]
pub(crate) fn begin_for_test(folder: &WorktreeId, project: &ProjectId, stage: Stage, cx: &mut App) {
    let _refused_where_one_runs = begin(folder, project, stage, cx);
}

#[cfg(test)]
pub(crate) fn fail_for_test(folder: &WorktreeId, failure: StageFailure, cx: &mut App) {
    let claim = stage_of(folder, cx).unwrap().claim;
    let folder = folder.clone();
    fail(&StageClaim { folder, claim }, failure, cx);
}

#[cfg(test)]
pub(crate) fn begin_creation_for_test(folder: &WorktreeId, project: &ProjectId, cx: &mut App) {
    begin_for_test(folder, project, Stage::PreCreateHook, cx);
}

#[cfg(test)]
pub(super) fn folders_for_test(cx: &App) -> Vec<WorktreeId> {
    let stages = cx.try_global::<WorktreeStages>();
    let folders = stages.into_iter().flat_map(|it| it.by_folder.keys());
    folders.cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_creation_git_lists_elsewhere_is_still_cancelled_by_the_folder_asked_for() {
        let (asked, listed) = (WorktreeId::new("/links/new"), WorktreeId::new("/repos/new"));
        gpui::TestAppContext::single().update(|cx| {
            let project = ProjectId::new("/repos/demo");
            let mut claim = begin(&asked, &project, Stage::PreCreateHook, cx).unwrap();

            rekey(&mut claim, &listed, cx);

            cancel(&asked, cx);
            assert!(is_stopped(&claim, cx) && has_stage(&listed, cx));
        });
    }

    #[test]
    fn dismissing_a_failed_post_create_hook_opens_the_first_tab_it_held_back() {
        use std::collections::BTreeSet;

        use multishell_core::model::worktree::Worktree;

        let (_folder, mut store) = crate::workspace_state::empty_store_for_test();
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
            begin_for_test(repository, project, Stage::PostCreateHook, cx);
            agent_launch::expect_first_tab(repository, agent_launch::FirstTab::BySettings, cx);
            let failure = StageFailure::PostCreateHook {
                has_timed_out: false,
                said: "exit 1".to_owned(),
            };
            fail_for_test(repository, failure, cx);

            dismiss(repository, cx);

            let workspace = crate::workspace_state::saved_workspace(cx).unwrap();
            assert_eq!(workspace.tabs_in(repository).count(), 1);
            assert!(!has_stage(repository, cx));
        });
    }

    #[test]
    fn removing_a_project_stops_its_creates_and_hooks_and_drops_its_failed_stages() {
        let (_folder, mut store) = crate::workspace_state::empty_store_for_test();
        let [removed, kept] = ["/repos/removed", "/repos/kept"].map(ProjectId::new);
        store.add_project(&removed, None);
        store.add_project(&kept, None);
        let [adding, deleting, failed, kept_adding] =
            ["adding", "deleting", "failed", "kept-adding"].map(WorktreeId::new);
        let cx = gpui::TestAppContext::single();
        cx.update(|cx| {
            crate::workspace_state::set_store_for_test(store, cx);
            let adding = begin(&adding, &removed, Stage::AddingWorktree, cx).unwrap();
            let deleting = begin(&deleting, &removed, Stage::PreDeleteHook, cx).unwrap();
            begin_for_test(&failed, &removed, Stage::PostCreateHook, cx);
            let kept_adding = begin(&kept_adding, &kept, Stage::AddingWorktree, cx).unwrap();
            let failure = StageFailure::PostCreateHook {
                has_timed_out: false,
                said: "exit 1".to_owned(),
            };
            fail_for_test(&failed, failure, cx);

            crate::projects::remove_project(&removed, cx);

            assert!(is_stopped(&adding, cx) && is_stopped(&deleting, cx));
            assert!(!has_stage(&failed, cx));
            assert!(!is_stopped(&kept_adding, cx));
        });
    }

    #[test]
    fn a_cancel_while_no_hook_or_add_runs_leaves_the_stage_stopped_for_the_next() {
        let folder = &WorktreeId::new("/repos/demo-worktrees/feat");
        let cx = gpui::TestAppContext::single();
        cx.update(|cx| {
            let claim = begin(
                folder,
                &ProjectId::new("/repos/demo"),
                Stage::PreCreateHook,
                cx,
            )
            .unwrap();

            cancel(folder, cx);

            assert!(is_stopped(&claim, cx));
        });
    }

    #[test]
    fn a_setup_whose_worktree_was_forgotten_starts_nothing_more() {
        let folder = &WorktreeId::new("/repos/demo-worktrees/feat");
        let cx = gpui::TestAppContext::single();
        cx.update(|cx| {
            let claim = begin(
                folder,
                &ProjectId::new("/repos/demo"),
                Stage::LinkingFiles,
                cx,
            )
            .unwrap();
            assert!(!is_stopped(&claim, cx));

            forget(std::slice::from_ref(folder), cx);

            assert!(is_stopped(&claim, cx));
        });
    }

    #[test]
    fn the_sheet_can_cancel_the_pre_create_hook_and_git_add_but_not_the_post_create_hook() {
        assert!(Stage::PreCreateHook.is_cancellable_from_sheet());
        assert!(Stage::AddingWorktree.is_cancellable_from_sheet());
        assert!(!Stage::PostCreateHook.is_cancellable_from_sheet());
    }
}
