//! Programs started away from this process's terminal: a session's with the pty as
//! its own, any other in a session or a group of its own.

use std::ffi::{OsStr, OsString};
use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::process::CommandExt as _;
use std::path::Path;
use std::process::{Command, Stdio};

use process_wrap::tokio::{CommandWrap, ProcessGroup, ProcessSession};

use crate::controlling_terminal::may_have_controlling_terminal;
use crate::ignored_signals::handle_ignored_signals;
use crate::inherited_variables::inherited_shell_state;
#[cfg(target_os = "macos")]
use crate::libnotify_setup::finish_libnotify_setup;
use crate::program_exit::Child;
use crate::pty::{Pts, pty_error};
use crate::run_recording::begin_run;

/// What a session's program is started as. Arguments and variables' values are
/// text, or bytes where a path that is not UTF-8 must reach the program whole.
pub struct Launch<'a, Argument = String, Value = String> {
    pub program: &'a Path,
    /// What the program sees as its name: `-zsh` makes zsh a login shell.
    pub argument_zero: OsString,
    pub arguments: &'a [Argument],
    pub directory: &'a Path,
    /// Laid over this process's own environment, adding or replacing.
    pub environment: &'a [(String, Value)],
    /// Names taken out of this process's own environment, unless `environment` sets them.
    pub removed: &'a [&'a str],
    /// What a run recording calls it, less any value; `None` leaves it out.
    pub recorded_name: Option<String>,
}

impl<'a, Argument> Launch<'a, Argument> {
    /// Under its own path as its name, in this process's environment, unrecorded.
    pub fn new(
        program: &'a Path,
        arguments: &'a [Argument],
        directory: &'a Path,
    ) -> Launch<'a, Argument> {
        Launch {
            program,
            argument_zero: program.as_os_str().to_owned(),
            arguments,
            directory,
            environment: &[],
            removed: &[],
            recorded_name: None,
        }
    }
}

/// No program is given what the shell that launched this process kept. The last word on a name
/// stands, so `environment` comes after what is taken out.
fn command(launch: &Launch<'_, impl AsRef<OsStr>, impl AsRef<OsStr>>) -> Command {
    let mut command = Command::new(launch.program);
    command
        .arg0(&launch.argument_zero)
        .args(launch.arguments)
        .current_dir(launch.directory);
    for name in launch.removed {
        command.env_remove(name);
    }
    for name in inherited_shell_state() {
        command.env_remove(name);
    }
    command.envs(launch.environment.iter().map(|(name, value)| (name, value)));
    command
}

/// The replica is the new session's controlling terminal and its program's
/// standard streams; pty-process calls setsid and TIOCSCTTY in the child.
pub fn spawn_in_pty(
    launch: &Launch<'_, String, impl AsRef<OsStr>>,
    replica: Pts,
) -> io::Result<Child> {
    let command = tokio::process::Command::from(command(launch));
    #[cfg(target_os = "macos")]
    finish_libnotify_setup();
    handle_ignored_signals();
    let handle = pty_process::Command::from(command)
        .spawn(replica)
        .map_err(pty_error)?;
    Child::new(Box::new(handle))
}

/// A program that outlives the caller, in a session of its own, writing to
/// `log`. std's spawn, as the caller has no runtime and exits first.
pub fn spawn_unattended(launch: &Launch<'_>, log: &OwnedFd) -> io::Result<()> {
    let mut command = command(launch);
    command
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log.try_clone()?);
    let mut wrapped = process_wrap::std::CommandWrap::from(command);
    wrapped.wrap(process_wrap::std::ProcessSession);
    #[cfg(target_os = "macos")]
    finish_libnotify_setup();
    wrapped.spawn()?;
    Ok(())
}

/// A program given no pipes, as one that stays open would hold them, and whose
/// output no one reads.
pub fn spawn_without_pipes(launch: &Launch<'_, impl AsRef<OsStr>>) -> io::Result<Child> {
    spawn_detached(launch, Stdio::null(), Stdio::null(), Stdio::null())
}

/// The command, and with it the child's ends of the pipes, is dropped before
/// this returns, or the reads never end.
pub(crate) fn spawn_detached(
    launch: &Launch<'_, impl AsRef<OsStr>>,
    input: Stdio,
    output: Stdio,
    errors: Stdio,
) -> io::Result<Child> {
    let mut command = command(launch);
    command.stdin(input).stdout(output).stderr(errors);
    let mut wrapped = CommandWrap::from(tokio::process::Command::from(command));
    // Only a session keeps a terminal from it, but it takes a fork, which costs more and needs
    // care on macOS. See docs/develop/starting-programs.md.
    if may_have_controlling_terminal() {
        #[cfg(target_os = "macos")]
        finish_libnotify_setup();
        wrapped.wrap(ProcessSession);
    } else {
        wrapped.wrap(ProcessGroup::leader());
    }
    let run = begin_run(launch.recorded_name.as_deref(), launch.directory);
    Ok(Child {
        run,
        ..Child::new(wrapped.spawn()?)?
    })
}

