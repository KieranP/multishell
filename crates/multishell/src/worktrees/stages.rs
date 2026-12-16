//! The create and remove stages under way or failed, keyed by the worktree's
//! path, which a pending creation has before git makes it. A failed stage
//! holds its worktree until Dismiss; see Docs/design/worktrees/creating-and-removing.md.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use gpui::{App, AppContext, Global};
use multishell_core::model::project::ProjectId;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::on_disk::comparable_path;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::agent_launch;
use crate::alert_words::AlertWords;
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
    pub(crate) fn is_creation(self) -> bool {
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
    pub(crate) fn holds_back_first_tab(self) -> bool {
        matches!(
            self,
            Stage::LinkingFiles | Stage::CopyingFiles | Stage::PostCreateHook
        )
    }

    /// The sheet is gone by the post-create hook, which the pane's Cancel stops.
    pub(crate) fn is_cancellable_from_sheet(self) -> bool {
        matches!(self, Stage::PreCreateHook | Stage::AddingWorktree)
    }
}

impl Stage {
    /// As Swift's `worktrees show` named it.
    fn wire_name(self) -> &'static str {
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
    NotRemoved(AlertWords),
}

impl StageFailure {
    pub(crate) fn said(&self) -> &str {
        match self {
            StageFailure::PostCreateHook { said, .. }
            | StageFailure::PreDeleteHook { said, .. }
            | StageFailure::FilesNotPlaced { said } => said,
            StageFailure::NotRemoved(words) => &words.message,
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
        }
    }
}

#[derive(Default)]
pub(crate) struct WorktreeStages {
    by_folder: BTreeMap<PathBuf, WorktreeStage>,
    /// A creation the detail area shows, before its worktree is in the store.
    shown_creation: Option<PathBuf>,
}

impl Global for WorktreeStages {}

fn stages(cx: &mut App) -> &mut WorktreeStages {
    cx.default_global::<WorktreeStages>()
}

pub(crate) fn stage_of<'a>(folder: &Path, cx: &'a App) -> Option<&'a WorktreeStage> {
    cx.try_global::<WorktreeStages>()?.by_folder.get(folder)
}

/// A create, a removal or an add in a terminal is writing there, so git would
/// count a half-made tree. A failed stage writes nothing until its Dismiss.
pub(crate) fn is_being_written(folder: &Path, cx: &App) -> bool {
    stage_of(folder, cx).is_some_and(|it| it.failure.is_none())
        || saved_workspace(cx)
            .and_then(|workspace| workspace.worktree(folder))
            .is_some_and(|it| it.is_initializing)
}

/// `false` where the folder already has a stage, which refuses a second.
pub(crate) fn begin(
    folder: &Path,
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
        folder.to_path_buf(),
        WorktreeStage {
            project: project.clone(),
            branch: branch.to_owned(),
            stage,
            failure: None,
            operation: None,
            is_stopped: false,
        },
    );
    cx.refresh_windows();
    true
}

/// The next stage, and the operation Cancel stops where it has one.
pub(crate) fn advance(folder: &Path, stage: Stage, operation: Option<Uuid>, cx: &mut App) {
    if let Some(entry) = stages(cx).by_folder.get_mut(folder) {
        entry.stage = stage;
        entry.operation = operation;
    }
    cx.refresh_windows();
}

/// To the path git listed it at, where that differs from the one asked for.
pub(crate) fn rekey(from: &Path, to: &Path, cx: &mut App) {
    let stages = stages(cx);
    if let Some(entry) = stages.by_folder.remove(from) {
        stages.by_folder.insert(to.to_path_buf(), entry);
    }
}

/// Cancelled, so a creation starts no hook or add after it and a removal
/// does not go past its pre-delete hook.
pub(crate) fn is_stopped(folder: &Path, cx: &App) -> bool {
    stage_of(folder, cx).is_some_and(|it| it.is_stopped)
}

pub(crate) fn fail(folder: &Path, failure: StageFailure, cx: &mut App) {
    if let Some(entry) = stages(cx).by_folder.get_mut(folder) {
        entry.failure = Some(failure);
        entry.operation = None;
    }
    cx.refresh_windows();
}

/// Done, or dismissed after a failure: the worktree is the user's again.
pub(crate) fn end(folder: &Path, cx: &mut App) {
    let stages = stages(cx);
    stages.by_folder.remove(folder);
    if stages.shown_creation.as_deref() == Some(folder) {
        stages.shown_creation = None;
    }
    cx.refresh_windows();
}

