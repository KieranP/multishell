//! An editor's own command, such as `code`, handed a worktree or a file in the
//! background. Docs/design/terminals/sessions.md says why nothing bounds it.

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

use multishell_core::shared::editors::{FilePlace, editor, editor_words};
use serde::{Deserialize, Serialize};

use crate::editor_detection::executable_of;
use crate::login_environment::LoginEnvironment;
use crate::process::{Launch, spawn_without_pipes, wait_for_exit};
use crate::protocol::SessionExit;
use crate::shell_integration::command_line_invocation;

const EDITOR_VARIABLE: &str = "MULTISHELL_EDITOR_COMMAND";
const OPTIONS_VARIABLE: &str = "MULTISHELL_EDITOR_OPTIONS";
const TARGET_VARIABLE: &str = "MULTISHELL_EDITOR_TARGET";
/// Each word rides a variable so no shell's quoting reaches it, and is gone
/// before the editor starts, which hands its environment to its terminals.
const RUN_EDITOR_COMMAND: &str = "exec /bin/sh -c 'editor=$MULTISHELL_EDITOR_COMMAND; \
     options=$MULTISHELL_EDITOR_OPTIONS; target=$MULTISHELL_EDITOR_TARGET; \
     unset MULTISHELL_EDITOR_COMMAND MULTISHELL_EDITOR_OPTIONS MULTISHELL_EDITOR_TARGET; \
     exec \"$editor\" $options \"$target\"'";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditorRun {
    /// Its catalogue id.
    pub editor: String,
    /// The worktree's folder or the file it opens.
    #[serde(with = "crate::protocol::wire_path")]
    pub target: PathBuf,
    /// Where in the file, for an editor whose command takes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<FilePlace>,
    /// Where it starts: the worktree's folder.
    #[serde(with = "crate::protocol::wire_path")]
    pub directory: PathBuf,
    /// The shell it runs through, `None` for the login shell.
    #[serde(default, with = "crate::protocol::wire_path::option")]
    pub shell: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[serde(rename_all = "snake_case")]
pub enum EditorRunFailure {
    #[error("its command is not on the login shell's PATH")]
    NotInstalled,
    #[error("it could not start: {0}")]
    Unstarted(String),
    #[error("it ended as {0:?}")]
    Ended(SessionExit),
}

impl From<io::Error> for EditorRunFailure {
    fn from(error: io::Error) -> EditorRunFailure {
        EditorRunFailure::Unstarted(error.to_string())
    }
}

/// Waits until the command ends, which for some is as the editor closes.
pub(crate) async fn run_editor(
    run: &EditorRun,
    login: &LoginEnvironment,
) -> Result<(), EditorRunFailure> {
    let (id, looked_in) = (run.editor.clone(), login.clone());
    // Off the runtime's threads, as a PATH directory's mount can stall.
    let found = tokio::task::spawn_blocking(move || executable_of(&id, &looked_in)).await;
    let executable = found.ok().flatten().ok_or(EditorRunFailure::NotInstalled)?;
    let shell = run.shell.as_deref().unwrap_or(&login.shell);
    run_through(shell, &executable, run, &[]).await
}

async fn run_through(
    shell: &Path,
    executable: &Path,
    run: &EditorRun,
    environment: &[(String, String)],
) -> Result<(), EditorRunFailure> {
    let (program, flags) = command_line_invocation(shell);
    let arguments: Vec<&str> = flags.iter().copied().chain([RUN_EDITOR_COMMAND]).collect();
    let target = text(&run.target)?;
    let editor = editor(&run.editor).ok_or(EditorRunFailure::NotInstalled)?;
    let words = editor_words(editor, &target, run.place);
    let mut environment = environment.to_vec();
    environment.push((EDITOR_VARIABLE.to_owned(), text(executable)?));
    environment.push((OPTIONS_VARIABLE.to_owned(), words.options.join(" ")));
    environment.push((TARGET_VARIABLE.to_owned(), words.target));
    let child = spawn_without_pipes(&Launch {
        program: &program,
        argument_zero: program.file_name().unwrap_or(OsStr::new("sh")).to_owned(),
        arguments: &arguments,
        directory: &run.directory,
        environment: &environment,
        removed: &[],
    })?;
    match wait_for_exit(child).await? {
        SessionExit::Code(0) => Ok(()),
        ending => Err(EditorRunFailure::Ended(ending)),
    }
}

/// Refused rather than replaced: another name would open another file.
fn text(path: &Path) -> Result<String, EditorRunFailure> {
    path.to_str().map(str::to_owned).ok_or_else(|| {
        EditorRunFailure::Unstarted(format!("{} is not named in UTF-8", path.display()))
    })
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use multishell_test_support::scratch::{physical_path, scratch_dir, write_script};
    use multishell_test_support::shells::{ScratchShell, fish, installed};

    use super::*;

    const SHELLS: [&str; 5] = ["/bin/zsh", "/bin/bash", "/bin/sh", "/bin/tcsh", "/bin/dash"];

    fn run_on(target: &Path, directory: &Path) -> EditorRun {
        EditorRun {
            editor: "vscode".to_owned(),
            target: target.to_path_buf(),
            place: None,
            directory: directory.to_path_buf(),
            shell: None,
        }
    }

    #[tokio::test]
    async fn an_editors_command_gets_the_target_as_written_under_every_shell() {
        let scratch = scratch_dir("editor launch");
        let folder = physical_path(scratch.path()).unwrap();
        let told = folder.join("told");
        let shim = write_script(
            &format!(
                "{{ printf '%s|' \"$@\"; pwd; env | sed -n '/^MULTISHELL_EDITOR_/p'; }} > '{}'",
                told.display()
            ),
            &folder.join("my code"),
        )
        .unwrap();
        for shell in installed(&SHELLS).into_iter().chain(fish()) {
            let scratch_shell = ScratchShell::new(shell);
            for name in ["a!b $(x) 'q'", "two\nlines"] {
                let target = folder.join(name);

                let ended = run_through(
                    &scratch_shell.path,
                    &shim,
                    &run_on(&target, &folder),
                    &scratch_shell.environment(),
                )
                .await;

                assert_eq!(ended, Ok(()), "{shell}");
                assert_eq!(
                    std::fs::read_to_string(&told).unwrap(),
                    format!("{}|{}\n", target.display(), folder.display()),
                    "{shell}"
                );
                std::fs::remove_file(&told).unwrap();
            }
        }
    }

    #[tokio::test]
    async fn an_editors_command_gets_the_line_and_column_as_words_of_its_own() {
        let scratch = scratch_dir("editor launch");
        let folder = physical_path(scratch.path()).unwrap();
        let told = folder.join("told");
        let script = format!("printf '%s|' \"$@\" > '{}'", told.display());
        let shim = write_script(&script, &folder.join("idea")).unwrap();
        let target = folder.join("a b.rs");
        for shell in installed(&SHELLS).into_iter().chain(fish()) {
            let scratch_shell = ScratchShell::new(shell);
            let run = EditorRun {
                editor: "intellij".to_owned(),
                place: Some(FilePlace {
                    line: 12,
                    column: Some(5),
                }),
                ..run_on(&target, &folder)
            };

            let ended = run_through(
                &scratch_shell.path,
                &shim,
                &run,
                &scratch_shell.environment(),
            )
            .await;

            assert_eq!(ended, Ok(()), "{shell}");
            assert_eq!(
                std::fs::read_to_string(&told).unwrap(),
                format!("--line|12|--column|5|{}|", target.display()),
                "{shell}"
            );
            std::fs::remove_file(&told).unwrap();
        }
    }

    #[tokio::test]
    async fn a_command_that_fails_is_told_by_how_it_ended() {
        let scratch = scratch_dir("editor-launch");
        let shim = write_script("exit 3", &scratch.path().join("code")).unwrap();
        let shell = ScratchShell::new("/bin/sh");

        let ended = run_through(
            &shell.path,
            &shim,
            &run_on(scratch.path(), scratch.path()),
            &shell.environment(),
        )
        .await;

        assert_eq!(ended, Err(EditorRunFailure::Ended(SessionExit::Code(3))));
    }

    #[tokio::test]
    async fn an_editor_whose_command_left_the_path_is_not_installed() {
        let scratch = scratch_dir("editor-launch");
        let login = LoginEnvironment {
            shell: PathBuf::from("/bin/sh"),
            variables: HashMap::from([("PATH".to_owned(), scratch.path().display().to_string())]),
            fallback_reason: None,
        };

        let ended = run_editor(&run_on(scratch.path(), scratch.path()), &login).await;

        assert_eq!(ended, Err(EditorRunFailure::NotInstalled));
    }
}
