//! A project's worktree hook run through its Shell setting's shell, else the
//! login shell; Docs/design/hooks.md says what a hook finds.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use multishell_core::integrations::shells::any_shell_quoted;
use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;

use crate::executable::installed_shell;
use crate::process::{CapturedProgram, Launch, login_shell, stop_group, wait_for_exit};
use crate::protocol::SessionExit;
use crate::shell_integration::{
    DirectoryInSh, EVAL_SCRIPT_COMMAND, SCRIPT_VARIABLE, command_line_invocation,
};

/// What the login shell's own startup printed comes before this, and is dropped.
const OUTPUT_START_MARKER: &str = "--multishell-hook-output--";

/// One hook to run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookRun {
    pub script: String,
    #[serde(with = "crate::protocol::wire_path")]
    pub directory: PathBuf,
    pub environment: Vec<(String, String)>,
    /// Unset after the login shell's startup, which could have set them.
    pub unset: Vec<String>,
    /// `None` waits for as long as it takes.
    pub timeout: Option<Duration>,
    /// Where it starts instead when `directory` is no folder on this host,
    /// as a pre-delete hook's worktree may already be.
    #[serde(default, with = "crate::protocol::wire_path::option")]
    pub directory_if_gone: Option<PathBuf>,
    /// The Shell setting's; `None`, or one not installed, is the login shell.
    #[serde(default, with = "crate::protocol::wire_path::option")]
    pub shell: Option<PathBuf>,
}

/// Why a hook did not finish well, with what it said after the marker. How it
/// ended is the app's to word, in the user's language.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[serde(rename_all = "snake_case")]
pub enum HookFailure {
    #[error("{message}")]
    Failed { message: String, exit: SessionExit },
    #[error("{message}")]
    TimedOut { message: String, after: Duration },
    #[error("stopped")]
    Stopped,
    #[error("the hook could not start: {0}")]
    Unstarted(String),
}

/// Through the user's login shell, for the PATH their terminal has.
pub(crate) fn hook_shell() -> PathBuf {
    login_shell(std::env::var_os("SHELL").as_deref())
}

/// Runs to its end, its timeout, or `stop`, the group hung up on then killed.
pub(crate) async fn run_hook(
    run: &HookRun,
    login_shell: &Path,
    stop: oneshot::Receiver<()>,
) -> Result<(), HookFailure> {
    let directory = starting_directory(run).await;
    let shell = installed_shell(run.shell.as_deref(), login_shell);
    let (program, flags) = command_line_invocation(shell);
    let mut arguments: Vec<String> = flags.iter().map(|it| (*it).to_owned()).collect();
    arguments.push(EVAL_SCRIPT_COMMAND.to_owned());
    let mut environment = run.environment.clone();
    environment.push(("HISTFILE".to_owned(), String::new()));
    environment.push((
        SCRIPT_VARIABLE.to_owned(),
        prologue(directory, &run.unset) + &run.script,
    ));
    let launch = Launch {
        program: &program,
        argument_zero: program_name(&program),
        arguments: &arguments,
        directory,
        environment: &environment,
        removed: &[],
    };
    let (program, child) = CapturedProgram::start(&launch)
        .map_err(|error| HookFailure::Unstarted(error.to_string()))?;
    let pid = child.pid;
    let exit = wait_for_exit(child);
    tokio::pin!(exit);
    let deadline = async {
        match run.timeout {
            Some(timeout) => {
                tokio::time::sleep(timeout).await;
                timeout
            }
            None => std::future::pending().await,
        }
    };
    let (exit, ending) = tokio::select! {
        exit = &mut exit => (exit, Ending::ByItself),
        after = deadline => (stop_group(pid, &mut exit).await, Ending::TimedOut { after }),
        _ = stop => (stop_group(pid, &mut exit).await, Ending::Stopped),
    };
    let exit = exit.map_err(|error| HookFailure::Unstarted(error.to_string()))?;
    let output = program.output(exit).await;
    let message = failure_message(&output.standard_output, &output.standard_error);
    match ending {
        Ending::Stopped => Err(HookFailure::Stopped),
        // A hang-up's death is never 0, so one timed out was already on its way out.
        Ending::ByItself | Ending::TimedOut { .. } if exit == SessionExit::Code(0) => Ok(()),
        Ending::TimedOut { after } => Err(HookFailure::TimedOut { message, after }),
        Ending::ByItself => Err(HookFailure::Failed { message, exit }),
    }
}

