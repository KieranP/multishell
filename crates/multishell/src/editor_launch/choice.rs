//! What the chosen editor does with a worktree or one of its files, decided over plain facts.

use std::path::Path;

use multishell_core::integrations::editors::{
    self, CUSTOM_ID, Editor, EditorKind, FilePlace, custom_editor_command_line, editor_words,
};
use multishell_core::integrations::shells::{program_name, program_of};
use multishell_core::model::worktree_placeholder::WorktreePlaceholder;

use crate::dialogs::alert_words::AlertWords;
use crate::editor_detection::EditorDetection;
use crate::words::t;

/// The worktree, to an editor in a tab whose shell starts there.
const TAB_FOLDER: &str = ".";
/// What a custom line's `{path}` reads for a file. No pane is given it, so a
/// tab's line sets it first.
const FILE_VARIABLE: &str = "MULTISHELL_FILE_PATH";

#[derive(Clone, Copy, Debug)]
pub(super) enum EditorTarget<'a> {
    Worktree(&'a Path),
    File {
        path: &'a Path,
        place: Option<FilePlace>,
    },
}

impl EditorTarget<'_> {
    pub(super) fn path(&self) -> &Path {
        match self {
            EditorTarget::Worktree(path) | EditorTarget::File { path, .. } => path,
        }
    }

    pub(super) fn place(&self) -> Option<FilePlace> {
        match self {
            EditorTarget::Worktree(_) => None,
            EditorTarget::File { place, .. } => *place,
        }
    }
}

/// How the chosen editor opens something.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum EditorLaunch {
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
    /// A file in the application the system opens plain text in.
    TextEditor,
}

impl EditorLaunch {
    pub(super) fn starts_a_shell(&self) -> bool {
        match self {
            EditorLaunch::BackgroundCommand { .. } | EditorLaunch::Tab { .. } => true,
            EditorLaunch::Application { .. } | EditorLaunch::TextEditor => false,
        }
    }
}

/// Why Open in Editor opens nothing, as its alert says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum EditorProblem {
    NoneChosen,
    NoCommand,
    NotInstalled { name: String },
    Failed { name: String, words: String },
}

impl EditorProblem {
    pub(super) fn alert(&self) -> AlertWords {
        match self {
            EditorProblem::NoneChosen => {
                AlertWords::new(t!("error-no-editor-title"), t!("error-no-editor-message"))
            }
            EditorProblem::NoCommand => AlertWords::new(
                t!("error-no-editor-command-title"),
                t!("error-no-editor-command-message"),
            ),
            EditorProblem::NotInstalled { name } => AlertWords::new(
                t!("error-not-installed-title", name = name),
                t!("error-editor-not-installed-message", editor = name),
            ),
            EditorProblem::Failed { name, words } => AlertWords::new(
                t!("error-editor-failed-title", editor = name),
                words.clone(),
            ),
        }
    }
}

pub(super) fn display_name(id: &str) -> String {
    editors::editor(id).map_or_else(|| id.to_owned(), |editor| editor.name.to_owned())
}

/// What Settings and this machine say of the chosen editor.
pub(super) struct EditorFacts<'a> {
    pub(super) chosen: Option<&'a str>,
    pub(super) detection: &'a EditorDetection,
    pub(super) custom_command: &'a str,
    /// The login shell's file name, which says how a custom line quotes.
    pub(super) shell_name: &'a str,
}

/// An application before its own command, as it needs no shell, unless only
/// the command can be told the place.
pub(super) fn editor_launch(
    target: EditorTarget<'_>,
    facts: &EditorFacts<'_>,
) -> Result<EditorLaunch, EditorProblem> {
    let id = facts.chosen.ok_or(EditorProblem::NoneChosen)?;
    if id == CUSTOM_ID {
        return custom_launch(target, facts);
    }
    let not_installed = || EditorProblem::NotInstalled {
        name: display_name(id),
    };
    let editor = editors::editor(id).ok_or_else(not_installed)?;
    let found = facts.detection.found(id).ok_or_else(not_installed)?;
    let needs_command =
        target.place().is_some() && editor.place_syntax.is_some() && found.has_command;
    Ok(match (editor.kind, editor.bundle_identifier) {
        (EditorKind::Terminal, _) => EditorLaunch::Tab {
            title: editor.name.to_owned(),
            command: tab_command(editor, target).ok_or_else(not_installed)?,
        },
        (EditorKind::Application, Some(bundle_identifier))
            if found.has_application && !needs_command =>
        {
            EditorLaunch::Application { bundle_identifier }
        }
        (EditorKind::Application, _) => EditorLaunch::BackgroundCommand { editor: editor.id },
    })
}

fn tab_command(editor: &Editor, target: EditorTarget<'_>) -> Option<Vec<String>> {
    let mut command = vec![editor.executable?.to_owned()];
    match target {
        EditorTarget::Worktree(_) => command.push(TAB_FOLDER.to_owned()),
        EditorTarget::File { path, place } => {
            let words = editor_words(editor, &path.display().to_string(), place);
            command.extend(words.options);
            command.push(words.target);
        }
    }
    Some(command)
}

