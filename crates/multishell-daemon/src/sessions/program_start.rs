//! The program a session runs, its start in a pty, and what its exit leaves to end.

use std::ffi::OsString;
use std::io;
use std::os::fd::OwnedFd;
use std::path::Path;

use multishell_core::model::worktree_placeholder::WorktreePlaceholder;
use multishell_core::shared::terminal::TerminalSize;
use multishell_subprocess::launch::{Launch, spawn_in_pty};
use multishell_subprocess::login_shell::{installed_shell, login_shell};
use multishell_subprocess::process_group::{KILL_AFTER_HANG_UP, hang_up_group, kill_group};
use multishell_subprocess::program_exit::{Child, ProgramExit};

use super::session_environment::variable;
use crate::protocol::{SessionLaunch, SessionProgram};
use crate::pty;
use crate::shell_integration::{
    ActionTab, IntegrationFiles, ShellStart, action_then_shell, command_then_shell, shell_start,
};

/// The daemon's own, from a terminal other than the one the session is in.
const OTHER_TERMINALS_VARIABLES: &[&str] = &["VTE_VERSION"];

/// In a pty of its own, whose controller comes back with it.
pub(super) fn spawn(
    start: &ShellStart,
    directory: &Path,
    environment: &[(String, OsString)],
    size: TerminalSize,
) -> io::Result<(OwnedFd, Child)> {
    let (controller, replica) = pty::open(size)?;
    let launch = Launch {
        program: &start.program,
        argument_zero: start.argument_zero.clone(),
        arguments: &start.arguments,
        directory,
        environment,
        removed: OTHER_TERMINALS_VARIABLES,
        recorded_name: None,
    };
    Ok((controller, spawn_in_pty(&launch, replica)?))
}

pub(super) fn program(
    launch: &SessionLaunch,
    integration: Option<&IntegrationFiles>,
) -> ShellStart {
    let login_shell = login_shell(variable("SHELL", &launch.environment).as_deref());
    let shell = || {
        let shell = installed_shell(launch.shell.as_deref(), &login_shell);
        let zdotdir = variable("ZDOTDIR", &launch.environment);
        shell_start(shell, integration, zdotdir.as_deref())
    };
    match &launch.runs {
        SessionProgram::Shell => shell(),
        SessionProgram::Command(command) => ShellStart {
            program: command.program.clone(),
            argument_zero: command.program.clone().into_os_string(),
            arguments: command.arguments.clone(),
            environment: Vec::new(),
        },
        SessionProgram::TabCommand(words) if words.is_empty() => shell(),
        SessionProgram::TabCommand(words) => command_then_shell(words, &login_shell, &shell()),
        SessionProgram::ActionScript(script) => {
            let port = WorktreePlaceholder::Port.variable();
            let action = ActionTab {
                script,
                directory: &launch.directory,
                helper: integration.and_then(IntegrationFiles::helper),
                has_port: launch.environment.iter().any(|(name, _)| name == port),
            };
            action_then_shell(&action, &login_shell, &shell())
        }
    }
}

/// -1 reads as a failure. A wait that failed for any reason but a child
/// reaped elsewhere left it unreaped, so its group is still its own to signal.
pub(super) fn recorded_exit(ended: io::Result<ProgramExit>) -> (ProgramExit, bool) {
    match ended {
        Ok(exit) => (exit, false),
        Err(error) => {
            let is_reaped_elsewhere =
                error.raw_os_error() == Some(rustix::io::Errno::CHILD.raw_os_error());
            (ProgramExit::Code(-1), !is_reaped_elsewhere)
        }
    }
}

/// Nothing waits on the program any longer, so the kill follows on a timer.
pub(super) fn hang_up_then_kill(pid: i32) {
    hang_up_group(pid);
    tokio::spawn(async move {
        tokio::time::sleep(KILL_AFTER_HANG_UP).await;
        kill_group(pid);
    });
}

#[cfg(test)]
mod tests {
    use multishell_test_support::scratch::{scratch_dir, write_script};

    use super::*;
    use crate::test_support::launch_in;

    #[test]
    fn a_wait_that_failed_with_the_child_unreaped_leaves_a_program_to_hang_up() {
        let failed = io::Error::other("no child signal handler");
        assert_eq!(recorded_exit(Err(failed)), (ProgramExit::Code(-1), true));
    }

    #[test]
    fn a_child_reaped_elsewhere_or_one_that_exited_has_no_program_left_to_hang_up() {
        let reaped = io::Error::from_raw_os_error(rustix::io::Errno::CHILD.raw_os_error());
        assert_eq!(recorded_exit(Err(reaped)), (ProgramExit::Code(-1), false));
        assert_eq!(
            recorded_exit(Ok(ProgramExit::Signal(9))),
            (ProgramExit::Signal(9), false)
        );
    }

    #[test]
    fn a_chosen_shell_is_started_and_a_tabs_command_runs_in_the_login_shell_before_it() {
        let scratch = scratch_dir("chosen-shell");
        let chosen = write_script("exit 0", &scratch.path().join("fish")).unwrap();
        let launch = |runs| SessionLaunch {
            environment: vec![("SHELL".to_owned(), "/bin/sh".into())],
            ..launch_through(&chosen, runs)
        };

        let plain = program(&launch(SessionProgram::Shell), None);
        let through = program(&launch(tab_command("claude")), None);

        assert_eq!(plain.program, chosen);
        assert_eq!(through.program, Path::new("/bin/sh"));
        let line = through.arguments.last().unwrap();
        let expected = format!("\nclaude\nexec {}", chosen.display());
        assert!(line.contains(expected.as_str()), "{line}");
    }

    #[test]
    fn a_chosen_shell_that_is_no_longer_installed_gives_way_to_the_login_shell() {
        let gone = Path::new("/no/such/shell");
        let login_shell = login_shell(std::env::var_os("SHELL").as_deref());

        let plain = program(&launch_through(gone, SessionProgram::Shell), None);
        let through = program(&launch_through(gone, tab_command("claude")), None);

        assert_eq!(plain.program, login_shell);
        let line = through.arguments.last().unwrap();
        assert!(!line.contains("/no/such/shell"), "{line}");
    }

    fn tab_command(word: &str) -> SessionProgram {
        SessionProgram::TabCommand(vec![word.to_owned()])
    }

    fn launch_through(shell: &Path, runs: SessionProgram) -> SessionLaunch {
        SessionLaunch {
            runs,
            shell: Some(shell.to_path_buf()),
            ..launch_in(Path::new("/"))
        }
    }
}
