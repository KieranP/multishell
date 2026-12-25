//! A project's worktree hook run through its Shell setting's shell, else the
//! login shell; docs/design/hooks.md says what a hook finds.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use multishell_core::integrations::shells::any_shell_quoted;
use multishell_core::shared::system_words::system_words;
use multishell_subprocess::launch::Launch;
use multishell_subprocess::login_shell::installed_shell;
use multishell_subprocess::program_exit::ProgramExit;
use multishell_subprocess::program_output::CapturedProgram;
use multishell_subprocess::running_program::{RunEnding, RunningProgram, stop_sent};
use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;

use crate::shell_integration::{
    DirectoryInSh, EVAL_SCRIPT_COMMAND, SCRIPT_VARIABLE, command_line_arguments,
};

/// What the login shell's own startup printed comes before this, and is dropped.
const OUTPUT_START_MARKER: &str = "--multishell-hook-output--";

/// One hook to run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookRun {
    pub script: String,
    #[serde(with = "multishell_core::shared::wire_path")]
    pub directory: PathBuf,
    pub environment: Vec<(String, String)>,
    /// Unset after the login shell's startup, which could have set them.
    pub unset: Vec<String>,
    /// `None` waits for as long as it takes.
    pub timeout: Option<Duration>,
    /// Where it starts instead when `directory` is no folder on this host,
    /// as a pre-delete hook's worktree may already be.
    #[serde(with = "multishell_core::shared::wire_path::option")]
    pub directory_if_gone: Option<PathBuf>,
    /// The Shell setting's; `None`, or one not installed, is the login shell.
    #[serde(with = "multishell_core::shared::wire_path::option")]
    pub shell: Option<PathBuf>,
}

/// Why a hook did not finish well, with what it said after the marker. How it
/// ended is the app's to word, in the user's language.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[serde(rename_all = "snake_case")]
pub enum HookFailure {
    #[error("{message}")]
    Failed { message: String, exit: ProgramExit },
    #[error("{message}")]
    TimedOut { message: String, after: Duration },
    #[error("{message}")]
    Stopped { message: String },
    #[error("the hook could not start: {0}")]
    Unstarted(String),
}