enum Ending {
    ByItself,
    TimedOut { after: Duration },
    Stopped,
}

async fn starting_directory(run: &HookRun) -> &Path {
    let is_folder = tokio::fs::metadata(&run.directory)
        .await
        .is_ok_and(|metadata| metadata.is_dir());
    match &run.directory_if_gone {
        Some(instead) if !is_folder => instead,
        _ => &run.directory,
    }
}

fn program_name(program: &Path) -> std::ffi::OsString {
    program.file_name().unwrap_or(OsStr::new("sh")).to_owned()
}

/// `cd` again, as a login profile may move; `set -e` so a failing line fails
/// the hook; the marker on both streams ends what the profile printed.
fn prologue(directory: &Path, unset: &[String]) -> String {
    let unsets: String = unset
        .iter()
        .map(|name| format!("unset {}\n", any_shell_quoted(name)))
        .collect();
    format!(
        "{}{unsets}set -e\nprintf '%s\\n' '{OUTPUT_START_MARKER}'\n\
         printf '%s\\n' '{OUTPUT_START_MARKER}' >&2\n",
        changing_to(directory),
    )
}

fn changing_to(directory: &Path) -> String {
    let DirectoryInSh { setup, word } = DirectoryInSh::of(directory);
    let cleanup = match setup.is_empty() {
        true => "",
        false => "unset _multishell_directory\n",
    };
    format!("{setup}cd {word} >/dev/null || exit 1\n{cleanup}")
}

fn after_marker(text: &str) -> &str {
    let marker = format!("{OUTPUT_START_MARKER}\n");
    text.find(&marker)
        .map_or(text, |start| &text[start + marker.len()..])
}