/// The pane's Dismiss after a failure: a setup dismissed hands over the first
/// tab as one that ended does.
pub(crate) fn dismiss(folder: &Path, cx: &mut App) {
    let held_back = stage_of(folder, cx).is_some_and(|it| it.stage.holds_back_first_tab());
    end(folder, cx);
    if held_back {
        agent_launch::open_held_back_tab(folder, cx);
    }
}

/// Stops the stage's hook or add, or the next one where none runs yet; the
/// stage's own task then ends it.
pub(crate) fn cancel(folder: &Path, cx: &mut App) {
    let Some(entry) = stages(cx).by_folder.get_mut(folder) else {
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
    let staged: Vec<(PathBuf, bool)> = stages(cx)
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
        if shown_creation(cx) == Some(folder.as_path()) {
            show_creation(None, cx);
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
pub(crate) fn is_removal_running_at(folder: &Path, cx: &App) -> bool {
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

/// Creations not yet in the store, for their project's pending rows.
pub(crate) fn pending_creations(project: &ProjectId, cx: &App) -> Vec<(PathBuf, WorktreeStage)> {
    let Some(stages) = cx.try_global::<WorktreeStages>() else {
        return Vec::new();
    };
    stages
        .by_folder
        .iter()
        .filter(|(_, entry)| entry.project == *project && entry.stage.is_creation())
        .map(|(folder, entry)| (folder.clone(), entry.clone()))
        .collect()
}

pub(crate) fn show_creation(folder: Option<&Path>, cx: &mut App) {
    stages(cx).shown_creation = folder.map(Path::to_path_buf);
    cx.refresh_windows();
}

#[cfg(test)]
pub(crate) fn show_running_creation_for_test(folder: &Path, project: &ProjectId, cx: &mut App) {
    begin(folder, project, "new", Stage::PreCreateHook, cx);
    show_creation(Some(folder), cx);
}

pub(crate) fn shown_creation(cx: &App) -> Option<&Path> {
    cx.try_global::<WorktreeStages>()?.shown_creation.as_deref()
}

/// The `operation` of `worktrees show`.
pub(crate) fn operation_record(stage: &WorktreeStage) -> Value {
    let mut record = json!({
        "stage": stage.stage.wire_name(),
        "isRunning": stage.failure.is_none(),
        "didTimeOut": stage.failure.as_ref().is_some_and(StageFailure::did_time_out),
    });
    if let Some(failure) = &stage.failure {
        record["failure"] = json!(failure.said());
    }
    record
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn dismissing_a_failed_post_create_hook_opens_the_first_tab_it_held_back() {
        use std::collections::BTreeSet;

        use multishell_core::model::worktree::Worktree;
        use multishell_core::store::{StateFile, WorkspaceStore};

        let folder = tempfile::tempdir().unwrap();
        let (mut store, _) =
            WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
        let repository = Path::new("/repos/demo");
        store.add_project(repository, None);
        store.replace_worktrees(
            vec![Worktree::new(
                repository,
                repository.to_path_buf(),
                "main".to_owned(),
            )],
            repository,
            &BTreeSet::new(),
        );
        let cx = gpui::TestAppContext::single();
        cx.update(|cx| {
            crate::workspace_state::set_store_for_test(store, cx);
            begin(
                repository,
                &repository.to_path_buf(),
                "main",
                Stage::PostCreateHook,
                cx,
            );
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
        let [removed, kept] = ["/repos/removed", "/repos/kept"].map(PathBuf::from);
        store.add_project(&removed, None);
        store.add_project(&kept, None);
        let [adding, deleting, failed, kept_adding] =
            ["adding", "deleting", "failed", "kept-adding"].map(PathBuf::from);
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
            show_creation(Some(&adding), cx);

            crate::projects::remove_project(&removed, cx);

            assert!(is_stopped(&adding, cx) && is_stopped(&deleting, cx));
            assert!(stage_of(&failed, cx).is_none());
            assert_eq!(shown_creation(cx), None);
            assert!(!is_stopped(&kept_adding, cx));
        });
    }

    #[test]
    fn a_cancel_while_no_hook_or_add_runs_leaves_the_stage_stopped_for_the_next() {
        let folder = Path::new("/repos/demo-worktrees/feat");
        let cx = gpui::TestAppContext::single();
        cx.update(|cx| {
            begin(
                folder,
                &Path::new("/repos/demo").to_path_buf(),
                "feat",
                Stage::PreCreateHook,
                cx,
            );

            cancel(folder, cx);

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

    #[test]
    fn a_failed_stage_is_described_as_stopped_with_what_it_said() {
        let stage = WorktreeStage::new(
            Path::new("/code/widgets").to_path_buf(),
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
}
