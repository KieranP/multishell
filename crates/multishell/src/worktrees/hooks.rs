//! A project's four worktree hooks as the daemon runs them: what each is
//! told and where it starts; see docs/design/hooks.md.

use multishell_core::model::worktree::WorktreeId;
use std::path::PathBuf;
use strum::VariantArray;

use gpui::AsyncApp;
use multishell_core::model::project::{Project, ProjectId};
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::model::worktree_placeholder::WorktreePlaceholder;
use multishell_core::trimming::trimmed_of_all_whitespace_or_none;
use multishell_daemon::worktrees::{HookFailure, HookRun};
use multishell_daemon::{Client, ClientError, RequestFailure};
use uuid::Uuid;

use super::stages::{self, Stage, StageClaim};
use crate::dialogs::alert_words::{ending_of, said_then_ending};
use crate::shared_settings::{ProjectNotRead, read_project_now};
use crate::words::t;
use crate::workspace_state::saved_workspace;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HookStage {
    PreCreate,
    PostCreate,
    PreDelete,
    PostDelete,
}

/// The worktree a hook runs for, which a pre-create hook runs before git makes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct HookWorktree {
    pub(super) folder: WorktreeId,
    pub(super) branch: String,
    /// `None` where it has no port block, which leaves `MULTISHELL_PORT` unset.
    pub(super) port: Option<u16>,
}

/// What a hook is told, in the order the Hooks page lists it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, VariantArray)]
pub(crate) enum HookVariable {
    ProjectPath,
    ProjectName,
    WorktreePath,
    Branch,
    Port,
}

impl HookVariable {
    pub(crate) const ALL: &[Self] = Self::VARIANTS;

    /// The name an action reads the same value by.
    pub(crate) fn name(self) -> &'static str {
        match self {
            HookVariable::ProjectPath => WorktreePlaceholder::ProjectPath,
            HookVariable::ProjectName => WorktreePlaceholder::ProjectName,
            HookVariable::WorktreePath => WorktreePlaceholder::WorktreePath,
            HookVariable::Branch => WorktreePlaceholder::Branch,
            HookVariable::Port => WorktreePlaceholder::Port,
        }
        .variable()
    }

    fn value(self, project: &Project, worktree: &HookWorktree) -> Option<String> {
        match self {
            HookVariable::ProjectPath => Some(project.folder().display().to_string()),
            HookVariable::ProjectName => Some(project.name()),
            HookVariable::WorktreePath => Some(worktree.folder.display().to_string()),
            HookVariable::Branch => Some(worktree.branch.clone()),
            HookVariable::Port => worktree.port.map(|it| it.to_string()),
        }
    }
}

/// `None` where the stage's field is blank, which runs nothing.
fn hook_run(
    stage: HookStage,
    project: &Project,
    worktree: &HookWorktree,
    workspace: &SavedWorkspace,
) -> Option<HookRun> {
    let script = stage.script(project)?;
    let mut environment = Vec::new();
    let mut unset = Vec::new();
    for &variable in HookVariable::ALL {
        let name = variable.name().to_owned();
        match variable.value(project, worktree) {
            Some(value) => environment.push((name, value)),
            None => unset.push(name),
        }
    }
    let (directory, directory_if_gone) = working_directory(stage, project.id(), &worktree.folder);
    Some(HookRun {
        script: script.to_owned(),
        directory,
        environment,
        unset,
        timeout: workspace.project_hook_timeout(),
        directory_if_gone,
        shell: workspace.shell_path_for(project).map(PathBuf::from),
    })
}

/// The pre-create hook where one is set, else git's add.
pub(super) fn first_creation_stage(project: &Project) -> Stage {
    match HookStage::PreCreate.script(project) {
        Some(_) => Stage::PreCreateHook,
        None => Stage::AddingWorktree,
    }
}

pub(super) fn first_removal_stage(project: &Project, moves_to_trash: bool) -> Stage {
    match HookStage::PreDelete.script(project) {
        Some(_) => Stage::PreDeleteHook,
        None => Stage::RemovingWorktree { moves_to_trash },
    }
}

impl HookStage {
    /// `None` where the project's field for it is blank.
    pub(super) fn script(self, project: &Project) -> Option<&str> {
        let settings = &project.settings;
        let script = match self {
            HookStage::PreCreate => &settings.pre_create_hook,
            HookStage::PostCreate => &settings.post_create_hook,
            HookStage::PreDelete => &settings.pre_delete_hook,
            HookStage::PostDelete => &settings.post_delete_hook,
        };
        trimmed_of_all_whitespace_or_none(script)
    }

    fn shown_as(self) -> Stage {
        match self {
            HookStage::PreCreate => Stage::PreCreateHook,
            HookStage::PostCreate => Stage::PostCreateHook,
            HookStage::PreDelete => Stage::PreDeleteHook,
            HookStage::PostDelete => Stage::PostDeleteHook,
        }
    }
}

