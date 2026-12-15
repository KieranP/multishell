//! Open in Editor: what the editor chosen in Settings does with a worktree,
//! and the alert where it can do nothing.

use std::path::{Path, PathBuf};

use gpui::{App, AppContext as _, Task};
use multishell_core::integrations::shells::effective_shell_path;
use multishell_core::model::workspace::Workspace as SavedWorkspace;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::choice::effective_id;
use multishell_core::shared::editors::{self, CUSTOM_ID, EditorKind, NONE_ID};
#[cfg(not(test))]
use multishell_daemon::ClientError;
use multishell_daemon::{EditorRun, EditorRunFailure, SessionExit};

use crate::editor_detection::{EditorDetection, known_editors};
#[cfg(not(test))]
use crate::hosts::Hosts;
use crate::platform::{self, how_it_ended};
use crate::words::t;
use crate::workspace::alert_in_main_window;
use crate::workspace_state::saved_workspace;
use crate::worktrees::stage_of;

/// How the chosen editor opens something.
#[derive(Clone, Debug, PartialEq, Eq)]
enum EditorLaunch {
    Application {
        bundle_identifier: &'static str,
    },
    /// Its own command, such as `code`, run in the background: the application
    /// it starts is what the user sees.
    BackgroundCommand {
        editor: &'static str,
    },
    /// A terminal editor or the custom command, which nothing opens yet:
    /// TODO.md 17f.
    Tab,
}

/// Why Open in Editor opens nothing, as its alert says.
#[derive(Clone, Debug, PartialEq, Eq)]
enum EditorProblem {
    NoneChosen,
    NotInstalled { name: String },
    Failed { name: String, words: String },
}

impl EditorProblem {
    fn alert(&self) -> (String, String) {
        match self {
            EditorProblem::NoneChosen => {
                (t!("error-no-editor-title"), t!("error-no-editor-message"))
            }
            EditorProblem::NotInstalled { name } => (
                t!("error-not-installed-title", agent = name),
                t!("error-editor-not-installed-message", editor = name),
            ),
            EditorProblem::Failed { name, words } => (
                t!("error-editor-failed-title", editor = name),
                words.clone(),
            ),
        }
    }
}

fn chosen_editor(workspace: &SavedWorkspace) -> Option<&str> {
    effective_id(workspace.preferred_editor_id.as_deref(), None, NONE_ID)
}

fn display_name(id: &str) -> String {
    editors::editor(id).map_or_else(|| id.to_owned(), |editor| editor.name.to_owned())
}

/// The application first, as it opens without a shell.
fn editor_launch(
    chosen: Option<&str>,
    detection: &EditorDetection,
) -> Result<EditorLaunch, EditorProblem> {
    let id = chosen.ok_or(EditorProblem::NoneChosen)?;
    if id == CUSTOM_ID {
        return Ok(EditorLaunch::Tab);
    }
    let not_installed = || EditorProblem::NotInstalled {
        name: display_name(id),
    };
    let editor = editors::editor(id).ok_or_else(not_installed)?;
    let found = detection.found(id).ok_or_else(not_installed)?;
    Ok(match (editor.kind, editor.bundle_identifier) {
        (EditorKind::Terminal, _) => EditorLaunch::Tab,
        (EditorKind::Application, Some(bundle_identifier)) if found.has_application => {
            EditorLaunch::Application { bundle_identifier }
        }
        (EditorKind::Application, _) => EditorLaunch::BackgroundCommand { editor: editor.id },
    })
}

/// Whether the chosen editor opens in a tab, which nothing does yet.
pub(crate) fn chosen_editor_needs_a_tab(workspace: &SavedWorkspace, cx: &App) -> bool {
    editor_launch(chosen_editor(workspace), &known_editors(cx)) == Ok(EditorLaunch::Tab)
}

