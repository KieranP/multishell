//! Linux's desktop entries: which one the user has set for a type, and opening a file in it.

use std::path::Path;
use std::process::{Command, Stdio};

#[cfg(not(feature = "test-support"))]
use super::OpenFailure;
use super::desktop_command::desktop_command;
use crate::CommandFailure;

/// Opens `target` in the entry set for `mime_type`, whatever its own type is. Blocking, for as
/// long as that takes to start.
#[cfg(not(feature = "test-support"))]
pub(super) fn open_in_default_entry(mime_type: &str, target: &Path) -> Result<(), OpenFailure> {
    let entry = default_entry(mime_type)?.ok_or(OpenFailure::NoApplication)?;
    Ok(launch(&mut desktop_entry_command(&entry, target))?)
}

/// The entry set for `mime_type`, such as `org.gnome.TextEditor.desktop`. Blocking.
#[cfg(not(feature = "test-support"))]
fn default_entry(mime_type: &str) -> Result<Option<String>, CommandFailure> {
    let mut query = Command::new("xdg-mime");
    query.args(["query", "default", mime_type]);
    let entry = super::run_opener(&mut query)?.trim().to_owned();
    Ok((!entry.is_empty()).then_some(entry))
}

/// Takes no output: what gtk-launch starts holds its pipes open until it quits.
fn launch(command: &mut Command) -> Result<(), CommandFailure> {
    let silent = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let status = silent.status()?;
    if status.success() {
        Ok(())
    } else {
        Err(CommandFailure::Ended(status.into()))
    }
}

pub(super) fn desktop_entry_command(entry: &str, target: &Path) -> Command {
    let mut launch = desktop_command("gtk-launch");
    launch.arg(entry).arg(target);
    launch
}

#[cfg(test)]
mod tests {
    use multishell_subprocess::program_exit::ProgramExit;
    use multishell_test_support::scratch::scratch_dir;

    use super::*;

    #[test]
    fn a_file_is_one_argument_after_the_entry_that_opens_it() {
        let command = desktop_entry_command("gedit.desktop", Path::new("/a b/run.command"));
        let arguments: Vec<_> = command.get_args().collect();

        assert_eq!(command.get_program(), "gtk-launch");
        assert_eq!(arguments, ["gedit.desktop", "/a b/run.command"]);
    }

    #[test]
    fn a_launch_ends_while_what_it_started_still_runs() {
        let scratch = scratch_dir("desktop-entry");
        let (quit, ended) = (scratch.path().join("quit"), scratch.path().join("ended"));
        let mut starts_a_program = Command::new("/bin/sh");
        starts_a_program
            .args([
                "-c",
                "(for i in $(seq 100); do [ -e \"$1\" ] && break; sleep 0.1; done; : > \"$2\") &",
                "sh",
            ])
            .args([&quit, &ended]);

        assert_eq!(launch(&mut starts_a_program), Ok(()));

        assert!(!ended.exists());
        std::fs::write(quit, "").unwrap();
        let has_ended = || ended.exists();
        assert!(multishell_test_support::wait::poll_until(
            std::time::Duration::from_secs(60),
            has_ended
        ));
    }

    #[test]
    fn a_launch_that_fails_says_how_it_ended() {
        for (script, exit, logged) in [
            ("exit 3", ProgramExit::Code(3), "ended with status 3"),
            ("kill -9 $$", ProgramExit::Signal(9), "ended with signal 9"),
        ] {
            let mut fails = Command::new("/bin/sh");
            fails.args(["-c", script]);

            let failure = launch(&mut fails).unwrap_err();

            assert_eq!(failure, CommandFailure::Ended(exit));
            assert_eq!(failure.to_string(), logged);
        }
    }
}
