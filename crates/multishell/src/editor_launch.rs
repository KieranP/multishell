//! Open in Editor: what the editor chosen in Settings does with a worktree,
//! and the alert where it can do nothing.

use std::path::{Path, PathBuf};

use gpui::{App, AppContext as _, Task};
use multishell_core::integrations::shells::{effective_shell_path, program_name, program_of};
use multishell_core::model::workspace::Workspace as SavedWorkspace;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::choice::effective_id;
use multishell_core::shared::editors::{
    self, CUSTOM_ID, EditorKind, NONE_ID, custom_editor_command_line,
};
use multishell_core::shared::worktree_placeholder::WorktreePlaceholder;
#[cfg(not(test))]
use multishell_daemon::ClientError;
use multishell_daemon::{EditorRun, EditorRunFailure, SessionExit};

use crate::agent_launch::shell_name;
use crate::editor_detection::{EditorDetection, known_editors};
#[cfg(not(test))]
use crate::hosts::Hosts;
use crate::platform::{self, how_it_ended};
use crate::sidebar::show_worktree;
use crate::words::t;
use crate::workspace::alert_in_main_window;
use crate::workspace_state::{change, saved_workspace};
use crate::worktrees::stage_of;

/// The worktree, to an editor in a tab whose shell starts there.
const TAB_FOLDER: &str = ".";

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
    /// A terminal editor, or the custom command as the login shell reads it.
    Tab {
        title: String,
        command: Vec<String>,
    },
}

/// Why Open in Editor opens nothing, as its alert says.
#[derive(Clone, Debug, PartialEq, Eq)]
enum EditorProblem {
    NoneChosen,
    NoCommand,
    NotInstalled { name: String },
    Failed { name: String, words: String },
}