/// Runs the project's hook for `stage`, read now so a file edited since its yes
/// runs nothing. `Stopped` once the project has gone, as its hook had no say.
pub(super) async fn run_stage_hook(
    stage: HookStage,
    project: &ProjectId,
    worktree: &HookWorktree,
    claim: &StageClaim,
    client: &Client,
    cx: &mut AsyncApp,
) -> Result<(), HookFailure> {
    let project = match read_project_now(project, client, cx).await {
        Ok(project) => project,
        Err(ProjectNotRead::ProjectGone) => return Err(stopped_before_it_ran()),
        Err(ProjectNotRead::FileUnread { problem }) => {
            return Err(HookFailure::Unstarted(problem));
        }
    };
    if cx.update(|cx| stages::is_stopped(claim, cx)) {
        return Err(stopped_before_it_ran());
    }
    let run = cx.update(|cx| {
        saved_workspace(cx).map(|workspace| hook_run(stage, &project.in_force, worktree, workspace))
    });
    let run = match run {
        None => return Err(stopped_before_it_ran()),
        Some(None) => return Ok(()),
        Some(Some(run)) => run,
    };
    let hook = Uuid::new_v4();
    cx.update(|cx| stages::advance(claim, stage.shown_as(), Some(hook), cx));
    match client.run_hook(hook, run).await {
        Ok(()) => Ok(()),
        Err(ClientError::Refused(RequestFailure::Hook(failure))) => Err(failure),
        Err(other) => Err(HookFailure::Unstarted(other.to_string())),
    }
}

fn stopped_before_it_ran() -> HookFailure {
    HookFailure::Stopped {
        message: String::new(),
    }
}

/// How an alert's title ends: "its hook failed", "did not finish" or "was stopped".
pub(super) fn hook_outcome(failure: &HookFailure) -> String {
    match failure {
        HookFailure::Failed { .. } | HookFailure::Unstarted(_) => t!("error-hook-failed"),
        HookFailure::TimedOut { .. } => t!("error-hook-did-not-finish"),
        HookFailure::Stopped { .. } => t!("error-hook-was-stopped"),
    }
}

/// What a failed hook printed, then how it ended, for its pane and its alerts.
pub(super) fn hook_report(failure: &HookFailure) -> String {
    let (said, ending) = match failure {
        HookFailure::Failed { message, exit } => (message, ending_of(*exit)),
        HookFailure::TimedOut { message, after } => {
            (message, t!("hook-stopped-after", seconds = after.as_secs()))
        }
        HookFailure::Stopped { message } => (message, t!("hook-stopped-by-you")),
        HookFailure::Unstarted(_) => return failure.to_string(),
    };
    said_then_ending(said, ending)
}