#[cfg(test)]
mod tests {
    use multishell_test_support::detached::{Stderr, detached_output};
    use multishell_test_support::rerun::{is_rerun, rerun_arguments, rerun_environment};
    use rustix::process::{Signal, getpgid, getsid};
    use tokio::io::AsyncReadExt;

    use super::*;
    use crate::process_group::{kill_group, process_id};
    use crate::program_exit::{ProgramExit, wait_for_exit};
    use crate::program_output::run_to_end;
    use crate::pty::open_pair;

    fn environment_change(launch: &Launch<'_>, name: &str) -> Option<Option<String>> {
        command(launch)
            .get_envs()
            .find(|(changed, _)| *changed == name)
            .map(|(_, value)| value.map(|value| value.to_string_lossy().into_owned()))
    }

    #[test]
    fn a_variable_overridden_twice_takes_its_last_value() {
        let overrides = [
            ("MULTISHELL_PROBE".to_owned(), "first".to_owned()),
            ("MULTISHELL_PROBE".to_owned(), "last".to_owned()),
        ];
        let launch = Launch {
            environment: &overrides,
            ..Launch::new(Path::new("/bin/sh"), &[], Path::new("/"))
        };
        assert_eq!(
            environment_change(&launch, "MULTISHELL_PROBE"),
            Some(Some("last".into()))
        );
    }

    #[test]
    fn a_removed_variable_is_left_out_unless_the_launch_sets_it() {
        let without = Launch {
            removed: &["PATH"],
            ..Launch::new(Path::new("/bin/sh"), &[], Path::new("/"))
        };
        assert_eq!(environment_change(&without, "PATH"), Some(None));
        let set = [("PATH".to_owned(), "/x".to_owned())];
        let with = Launch {
            environment: &set,
            ..without
        };
        assert_eq!(environment_change(&with, "PATH"), Some(Some("/x".into())));
    }

    #[tokio::test]
    async fn with_no_terminal_a_program_leads_a_group_in_this_session() {
        if !is_rerun() {
            let said = detached_output(
                std::env::current_exe().unwrap().to_str().unwrap(),
                &rerun_arguments(
                    "launch::tests::with_no_terminal_a_program_leads_a_group_in_this_session",
                ),
                &rerun_environment(),
                "",
                Stderr::WithOutput,
            );
            let said = said.unwrap();
            assert!(said.contains("1 passed"), "{said}");
            return;
        }
        let launch = Launch::new(
            Path::new("/bin/sh"),
            &["-c", "sleep 30 & wait"],
            Path::new("/"),
        );
        let child = spawn_without_pipes(&launch).unwrap();
        let pid = child.pid;
        let its_own = process_id(pid);

        assert_eq!(getpgid(its_own).ok(), its_own);
        assert_eq!(getsid(its_own).unwrap(), getsid(None).unwrap());
        kill_group(pid);
        assert_eq!(wait_for_exit(child).await.unwrap(), ProgramExit::Signal(9));
    }

    #[tokio::test]
    async fn a_program_cannot_reach_the_terminal_this_process_was_started_from() {
        if !is_rerun() {
            let (exit, said) = rerun_in_pty(
                "launch::tests::a_program_cannot_reach_the_terminal_this_process_was_started_from",
            )
            .await;
            assert_eq!(exit, ProgramExit::Code(0), "{said}");
            return;
        }
        assert!(std::fs::File::open("/dev/tty").is_ok());
        let launch = Launch::new(
            Path::new("/bin/sh"),
            &["-c", "true < /dev/tty && printf reached"],
            Path::new("/"),
        );

        let output = run_to_end(&launch).await.unwrap();

        assert_eq!(output.standard_output, b"");
        assert!(!output.succeeded());
    }

    async fn rerun_in_pty(test: &str) -> (ProgramExit, String) {
        let (mut controller, replica) = open_pair().unwrap();
        let program = std::env::current_exe().unwrap();
        let arguments = rerun_arguments(test).map(str::to_owned);
        let launch = Launch {
            environment: &rerun_environment(),
            ..Launch::new(&program, &arguments, Path::new("/"))
        };
        let child = spawn_in_pty(&launch, replica).unwrap();
        let mut said = Vec::new();
        let _closed = controller.read_to_end(&mut said).await;
        let exit = wait_for_exit(child).await.unwrap();
        (exit, String::from_utf8_lossy(&said).into_owned())
    }