/// Every pane of the worktree is given its path, so only a file's is kept in
/// the saved line, for a relaunch to run again.
fn custom_launch(
    target: EditorTarget<'_>,
    facts: &EditorFacts<'_>,
) -> Result<EditorLaunch, EditorProblem> {
    let variable = match target {
        EditorTarget::Worktree(_) => WorktreePlaceholder::WorktreePath.variable(),
        EditorTarget::File { .. } => FILE_VARIABLE,
    };
    let line = custom_editor_command_line(
        facts.custom_command,
        variable,
        &target.path().display().to_string(),
        facts.shell_name,
    );
    if line.is_empty() {
        return Err(EditorProblem::NoCommand);
    }
    let text = match target {
        EditorTarget::Worktree(_) => line.text().to_owned(),
        EditorTarget::File { .. } => line.text_setting_its_values(facts.shell_name),
    };
    Ok(EditorLaunch::Tab {
        title: program_of(facts.custom_command)
            .map_or_else(|| t!("tab-editor"), |it| program_name(&it).to_owned()),
        command: vec!["eval".to_owned(), text],
    })
}

/// A file opens as text where no editor is chosen. A busy worktree takes no
/// new shell, so there an application goes without the place.
pub(super) fn file_launch(
    path: &Path,
    place: Option<FilePlace>,
    is_worktree_busy: bool,
    facts: &EditorFacts<'_>,
) -> Result<EditorLaunch, EditorProblem> {
    let place = place.filter(|_| !is_worktree_busy);
    match editor_launch(EditorTarget::File { path, place }, facts) {
        Err(EditorProblem::NoneChosen) => Ok(EditorLaunch::TextEditor),
        Ok(launch) if is_worktree_busy && launch.starts_a_shell() => Ok(EditorLaunch::TextEditor),
        launch => launch,
    }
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
        editor_launch(EditorTarget::Worktree(Path::new("/repos/demo")), &facts)
    }

    const PLACE: FilePlace = FilePlace {
        line: 12,
        column: Some(5),
    };

    fn file_launch_of(
        id: &str,
        detection: &EditorDetection,
        place: Option<FilePlace>,
        is_worktree_busy: bool,
    ) -> Result<EditorLaunch, EditorProblem> {
        let facts = EditorFacts {
            chosen: Some(id),
            detection,
            custom_command: "micro",
            shell_name: "zsh",
        };
        let path = Path::new("/repos/demo/it's.rs");
        file_launch(path, place, is_worktree_busy, &facts)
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
    fn a_file_with_no_editor_chosen_opens_as_text_but_a_missing_editor_is_told() {
        let facts = EditorFacts {
            chosen: None,
            detection: &EditorDetection::default(),
            custom_command: "",
            shell_name: "zsh",
        };
        let path = Path::new("/repos/demo/a.rs");
        assert_eq!(
            file_launch(path, None, false, &facts),
            Ok(EditorLaunch::TextEditor)
        );
        assert_eq!(
            file_launch_of("zed", &EditorDetection::default(), None, false),
            not_installed("Zed")
        );
    }

    #[test]
    fn a_terminal_editor_and_the_custom_command_are_tabs_keeping_the_files_path() {
        let nvim = installed(&["nvim"], "");
        assert_eq!(
            file_launch_of("nvim", &nvim, None, false),
            tab("Neovim", &["nvim", "/repos/demo/it's.rs"])
        );
        assert_eq!(
            file_launch_of("nvim", &nvim, Some(PLACE), false),
            tab(
                "Neovim",
                &["nvim", "+call cursor(12,5)", "/repos/demo/it's.rs"]
            )
        );
        let line = r#"export MULTISHELL_FILE_PATH='/repos/demo/it'\''s.rs'; micro "$MULTISHELL_FILE_PATH""#;
        assert_eq!(
            file_launch_of(CUSTOM_ID, &EditorDetection::default(), Some(PLACE), false),
            tab("micro", &["eval", line])
        );
    }

    #[test]
    fn a_place_goes_to_an_applications_command_where_it_takes_one_and_is_installed() {
        let application = |bundle_identifier| Ok(EditorLaunch::Application { bundle_identifier });
        let zed = "dev.zed.Zed";
        assert_eq!(
            file_launch_of("zed", &installed(&["zed"], zed), Some(PLACE), false),
            Ok(EditorLaunch::BackgroundCommand { editor: "zed" })
        );
        assert_eq!(
            file_launch_of("zed", &installed(&["zed"], zed), None, false),
            application(zed)
        );
        assert_eq!(
            file_launch_of("zed", &installed(&[], zed), Some(PLACE), false),
            application(zed)
        );
        let nova = "com.panic.Nova";
        assert_eq!(
            file_launch_of("nova", &installed(&["nova"], nova), Some(PLACE), false),
            application(nova)
        );
    }

    #[test]
    fn a_busy_worktrees_file_goes_to_an_application_or_opens_as_text_and_starts_no_shell() {
        let zed = "dev.zed.Zed";
        assert_eq!(
            file_launch_of("zed", &installed(&["zed"], zed), Some(PLACE), true),
            Ok(EditorLaunch::Application {
                bundle_identifier: zed
            })
        );
        for id in ["zed", "nvim", CUSTOM_ID] {
            assert_eq!(
                file_launch_of(id, &installed(&["zed", "nvim"], ""), Some(PLACE), true),
                Ok(EditorLaunch::TextEditor),
                "{id}"
            );
        }
        assert_eq!(
            file_launch_of("nvim", &EditorDetection::default(), None, true),
            not_installed("Neovim")
        );
    }
}