/// The worktree once it exists and until it is gone, else the project. A
/// pre-delete hook's worktree may be gone already, which only its host can tell.
fn working_directory(
    stage: HookStage,
    project: &ProjectId,
    worktree: &WorktreeId,
) -> (PathBuf, Option<PathBuf>) {
    match stage {
        HookStage::PostCreate => (worktree.to_path_buf(), None),
        HookStage::PreDelete => (worktree.to_path_buf(), Some(project.to_path_buf())),
        HookStage::PreCreate | HookStage::PostDelete => (project.to_path_buf(), None),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::path::Path;
    use std::time::Duration;

    use multishell_subprocess::program_exit::ProgramExit;

    use super::*;

    fn project_with(set: impl FnOnce(&mut Project)) -> Project {
        let mut project = Project::new(Path::new("/repos/widgets"));
        set(&mut project);
        project
    }

    fn feat(port: Option<u16>) -> HookWorktree {
        HookWorktree {
            folder: WorktreeId::new("/repos/widgets-worktrees/feat"),
            branch: "feat".to_owned(),
            port,
        }
    }

    #[test]
    fn a_create_or_removal_with_no_hook_set_starts_at_git() {
        let blank = project_with(|it| it.settings.pre_create_hook = "\n\u{200b}".to_owned());
        let hooked = project_with(|it| {
            it.settings.pre_create_hook = "make".to_owned();
            it.settings.pre_delete_hook = "make clean".to_owned();
        });

        assert_eq!(first_creation_stage(&blank), Stage::AddingWorktree);
        assert_eq!(first_creation_stage(&hooked), Stage::PreCreateHook);
        assert_eq!(
            first_removal_stage(&blank, true),
            Stage::RemovingWorktree {
                moves_to_trash: true
            }
        );
        assert_eq!(first_removal_stage(&hooked, false), Stage::PreDeleteHook);
    }

    #[test]
    fn a_failed_hook_says_what_it_printed_then_how_it_ended() {
        let ended = |message: &str, exit| {
            hook_report(&HookFailure::Failed {
                message: message.to_owned(),
                exit,
            })
        };
        let failed = |message: &str, status| ended(message, ProgramExit::Code(status));
        let killed = |message: &str| ended(message, ProgramExit::Signal(9));
        let timed_out = |message: &str, seconds| {
            hook_report(&HookFailure::TimedOut {
                message: message.to_owned(),
                after: Duration::from_secs(seconds),
            })
        };

        assert_eq!(
            failed("missing .env", 3),
            "missing .env\n\nExited with status 3."
        );
        assert_eq!(failed("", 1), "Exited with status 1 and printed nothing.");
        assert_eq!(killed("installing"), "installing\n\nEnded by a signal.");
        assert_eq!(killed(""), "Ended by a signal and printed nothing.");
        assert_eq!(
            timed_out("installing", 120),
            "installing\n\nStopped after 120 seconds, the hook timeout."
        );
        assert_eq!(
            timed_out("", 1),
            "Stopped after 1 second, the hook timeout and printed nothing."
        );
    }

    #[test]
    fn a_blank_hook_runs_nothing() {
        let project = project_with(|it| it.settings.post_create_hook = "  \n".to_owned());
        assert_eq!(
            hook_run(
                HookStage::PostCreate,
                &project,
                &feat(None),
                &SavedWorkspace::default()
            ),
            None
        );
    }

    #[test]
    fn a_hook_is_told_its_project_worktree_branch_and_port() {
        let project = project_with(|it| it.settings.post_create_hook = "npm ci\n".to_owned());

        let run = hook_run(
            HookStage::PostCreate,
            &project,
            &feat(Some(3100)),
            &SavedWorkspace::default(),
        )
        .unwrap();

        assert_eq!(run.script, "npm ci");
        assert_eq!(
            run.environment,
            [
                ("MULTISHELL_PROJECT_PATH", "/repos/widgets"),
                ("MULTISHELL_PROJECT_NAME", "widgets"),
                ("MULTISHELL_WORKTREE_PATH", "/repos/widgets-worktrees/feat"),
                ("MULTISHELL_BRANCH", "feat"),
                ("MULTISHELL_PORT", "3100"),
            ]
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
        );
        assert!(run.unset.is_empty());
        assert_eq!(run.directory, Path::new("/repos/widgets-worktrees/feat"));
    }

    #[test]
    fn every_variable_a_hook_is_listed_as_getting_has_a_value_of_its_own() {
        let project = project_with(|it| it.settings.post_create_hook = "npm ci".to_owned());

        let environment = hook_run(
            HookStage::PostCreate,
            &project,
            &feat(Some(3100)),
            &SavedWorkspace::default(),
        )
        .unwrap()
        .environment;

        let names: Vec<&str> = environment.iter().map(|(name, _)| name.as_str()).collect();
        let values: HashSet<&str> = environment
            .iter()
            .map(|(_, value)| value.as_str())
            .collect();
        assert!(
            names
                .iter()
                .copied()
                .eq(HookVariable::ALL.iter().copied().map(HookVariable::name))
        );
        assert_eq!(values.len(), names.len(), "{environment:?}");
    }

    #[test]
    fn a_worktree_with_no_port_block_has_its_port_unset_rather_than_inherited() {
        let project = project_with(|it| it.settings.pre_create_hook = "true".to_owned());

        let run = hook_run(
            HookStage::PreCreate,
            &project,
            &feat(None),
            &SavedWorkspace::default(),
        )
        .unwrap();

        assert!(
            !run.environment
                .iter()
                .any(|(name, _)| name == "MULTISHELL_PORT")
        );
        assert_eq!(run.unset, ["MULTISHELL_PORT"]);
    }

    #[test]
    fn a_hook_starts_through_the_projects_shell_else_the_global_one() {
        let mut project = project_with(|it| it.settings.pre_delete_hook = "true".to_owned());
        let workspace = SavedWorkspace {
            preferred_shell_id: Some("/bin/bash".to_owned()),
            ..SavedWorkspace::default()
        };
        let shell = |project: &Project| {
            hook_run(HookStage::PreDelete, project, &feat(None), &workspace)
                .unwrap()
                .shell
        };

        assert_eq!(shell(&project), Some(PathBuf::from("/bin/bash")));
        project.settings.preferred_shell_id = Some("/opt/fish".to_owned());
        assert_eq!(shell(&project), Some(PathBuf::from("/opt/fish")));
    }

    #[test]
    fn hooks_before_creation_and_after_deletion_start_in_the_project() {
        let project = &ProjectId::new("/repos/widgets");
        let worktree = &WorktreeId::new("/repos/widgets-worktrees/gone");
        let starts_in = |stage| working_directory(stage, project, worktree);
        assert_eq!(
            starts_in(HookStage::PreCreate),
            (project.to_path_buf(), None)
        );
        assert_eq!(
            starts_in(HookStage::PostDelete),
            (project.to_path_buf(), None)
        );
        assert_eq!(
            starts_in(HookStage::PostCreate),
            (worktree.to_path_buf(), None)
        );
    }

    #[test]
    fn a_pre_delete_hook_leaves_its_host_to_judge_whether_the_worktree_is_there() {
        let project = &ProjectId::new("/repos/widgets");
        let worktree = &WorktreeId::new("/repos/widgets-worktrees/feat");
        assert_eq!(
            working_directory(HookStage::PreDelete, project, worktree),
            (worktree.to_path_buf(), Some(project.to_path_buf()))
        );
    }
}
