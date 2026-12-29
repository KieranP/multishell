//! Open in Editor: what the editor chosen in Settings does with a worktree or
//! one of its files, and the alert where it can do nothing.

mod choice;

use std::path::{Path, PathBuf};

use gpui::{App, AppContext as _, Task};
use multishell_core::integrations::editors::FilePlace;
use multishell_core::model::worktree::WorktreeId;
#[cfg(not(test))]
use multishell_daemon::ClientError;
use multishell_daemon::{EditorRun, EditorRunFailure};

use choice::{
    EditorFacts, EditorLaunch, EditorProblem, EditorTarget, display_name, editor_launch,
    file_launch,
};

use crate::agent_launch::shell_name;
use crate::dialogs::alert_words::{command_failure_words, how_it_exited, open_failure_words};
use crate::dialogs::alerts::alert_in_main_window;
use crate::editor_detection::known_editors;
#[cfg(not(test))]
use crate::hosts::Hosts;
use crate::hosts::is_on_this_machine;
use crate::words::t;
use crate::workspace_state::{change, saved_workspace};
use crate::worktrees::{has_stage, require_folder, select_or_alert};

/// Nothing while the worktree is being created or removed, its folder being
/// half made or about to go. No editor is started on a missing one.
pub(crate) fn open_worktree_in_editor(worktree: &WorktreeId, cx: &mut App) {
    let target = EditorTarget::Worktree(worktree);
    let Some(launch) = with_editor_facts(cx, |facts| editor_launch(target, facts)) else {
        return;
    };
    match launch {
        Err(problem @ EditorProblem::NoneChosen) => alert(&problem, cx),
        _ if has_stage(worktree, cx) || !require_folder(worktree, cx) => {}
        Err(problem) => alert(&problem, cx),
        Ok(launch) => open(launch, target, worktree, cx),
    }
}

/// A file of `worktree`, or one a pane of it named, at `place` where the
/// editor takes one. Nothing for a remote project, whose files are not here.
pub(crate) fn open_file_in_editor(
    worktree: &WorktreeId,
    file: &Path,
    place: Option<FilePlace>,
    cx: &mut App,
) {
    if !is_on_this_machine(worktree, cx) {
        return;
    }
    let has_stage = has_stage(worktree, cx);
    let launch = with_editor_facts(cx, |facts| file_launch(file, place, has_stage, facts));
    match launch {
        None => {}
        Some(Err(problem)) => alert(&problem, cx),
        Some(Ok(launch)) if launch.starts_a_shell() && !require_folder(worktree, cx) => {}
        Some(Ok(launch)) => open(
            launch,
            EditorTarget::File { path: file, place },
            worktree,
            cx,
        ),
    }
}

fn with_editor_facts<T>(cx: &App, read: impl FnOnce(&EditorFacts<'_>) -> T) -> Option<T> {
    let workspace = saved_workspace(cx)?;
    Some(read(&EditorFacts {
        chosen: workspace.global_editor_id(),
        detection: &known_editors(cx),
        custom_command: &workspace.custom_editor_command,
        shell_name: &shell_name(None, cx),
    }))
}

fn open(launch: EditorLaunch, target: EditorTarget<'_>, worktree: &WorktreeId, cx: &mut App) {
    let Some(workspace) = saved_workspace(cx) else {
        return;
    };
    let name = workspace
        .global_editor_id()
        .map(display_name)
        .unwrap_or_default();
    let opening = match launch {
        EditorLaunch::Application { bundle_identifier } => named(
            name,
            multishell_platform::open_in_application(bundle_identifier, target.path(), cx),
            command_failure_words,
            cx,
        ),
        EditorLaunch::TextEditor => named(
            t!("editor-text-editor"),
            multishell_platform::open_in_text_editor(target.path(), cx),
            |failure| open_failure_words(failure, t!("error-no-text-editor")),
            cx,
        ),
        EditorLaunch::BackgroundCommand { editor } => {
            let run = EditorRun {
                editor: editor.to_owned(),
                target: target.path().to_path_buf(),
                place: target.place(),
                directory: worktree.to_path_buf(),
                shell: workspace
                    .project_of(worktree)
                    .and_then(|project| workspace.shell_path_for(project))
                    .map(PathBuf::from),
            };
            let running = run_editor(run, cx);
            cx.background_spawn(async move {
                running.await.map_err(|failure| problem_of(failure, name))
            })
        }
        EditorLaunch::Tab { title, command } => {
            change(cx, |store| store.open_titled_tab(worktree, &title, command));
            select_or_alert(worktree, cx);
            return;
        }
    };
    cx.spawn(async move |cx| {
        if let Err(problem) = opening.await {
            cx.update(|cx| alert(&problem, cx));
        }
    })
    .detach();
}

/// An application's opening, its failure under the name the alert gives.
fn named<Failure: Send + 'static>(
    name: String,
    opening: Task<Result<(), Failure>>,
    words: fn(Failure) -> String,
    cx: &App,
) -> Task<Result<(), EditorProblem>> {
    cx.background_spawn(async move {
        opening.await.map_err(|failure| EditorProblem::Failed {
            name,
            words: words(failure),
        })
    })
}