    #[tokio::test]
    async fn a_pane_hears_the_signals_this_process_was_started_ignoring_and_still_ignores() {
        const TEST: &str = "launch::tests::a_pane_hears_the_signals_this_process_was_started_ignoring_and_still_ignores";
        if !is_rerun() {
            let program = std::env::current_exe().unwrap();
            let ignoring = "trap '' HUP INT QUIT; exec \"$@\"";
            let mut arguments = vec!["-c", ignoring, "sh", program.to_str().unwrap()];
            arguments.extend(rerun_arguments(TEST));
            let environment = rerun_environment();
            let said = detached_output("/bin/sh", &arguments, &environment, "", Stderr::WithOutput);
            let said = said.unwrap();
            assert!(said.contains("1 passed"), "{said}");
            return;
        }
        for (name, signal) in [
            ("HUP", Signal::HUP),
            ("INT", Signal::INT),
            ("QUIT", Signal::QUIT),
        ] {
            let arguments = ["-c".to_owned(), format!("kill -{name} $$")];
            let launch = Launch::new(Path::new("/bin/sh"), &arguments, Path::new("/"));
            let (_controller, replica) = open_pair().unwrap();
            let child = spawn_in_pty(&launch, replica).unwrap();
            let exit = wait_for_exit(child).await.unwrap();
            assert_eq!(exit, ProgramExit::Signal(signal.as_raw()), "{name}");
            rustix::process::kill_process(rustix::process::getpid(), signal).unwrap();
        }
    }

    #[cfg(target_os = "macos")]
    mod beside_another_threads_first_libnotify_use {
        use std::net::ToSocketAddrs;
        use std::time::Duration;

        use super::*;

        const PROCESSES: usize = 200;
        const PROCESSES_AT_ONCE: usize = 10;
        // Measured: where the fork most often meets the setup.
        const HEAD_START_IN_A_PTY: Duration = Duration::ZERO;
        const HEAD_START_WITH_A_TERMINAL: Duration = Duration::from_micros(50);

        async fn reruns_that_failed(test: &'static str) -> Vec<String> {
            let mut failed = Vec::new();
            for _ in 0..PROCESSES / PROCESSES_AT_ONCE {
                let runs: Vec<_> = (0..PROCESSES_AT_ONCE)
                    .map(|_| tokio::spawn(rerun_in_pty(test)))
                    .collect();
                for run in runs {
                    let (exit, said) = run.await.unwrap();
                    if exit != ProgramExit::Code(0) {
                        failed.push(said);
                    }
                }
            }
            failed
        }

        fn use_libnotify_first_on_another_thread(after: Duration) -> std::thread::JoinHandle<()> {
            std::thread::spawn(move || {
                std::thread::sleep(after);
                let _ = ("127.1", 0).to_socket_addrs();
            })
        }

        fn launch() -> Launch<'static> {
            Launch::new(Path::new("/usr/bin/true"), &[], Path::new("/"))
        }

        #[tokio::test]
        async fn a_program_started_in_a_pty_lives_to_its_exec() {
            if !is_rerun() {
                let failed = reruns_that_failed(
                    "launch::tests::beside_another_threads_first_libnotify_use::a_program_started_in_a_pty_lives_to_its_exec",
                )
                .await;
                assert!(
                    failed.is_empty(),
                    "{} of {PROCESSES}: {}",
                    failed.len(),
                    failed[0]
                );
                return;
            }
            let (_controller, replica) = open_pair().unwrap();
            let other = use_libnotify_first_on_another_thread(HEAD_START_IN_A_PTY);
            let child = spawn_in_pty(&launch(), replica).unwrap();
            assert_eq!(wait_for_exit(child).await.unwrap(), ProgramExit::Code(0));
            other.join().unwrap();
        }

        #[tokio::test]
        async fn a_program_started_where_there_is_a_terminal_lives_to_its_exec() {
            if !is_rerun() {
                let failed = reruns_that_failed(
                    "launch::tests::beside_another_threads_first_libnotify_use::a_program_started_where_there_is_a_terminal_lives_to_its_exec",
                )
                .await;
                assert!(
                    failed.is_empty(),
                    "{} of {PROCESSES}: {}",
                    failed.len(),
                    failed[0]
                );
                return;
            }
            assert!(may_have_controlling_terminal());
            let other = use_libnotify_first_on_another_thread(HEAD_START_WITH_A_TERMINAL);
            let child = spawn_without_pipes(&launch()).unwrap();
            assert_eq!(wait_for_exit(child).await.unwrap(), ProgramExit::Code(0));
            other.join().unwrap();
        }
    }
}