impl EditorProblem {
    fn alert(&self) -> (String, String) {
        match self {
            EditorProblem::NoneChosen => {
                (t!("error-no-editor-title"), t!("error-no-editor-message"))
            }
            EditorProblem::NoCommand => (
                t!("error-no-editor-command-title"),
                t!("error-no-editor-command-message"),
            ),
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

/// What Settings and this machine say of the chosen editor.
struct EditorFacts<'a> {
    chosen: Option<&'a str>,
    detection: &'a EditorDetection,
    custom_command: &'a str,
    /// The login shell's file name, which says how a custom line quotes.
    shell_name: &'a str,
}

/// How a worktree opens, an application before its own command, as it needs
/// no shell.
fn editor_launch(worktree: &Path, facts: &EditorFacts<'_>) -> Result<EditorLaunch, EditorProblem> {
    let id = facts.chosen.ok_or(EditorProblem::NoneChosen)?;
    if id == CUSTOM_ID {
        return custom_launch(worktree, facts);
    }
    let not_installed = || EditorProblem::NotInstalled {
        name: display_name(id),
    };
    let editor = editors::editor(id).ok_or_else(not_installed)?;
    let found = facts.detection.found(id).ok_or_else(not_installed)?;
    Ok(match (editor.kind, editor.bundle_identifier) {
        (EditorKind::Terminal, _) => EditorLaunch::Tab {
            title: editor.name.to_owned(),
            command: vec![
                editor.executable.ok_or_else(not_installed)?.to_owned(),
                TAB_FOLDER.to_owned(),
            ],
        },
        (EditorKind::Application, Some(bundle_identifier)) if found.has_application => {
            EditorLaunch::Application { bundle_identifier }
        }
        (EditorKind::Application, _) => EditorLaunch::BackgroundCommand { editor: editor.id },
    })
}

/// The variable the line reads is in every pane of the worktree, so the tab
/// keeps only the line, which a relaunch runs again.
fn custom_launch(worktree: &Path, facts: &EditorFacts<'_>) -> Result<EditorLaunch, EditorProblem> {
    let line = custom_editor_command_line(
        facts.custom_command,
        WorktreePlaceholder::WorktreePath.variable(),
        &worktree.display().to_string(),
        facts.shell_name,
    );
    if line.is_empty() {
        return Err(EditorProblem::NoCommand);
    }
    Ok(EditorLaunch::Tab {
        title: program_of(facts.custom_command)
            .map_or_else(|| t!("tab-editor"), |it| program_name(&it).to_owned()),
        command: vec!["eval".to_owned(), line.text().to_owned()],
    })
}

/// Nothing while the worktree is being created or removed, its folder being
/// half made or about to go.
pub(crate) fn open_worktree_in_editor(worktree: &WorktreeId, cx: &mut App) {
    let Some(workspace) = saved_workspace(cx) else {
        return;
    };
    let chosen = chosen_editor(workspace).map(str::to_owned);
    let launch = editor_launch(
        worktree,
        &EditorFacts {
            chosen: chosen.as_deref(),
            detection: &known_editors(cx),
            custom_command: &workspace.custom_editor_command,
            shell_name: &shell_name(None, cx),
        },
    );
    let launch = match launch {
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
        EditorLaunch::Tab { title, command } => {
            change(cx, |store| store.open_titled_tab(worktree, &title, command));
            return show_worktree(worktree, cx);
        }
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

    fn launch(id: &str, detection: &EditorDetection) -> Result<EditorLaunch, EditorProblem> {
        launch_with(Some(id), detection, "")
    }

    fn custom_launch_of(line: &str) -> Result<EditorLaunch, EditorProblem> {
        launch_with(Some(CUSTOM_ID), &EditorDetection::default(), line)
    }

    fn launch_with(
        chosen: Option<&str>,
        detection: &EditorDetection,
        custom_command: &str,
    ) -> Result<EditorLaunch, EditorProblem> {
        let facts = EditorFacts {
            chosen,
            detection,
            custom_command,
            shell_name: "zsh",
        };
        editor_launch(Path::new("/repos/demo"), &facts)
    }

    fn tab(title: &str, command: &[&str]) -> Result<EditorLaunch, EditorProblem> {
        Ok(EditorLaunch::Tab {
            title: title.to_owned(),
            command: command.iter().map(|it| (*it).to_owned()).collect(),
        })
    }

    #[test]
    fn an_application_is_preferred_to_its_command_which_runs_in_the_background() {
        let vscode = "com.microsoft.VSCode";
        assert_eq!(
            launch("vscode", &installed(&["vscode"], vscode)),
            Ok(EditorLaunch::Application {
                bundle_identifier: vscode
            })
        );
        assert_eq!(
            launch("vscode", &installed(&["vscode"], "")),
            Ok(EditorLaunch::BackgroundCommand { editor: "vscode" })
        );
    }

    #[test]
    fn no_editor_or_one_this_machine_or_build_lacks_is_told_by_name() {
        let nothing = EditorDetection::default();
        assert_eq!(
            launch_with(None, &nothing, ""),
            Err(EditorProblem::NoneChosen)
        );
        assert_eq!(
            launch("vscode", &nothing),
            not_installed("Visual Studio Code")
        );
        assert_eq!(launch("nvim", &nothing), not_installed("Neovim"));
        assert_eq!(
            launch("future-editor", &nothing),
            not_installed("future-editor")
        );
    }

    #[test]
    fn a_terminal_editor_is_a_tab_in_its_name_running_its_command_on_the_tabs_folder() {
        assert_eq!(
            launch("helix", &installed(&["helix"], "")),
            tab("Helix", &["hx", "."])
        );
    }

    #[test]
    fn the_custom_command_is_a_tab_the_login_shell_reads_as_typed() {
        assert_eq!(
            custom_launch_of("code-insiders {path}"),
            tab(
                "code-insiders",
                &["eval", r#"code-insiders "$MULTISHELL_WORKTREE_PATH""#]
            )
        );
        assert_eq!(custom_launch_of("  "), Err(EditorProblem::NoCommand));
    }

    #[test]
    fn a_custom_commands_tab_is_named_for_its_program_past_assignments_and_env() {
        let title = |line| match custom_launch_of(line) {
            Ok(EditorLaunch::Tab { title, .. }) => title,
            other => panic!("{line}: {other:?}"),
        };
        assert_eq!(title("/usr/local/bin/micro"), "micro");
        assert_eq!(title("NVIM_APPNAME=lazy nvim {path}"), "nvim");
        assert_eq!(title("env FOO=1 /opt/bin/hx {path}"), "hx");
        assert_eq!(title("env -i nvim {path}"), "nvim");
        assert_eq!(title("FOO=1"), "Editor");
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