/// Runs on this machine, where the editor's window opens. A test only records
/// it, as no test may start an editor.
fn run_editor(run: EditorRun, cx: &mut App) -> Task<Result<(), EditorRunFailure>> {
    #[cfg(test)]
    return record_run_for_test(run, cx);
    #[cfg(not(test))]
    {
        let running = Hosts::client(None, cx).map(|local| local.run_editor(run));
        cx.background_spawn(async move {
            let ended = match running {
                Some(running) => running.await,
                None => Err(ClientError::Disconnected),
            };
            ended.unwrap_or_else(|error| Err(EditorRunFailure::Unstarted(error.to_string())))
        })
    }
}

fn problem_of(failure: EditorRunFailure, name: String) -> EditorProblem {
    let words = match failure {
        EditorRunFailure::NotInstalled => return EditorProblem::NotInstalled { name },
        EditorRunFailure::Unstarted(reason) => reason,
        EditorRunFailure::Ended(exit) => how_it_exited(exit),
    };
    EditorProblem::Failed { name, words }
}

fn alert(problem: &EditorProblem, cx: &mut App) {
    alert_in_main_window(&problem.alert(), cx);
}

#[cfg(test)]
#[derive(Default)]
struct EditorRuns {
    runs: Vec<EditorRun>,
    failure: Option<EditorRunFailure>,
}

#[cfg(test)]
impl gpui::Global for EditorRuns {}

#[cfg(test)]
fn record_run_for_test(run: EditorRun, cx: &mut App) -> Task<Result<(), EditorRunFailure>> {
    let recorded = cx.default_global::<EditorRuns>();
    recorded.runs.push(run);
    Task::ready(recorded.failure.clone().map_or(Ok(()), Err))
}

#[cfg(test)]
pub(crate) fn editor_runs_for_test(cx: &App) -> Vec<EditorRun> {
    cx.try_global::<EditorRuns>()
        .map(|recorded| recorded.runs.clone())
        .unwrap_or_default()
}

#[cfg(test)]
pub(crate) fn fail_editor_runs_for_test(failure: EditorRunFailure, cx: &mut App) {
    cx.default_global::<EditorRuns>().failure = Some(failure);
}

#[cfg(test)]
mod tests {
    use multishell_subprocess::program_exit::ProgramExit;

    use super::*;

    #[test]
    fn a_failed_command_says_how_it_ended() {
        let words = |failure| match problem_of(failure, "Zed".to_owned()) {
            EditorProblem::Failed { words, .. } => Some(words),
            _ => None,
        };
        assert_eq!(
            words(EditorRunFailure::Ended(ProgramExit::Code(127))),
            Some("Exit status 127.".to_owned())
        );
        assert_eq!(
            words(EditorRunFailure::Ended(ProgramExit::Signal(9))),
            Some("Ended by a signal.".to_owned())
        );
        assert_eq!(words(EditorRunFailure::NotInstalled), None);
    }
}