/// Nothing while the worktree is being created or removed, its folder being
/// half made or about to go.
pub(crate) fn open_worktree_in_editor(worktree: &WorktreeId, cx: &mut App) {
    let Some(workspace) = saved_workspace(cx) else {
        return;
    };
    let chosen = chosen_editor(workspace).map(str::to_owned);
    let launch = match editor_launch(chosen.as_deref(), &known_editors(cx)) {
        Ok(launch) => launch,
        Err(problem) => return alert(&problem, cx),
    };
    if stage_of(worktree, cx).is_some() {
        return;
    }
    let name = chosen.as_deref().map(display_name).unwrap_or_default();
    let opening = match launch {
        EditorLaunch::Application { bundle_identifier } => {
            let opening = platform::open_in_application(bundle_identifier, worktree, cx);
            cx.background_spawn(async move {
                opening
                    .await
                    .map_err(|words| EditorProblem::Failed { name, words })
            })
        }
        EditorLaunch::BackgroundCommand { editor } => {
            let run = EditorRun {
                editor: editor.to_owned(),
                target: worktree.clone(),
                directory: worktree.clone(),
                shell: shell_of(workspace, worktree),
            };
            let running = run_editor(run, cx);
            cx.background_spawn(async move {
                running.await.map_err(|failure| problem_of(failure, name))
            })
        }
        EditorLaunch::Tab => return,
    };
    cx.spawn(async move |cx| {
        if let Err(problem) = opening.await {
            cx.update(|cx| alert(&problem, cx));
        }
    })
    .detach();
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

/// The shell Settings gives the worktree's project, `None` for the login shell.
fn shell_of(workspace: &SavedWorkspace, worktree: &Path) -> Option<PathBuf> {
    let project = workspace.project(&workspace.worktree(worktree)?.project_id)?;
    effective_shell_path(
        workspace.preferred_shell_id.as_deref(),
        project.settings.preferred_shell_id.as_deref(),
        &workspace.custom_shell_path,
    )
    .map(PathBuf::from)
}

fn problem_of(failure: EditorRunFailure, name: String) -> EditorProblem {
    let words = match failure {
        EditorRunFailure::NotInstalled => return EditorProblem::NotInstalled { name },
        EditorRunFailure::Unstarted(reason) => reason,
        EditorRunFailure::Ended(SessionExit::Code(code)) => how_it_ended(Some(code)),
        EditorRunFailure::Ended(SessionExit::Signal(_)) => how_it_ended(None),
    };
    EditorProblem::Failed { name, words }
}

fn alert(problem: &EditorProblem, cx: &mut App) {
    let (title, message) = problem.alert();
    alert_in_main_window(&title, &message, cx);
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
    use super::*;

    fn installed(commands: &[&str], bundle: &str) -> EditorDetection {
        let commands: Vec<String> = commands.iter().map(|it| (*it).to_owned()).collect();
        EditorDetection::new(&commands, |it| it == bundle)
    }

    fn not_installed(name: &str) -> Result<EditorLaunch, EditorProblem> {
        Err(EditorProblem::NotInstalled {
            name: name.to_owned(),
        })
    }

    #[test]
    fn an_application_is_preferred_to_its_command_which_runs_in_the_background() {
        let vscode = "com.microsoft.VSCode";
        assert_eq!(
            editor_launch(Some("vscode"), &installed(&["vscode"], vscode)),
            Ok(EditorLaunch::Application {
                bundle_identifier: vscode
            })
        );
        assert_eq!(
            editor_launch(Some("vscode"), &installed(&["vscode"], "")),
            Ok(EditorLaunch::BackgroundCommand { editor: "vscode" })
        );
    }

    #[test]
    fn no_editor_or_one_this_machine_or_build_lacks_is_told_by_name() {
        let nothing = EditorDetection::default();
        assert_eq!(
            editor_launch(None, &nothing),
            Err(EditorProblem::NoneChosen)
        );
        assert_eq!(
            editor_launch(Some("vscode"), &nothing),
            not_installed("Visual Studio Code")
        );
        assert_eq!(
            editor_launch(Some("nvim"), &nothing),
            not_installed("Neovim")
        );
        assert_eq!(
            editor_launch(Some("future-editor"), &nothing),
            not_installed("future-editor")
        );
    }

    #[test]
    fn a_terminal_editor_and_the_custom_command_need_a_tab() {
        let detection = installed(&["nvim"], "");
        assert_eq!(
            editor_launch(Some("nvim"), &detection),
            Ok(EditorLaunch::Tab)
        );
        assert_eq!(
            editor_launch(Some(CUSTOM_ID), &detection),
            Ok(EditorLaunch::Tab)
        );
    }

    #[test]
    fn the_saved_none_reads_as_no_editor_chosen() {
        let workspace = SavedWorkspace {
            preferred_editor_id: Some(NONE_ID.to_owned()),
            ..SavedWorkspace::default()
        };
        assert_eq!(chosen_editor(&workspace), None);
    }

    #[test]
    fn a_failed_command_says_how_it_ended() {
        let words = |failure| match problem_of(failure, "Zed".to_owned()) {
            EditorProblem::Failed { words, .. } => Some(words),
            _ => None,
        };
        assert_eq!(
            words(EditorRunFailure::Ended(SessionExit::Code(127))),
            Some("Exit status 127.".to_owned())
        );
        assert_eq!(
            words(EditorRunFailure::Ended(SessionExit::Signal(9))),
            Some("Ended by a signal.".to_owned())
        );
        assert_eq!(words(EditorRunFailure::NotInstalled), None);
    }
}