/// Each stream after the marker, output first.
fn failure_message(standard_output: &[u8], standard_error: &[u8]) -> String {
    [standard_output, standard_error]
        .into_iter()
        .map(String::from_utf8_lossy)
        .map(|stream| after_marker(&stream).trim().to_owned())
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use multishell_test_support::scratch::{physical_path, scratch_dir, write_script};

    use super::*;
    use crate::process::{KILL_AFTER_HANG_UP, is_taken};

    const SH: &str = "/bin/sh";

    /// sh as a login shell reads `$HOME/.profile`, so HOME is the scratch folder.
    fn hook(script: &str, directory: &Path) -> HookRun {
        HookRun {
            script: script.to_owned(),
            directory: directory.to_path_buf(),
            environment: vec![
                ("MULTISHELL_BRANCH".to_owned(), "feat".to_owned()),
                ("HOME".to_owned(), directory.display().to_string()),
            ],
            unset: vec!["MULTISHELL_PORT".to_owned()],
            timeout: Some(Duration::from_secs(20)),
            directory_if_gone: None,
            shell: None,
        }
    }

    fn never_stopped() -> oneshot::Receiver<()> {
        let (stop, stopped) = oneshot::channel();
        std::mem::forget(stop);
        stopped
    }

    #[test]
    fn the_failure_message_is_what_each_stream_said_after_the_marker() {
        let output = format!("profile noise\n{OUTPUT_START_MARKER}\nbuilt\n");
        let errors = format!("{OUTPUT_START_MARKER}\nnpm: not found\n");
        assert_eq!(
            failure_message(output.as_bytes(), errors.as_bytes()),
            "built\nnpm: not found"
        );
        assert_eq!(failure_message(b"", b""), "");
    }

    /// APFS refuses such a name, so `cd` stands in to show where the hook goes.
    #[test]
    fn a_directory_whose_name_is_not_utf8_is_where_the_hook_changes_to() {
        use std::os::unix::ffi::OsStrExt as _;
        let scratch = scratch_dir("hook");
        let out = scratch.path().join("out");
        let directory = Path::new(OsStr::from_bytes(b"/tmp/feat-\xff\n'$x"));
        let script = format!(
            "cd() {{ for last; do :; done; printf '%s' \"$last\" > '{}'; }}\n{}",
            out.display(),
            prologue(directory, &[])
        );

        let ran = std::process::Command::new(SH)
            .arg("-c")
            .arg(script)
            .env("HISTFILE", "")
            .output()
            .unwrap();

        assert!(ran.status.success(), "{ran:?}");
        assert_eq!(
            std::fs::read(out).unwrap(),
            directory.as_os_str().as_bytes()
        );
    }

    #[tokio::test]
    async fn a_hook_runs_in_its_directory_with_its_variables_and_a_failing_line_fails_it() {
        let scratch = scratch_dir("hook");
        let directory = physical_path(scratch.path()).unwrap();
        let script =
            "printf '%s' \"$MULTISHELL_BRANCH\" > made\npwd >> made\nfalse\necho never > after";

        let failure = run_hook(&hook(script, &directory), Path::new(SH), never_stopped()).await;

        assert_eq!(
            failure,
            Err(HookFailure::Failed {
                message: String::new(),
                exit: SessionExit::Code(1),
            })
        );
        let made = std::fs::read_to_string(directory.join("made")).unwrap();
        assert_eq!(made, format!("feat{}\n", directory.display()));
        assert!(!directory.join("after").exists());
    }

    #[tokio::test]
    async fn a_hook_whose_folder_is_gone_on_the_host_starts_in_the_one_named_for_that() {
        let scratch = scratch_dir("hook");
        let project = physical_path(scratch.path()).unwrap();
        let mut run = hook("pwd > ran-in", &project.join("removed-worktree"));
        run.environment
            .push(("HOME".to_owned(), project.display().to_string()));
        run.directory_if_gone = Some(project.clone());

        let outcome = run_hook(&run, Path::new(SH), never_stopped()).await;

        assert_eq!(outcome, Ok(()));
        let ran_in = std::fs::read_to_string(project.join("ran-in")).unwrap();
        assert_eq!(ran_in, format!("{}\n", project.display()));
    }

    #[tokio::test]
    async fn a_hook_starts_through_the_shell_chosen_for_it_and_through_the_login_shell_once_that_is_gone()
     {
        let scratch = scratch_dir("hook");
        let shells = scratch.path().join("shells");
        std::fs::create_dir_all(&shells).unwrap();
        let started_by = |name: &str| {
            let script = format!("STARTED_BY={name}\nexport STARTED_BY\nexec /bin/sh \"$@\"");
            write_script(&script, &shells.join(name).join("bash")).unwrap()
        };
        std::fs::create_dir_all(shells.join("chosen")).unwrap();
        std::fs::create_dir_all(shells.join("login")).unwrap();
        let (chosen, login) = (started_by("chosen"), started_by("login"));
        let mut run = hook("printf '%s' \"$STARTED_BY\" > started-by", scratch.path());
        run.shell = Some(chosen.clone());
        let started_by_file = scratch.path().join("started-by");

        assert_eq!(run_hook(&run, &login, never_stopped()).await, Ok(()));
        assert_eq!(std::fs::read_to_string(&started_by_file).unwrap(), "chosen");

        std::fs::remove_file(chosen).unwrap();
        assert_eq!(run_hook(&run, &login, never_stopped()).await, Ok(()));
        assert_eq!(std::fs::read_to_string(&started_by_file).unwrap(), "login");
    }

    #[tokio::test]
    async fn a_hook_that_says_why_it_failed_is_quoted() {
        let scratch = scratch_dir("hook");
        let script = "echo 'missing .env' >&2\nexit 3";

        let failure = run_hook(
            &hook(script, scratch.path()),
            Path::new(SH),
            never_stopped(),
        )
        .await;

        assert_eq!(
            failure,
            Err(HookFailure::Failed {
                message: "missing .env".to_owned(),
                exit: SessionExit::Code(3),
            })
        );
    }

    #[tokio::test]
    async fn a_hook_past_its_timeout_is_hung_up_on_and_said_to_have_timed_out() {
        let scratch = scratch_dir("hook");
        let mut run = hook("echo started\nsleep 30", scratch.path());
        run.timeout = Some(Duration::from_millis(300));

        let failure = run_hook(&run, Path::new(SH), never_stopped()).await;

        assert_eq!(
            failure,
            Err(HookFailure::TimedOut {
                message: "started".to_owned(),
                after: Duration::from_millis(300),
            })
        );
    }

    #[tokio::test]
    async fn a_hook_exiting_0_as_its_timeout_fires_is_done_and_one_stopped_then_is_stopped() {
        let scratch = scratch_dir("hook");
        let script = "trap 'exit 0' HUP\n: > ready\nwhile :; do sleep 0.05 || :; done";
        let mut run = hook(script, scratch.path());
        run.timeout = Some(Duration::from_secs(1));

        assert_eq!(run_hook(&run, Path::new(SH), never_stopped()).await, Ok(()));

        let ready = scratch.path().join("ready");
        std::fs::remove_file(&ready).unwrap();
        run.timeout = None;
        let (stop, stopped) = oneshot::channel();
        let running = tokio::spawn(async move { run_hook(&run, Path::new(SH), stopped).await });
        while !ready.exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        stop.send(()).unwrap();
        assert_eq!(running.await.unwrap(), Err(HookFailure::Stopped));
    }

    #[tokio::test]
    async fn a_server_a_hook_leaves_running_writes_on_past_a_full_pipe_once_the_hook_has_ended() {
        const PAST_A_FULL_PIPE: usize = 200_000;
        let scratch = scratch_dir("hook");
        let script = format!(
            "(until [ -e go ]; do sleep 0.05; done\n\
             head -c {PAST_A_FULL_PIPE} /dev/zero && : > wrote\n: > finished) &"
        );
        let run = hook(&script, scratch.path());
        let login = Path::new(SH);

        let ended = tokio::time::timeout(
            Duration::from_secs(10),
            run_hook(&run, login, never_stopped()),
        )
        .await;
        assert_eq!(ended, Ok(Ok(())));
        std::fs::write(scratch.path().join("go"), "").unwrap();
        let finished = scratch.path().join("finished");
        let waited = tokio::time::timeout(Duration::from_secs(10), async {
            while !finished.exists() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await;

        assert_eq!(waited, Ok(()), "the server never finished");
        assert!(
            scratch.path().join("wrote").exists(),
            "the server was killed writing"
        );
    }

    #[tokio::test]
    async fn a_child_ignoring_the_hang_up_is_killed_after_the_grace_though_the_hook_ended() {
        let scratch = scratch_dir("hook");
        let (stop, stopped) = oneshot::channel();
        let run = hook(
            "(trap '' HUP; exec sleep 30) &\necho $! > child\nwait",
            scratch.path(),
        );
        let child_file = scratch.path().join("child");
        let running = tokio::spawn(async move { run_hook(&run, Path::new(SH), stopped).await });
        while !child_file.exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        let child: i32 = std::fs::read_to_string(&child_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();

        stop.send(()).unwrap();
        assert_eq!(running.await.unwrap(), Err(HookFailure::Stopped));
        tokio::time::sleep(KILL_AFTER_HANG_UP + Duration::from_millis(500)).await;

        assert!(!is_taken(child), "pid {child} outlived the hook's grace");
    }

    #[tokio::test]
    async fn a_stopped_hook_ends_as_stopped() {
        let scratch = scratch_dir("hook");
        let (stop, stopped) = oneshot::channel();
        let run = hook("sleep 30", scratch.path());
        let running = tokio::spawn(async move { run_hook(&run, Path::new(SH), stopped).await });
        tokio::time::sleep(Duration::from_millis(200)).await;

        stop.send(()).unwrap();

        assert_eq!(running.await.unwrap(), Err(HookFailure::Stopped));
    }

    #[tokio::test]
    async fn a_variable_named_for_unsetting_is_gone_inside_the_hook() {
        let scratch = scratch_dir("hook");
        let mut run = hook("test -z \"${MULTISHELL_PORT-}\"", scratch.path());
        run.environment
            .push(("MULTISHELL_PORT".to_owned(), "3000".to_owned()));

        assert_eq!(run_hook(&run, Path::new(SH), never_stopped()).await, Ok(()));
    }
}