/// Runs to its end, its timeout, or `stop`, the group hung up on then killed.
pub(crate) async fn run_hook(
    run: &HookRun,
    login_shell: &Path,
    mut stop: oneshot::Receiver<()>,
) -> Result<(), HookFailure> {
    let directory = starting_directory(run).await;
    let shell = installed_shell(run.shell.as_deref(), login_shell);
    let (program, arguments) = command_line_arguments(shell, EVAL_SCRIPT_COMMAND);
    let mut environment = run.environment.clone();
    environment.push(("HISTFILE".to_owned(), String::new()));
    environment.push((
        SCRIPT_VARIABLE.to_owned(),
        prologue(directory, &run.unset) + &run.script,
    ));
    let launch = Launch {
        argument_zero: program_name(&program),
        environment: &environment,
        ..Launch::new(&program, &arguments, directory)
    };
    let (program, child) = CapturedProgram::start(&launch)
        .map_err(|error| HookFailure::Unstarted(system_words(&error)))?;
    let (exit, ending) = RunningProgram::new(child)
        .end_or_stop(run.timeout, stop_sent(&mut stop))
        .await
        .map_err(|error| HookFailure::Unstarted(system_words(&error)))?;
    let output = program.output(exit).await;
    let message = failure_message(&output.standard_output, &output.standard_error);
    match ending {
        RunEnding::Stopped => Err(HookFailure::Stopped { message }),
        RunEnding::ByItself if exit == ProgramExit::Code(0) => Ok(()),
        RunEnding::TimedOut { after } => Err(HookFailure::TimedOut { message, after }),
        RunEnding::ByItself => Err(HookFailure::Failed { message, exit }),
    }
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
    use multishell_subprocess::process_group::{KILL_AFTER_HANG_UP, is_pid_in_use};
    use multishell_test_support::scratch::{scratch_dir, shell_wait_for, write_script};
    use multishell_test_support::shells::{ScratchShell, every_installed, installed, long_history};
    use multishell_test_support::wait::poll_until_async;

    use super::*;

    const SH: &str = "/bin/sh";
    const PATIENCE: Duration = Duration::from_secs(10);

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
        let directory = scratch.path();
        let script =
            "printf '%s' \"$MULTISHELL_BRANCH\" > made\npwd >> made\nfalse\necho never > after";

        let failure = run_hook(&hook(script, directory), Path::new(SH), never_stopped()).await;

        assert_eq!(
            failure,
            Err(HookFailure::Failed {
                message: String::new(),
                exit: ProgramExit::Code(1),
            })
        );
        let made = std::fs::read_to_string(directory.join("made")).unwrap();
        assert_eq!(made, format!("feat{}\n", directory.display()));
        assert!(!directory.join("after").exists());
    }

    #[tokio::test]
    async fn a_hook_whose_folder_is_gone_on_the_host_starts_in_the_one_named_for_that() {
        let scratch = scratch_dir("hook");
        let project = scratch.path();
        let mut run = hook("pwd > ran-in", &project.join("removed-worktree"));
        run.environment
            .push(("HOME".to_owned(), project.display().to_string()));
        run.directory_if_gone = Some(project.to_path_buf());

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

    /// `hook` through `shell`, over its scratch home alone.
    fn hook_through(shell: &ScratchShell, script: &str, directory: &Path) -> HookRun {
        let mut run = hook(script, directory);
        run.environment = shell.environment();
        run
    }

    #[tokio::test]
    async fn a_hook_is_read_as_sh_in_its_folder_whatever_the_startup_files_do() {
        let script = format!(
            "for file in *.nomatch; do :; done\n\
             if env | grep -q {SCRIPT_VARIABLE}; then echo leaked; fi\n\
             printf '%s in %s\\n' \"$STARTUP\" \"$(pwd -P)\"\nexit 3"
        );
        let noise = "echo noise\necho noise >&2\n";
        let exporting = format!("export STARTUP=read\ncd /\n{noise}");
        let moving_loudly = "chpwd() { echo moved; echo moved >&2; false; }\n";
        for path in every_installed() {
            let shell = ScratchShell::new(path);
            std::fs::create_dir_all(shell.home().join(".config/fish")).unwrap();
            shell.write_startup_file(".zshrc", &format!("{exporting}{moving_loudly}"));
            shell.write_startup_file(".bash_profile", &exporting);
            shell.write_startup_file(".profile", &exporting);
            shell.write_startup_file(".tcshrc", "setenv STARTUP read\ncd /\necho noise\n");
            let in_fish = format!("set -gx STARTUP read\ncd /\n{noise}");
            shell.write_startup_file(".config/fish/config.fish", &in_fish);
            let scratch = scratch_dir("hook");
            let folder = scratch.path().join("it's here!x a\\b");
            std::fs::create_dir(&folder).unwrap();
            let run = hook_through(&shell, &script, &folder);

            let failure = run_hook(&run, &shell.path, never_stopped()).await;

            let message = format!("read in {}", folder.display());
            let exit = ProgramExit::Code(3);
            assert_eq!(
                failure,
                Err(HookFailure::Failed { message, exit }),
                "{path}"
            );
        }
    }

    #[tokio::test]
    async fn a_hook_whose_folder_goes_as_the_shell_starts_runs_nothing() {
        for (path, startup_file) in [("/bin/zsh", ".zshrc"), ("/bin/tcsh", ".tcshrc")] {
            if installed(&[path]).is_empty() {
                continue;
            }
            let shell = ScratchShell::new(path);
            let folder = shell.home().join("worktree");
            std::fs::create_dir(&folder).unwrap();
            shell.write_startup_file(startup_file, &format!("cd /; rmdir {}\n", folder.display()));
            let ran = shell.home().join("ran");
            let run = hook_through(&shell, &format!("touch {}", ran.display()), &folder);

            let outcome = run_hook(&run, &shell.path, never_stopped()).await;

            assert!(outcome.is_err(), "{path}: {outcome:?}");
            assert!(!folder.exists());
            assert!(!ran.exists(), "{path}");
        }
    }

    #[tokio::test]
    async fn a_hook_leaves_a_history_file_the_environment_names_alone() {
        for path in installed(&["/bin/bash", "/bin/sh", "/bin/ksh"]) {
            let shell = ScratchShell::new(path);
            let history = shell.home().join("zsh_history");
            std::fs::write(&history, long_history()).unwrap();
            for startup_file in [".bash_profile", ".profile"] {
                shell.write_startup_file(startup_file, "HISTFILESIZE=10\n");
            }
            let mut run = hook_through(&shell, "true", shell.home());
            let named = ("HISTFILE".to_owned(), history.display().to_string());
            run.environment.push(named);

            let outcome = run_hook(&run, &shell.path, never_stopped()).await;

            assert_eq!(outcome, Ok(()), "{path}");
            assert_eq!(std::fs::read_to_string(&history).unwrap(), long_history());
        }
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
                exit: ProgramExit::Code(3),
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
        assert!(poll_until_async(PATIENCE, || ready.exists()).await);
        stop.send(()).unwrap();
        let ended = running.await.unwrap();
        assert!(
            matches!(ended, Err(HookFailure::Stopped { .. })),
            "{ended:?}"
        );
    }

    #[tokio::test]
    async fn a_server_a_hook_leaves_running_writes_on_past_a_full_pipe_once_the_hook_has_ended() {
        const PAST_A_FULL_PIPE: usize = 200_000;
        let scratch = scratch_dir("hook");
        let go = scratch.path().join("go");
        let script = format!(
            "({}\nhead -c {PAST_A_FULL_PIPE} /dev/zero && : > wrote\n: > finished) &",
            shell_wait_for(&go)
        );
        let run = hook(&script, scratch.path());
        let login = Path::new(SH);

        let ended = tokio::time::timeout(
            Duration::from_secs(10),
            run_hook(&run, login, never_stopped()),
        )
        .await;
        assert_eq!(ended, Ok(Ok(())));
        std::fs::write(&go, "").unwrap();
        let finished = scratch.path().join("finished");
        let has_finished = poll_until_async(PATIENCE, || finished.exists()).await;

        assert!(has_finished, "the server never finished");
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
            "(trap '' HUP; : > ignoring; exec sleep 30) &\necho $! > child\nwait",
            scratch.path(),
        );
        let running = tokio::spawn(async move { run_hook(&run, Path::new(SH), stopped).await });
        let ignoring = scratch.path().join("ignoring");
        let written_pid = || -> Option<i32> {
            let written = std::fs::read_to_string(scratch.path().join("child"));
            written.ok()?.trim().parse().ok()
        };
        let has_started = || ignoring.exists() && written_pid().is_some();
        assert!(poll_until_async(PATIENCE, has_started).await);
        let child = written_pid().unwrap();

        stop.send(()).unwrap();
        let ended = running.await.unwrap();
        assert!(
            matches!(ended, Err(HookFailure::Stopped { .. })),
            "{ended:?}"
        );
        tokio::time::sleep(KILL_AFTER_HANG_UP + Duration::from_millis(500)).await;

        assert!(
            !is_pid_in_use(child),
            "pid {child} outlived the hook's grace"
        );
    }

    #[tokio::test]
    async fn a_child_the_hang_up_made_the_hook_start_is_killed_after_the_grace() {
        let scratch = scratch_dir("hook");
        let (stop, stopped) = oneshot::channel();
        let run = hook(
            "trap 'sleep 30 & echo $! > child; exit 1' HUP\n: > ready\n\
             while :; do sleep 0.05 || :; done",
            scratch.path(),
        );
        let running = tokio::spawn(async move { run_hook(&run, Path::new(SH), stopped).await });
        assert!(poll_until_async(PATIENCE, || scratch.path().join("ready").exists()).await);

        stop.send(()).unwrap();
        let ended = running.await.unwrap();
        let child = std::fs::read_to_string(scratch.path().join("child")).unwrap();
        let child: i32 = child.trim().parse().unwrap();
        tokio::time::sleep(KILL_AFTER_HANG_UP + Duration::from_millis(500)).await;

        assert!(ended.is_err(), "{ended:?}");
        assert!(
            !is_pid_in_use(child),
            "pid {child} outlived the hook's grace"
        );
    }

    #[tokio::test]
    async fn a_stopped_hook_ends_as_stopped_with_what_it_printed() {
        let scratch = scratch_dir("hook");
        let (stop, stopped) = oneshot::channel();
        let run = hook("echo started\n: > ready\nsleep 30", scratch.path());
        let running = tokio::spawn(async move { run_hook(&run, Path::new(SH), stopped).await });
        assert!(poll_until_async(PATIENCE, || scratch.path().join("ready").exists()).await);

        stop.send(()).unwrap();

        let message = "started".to_owned();
        assert_eq!(
            running.await.unwrap(),
            Err(HookFailure::Stopped { message })
        );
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
