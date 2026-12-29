//! Which shell is the user's, and how a command line runs through it.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use crate::executable::is_runnable_file;

/// zsh has been macOS's shell for new accounts since Catalina.
#[cfg(target_os = "macos")]
const DEFAULT_SHELL: &str = "/bin/zsh";
/// The shell nearly every distribution gives a new account.
#[cfg(target_os = "linux")]
const DEFAULT_SHELL: &str = "/bin/bash";

pub const LOGIN_FLAG: &str = "-l";
/// Runs a command line where the login shell would refuse `-l -i -c`.
const FALLBACK_SHELL: &str = "/bin/sh";

/// The user's login shell: `$SHELL` where it names one, else the platform's.
pub fn login_shell(shell_variable: Option<&OsStr>) -> PathBuf {
    shell_variable
        .filter(|shell| !shell.is_empty())
        .map_or_else(|| PathBuf::from(DEFAULT_SHELL), PathBuf::from)
}

/// By this process's own environment, for the PATH the user's terminal has.
pub fn own_login_shell() -> PathBuf {
    login_shell(std::env::var_os("SHELL").as_deref())
}

/// A chosen shell since uninstalled would fail every start, so the login
/// shell stands in for it.
pub fn installed_shell<'a>(chosen: Option<&'a Path>, login_shell: &'a Path) -> &'a Path {
    chosen
        .filter(|shell| is_runnable_file(shell))
        .unwrap_or(login_shell)
}

/// The program and whole arguments that run `line`, a line read as `command_line_invocation` says.
pub fn command_line_arguments(shell: &Path, line: &str) -> (PathBuf, Vec<String>) {
    let (program, flags) = command_line_invocation(shell);
    let arguments = flags.iter().copied().chain([line]);
    (program, arguments.map(str::to_owned).collect())
}

/// Laid over the environment of a shell that runs a command line: an interactive bash truncates
/// a history file it inherits, and ksh rewrites it.
pub fn no_history_file() -> (String, String) {
    ("HISTFILE".to_owned(), String::new())
}

/// The name, not the path, a shell from `command_line_arguments` starts under.
pub fn argument_zero(shell: &Path) -> OsString {
    shell.file_name().unwrap_or(OsStr::new("sh")).to_owned()
}

/// The program and flags a command line runs through so it finds the user's PATH: the
/// login shell where it takes `-l -i -c`. `$SHELL` can still name one since removed.
pub fn command_line_invocation(shell: &Path) -> (PathBuf, &'static [&'static str]) {
    if !is_runnable_file(shell) {
        return (PathBuf::from(FALLBACK_SHELL), &["-c"]);
    }
    match program_name(shell) {
        "csh" | "tcsh" => (shell.to_owned(), &["-i", "-c"]),
        "sh" | "bash" | "zsh" | "fish" | "dash" | "ksh" | "mksh" => {
            (shell.to_owned(), &[LOGIN_FLAG, "-i", "-c"])
        }
        _ => (PathBuf::from(FALLBACK_SHELL), &["-c"]),
    }
}

/// A program's own name, without the directories it was written with.
pub fn program_name(program: &Path) -> &str {
    program
        .file_name()
        .and_then(OsStr::to_str)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use multishell_test_support::scratch::scratch_dir;

    use super::*;

    #[test]
    fn the_shell_variable_names_the_login_shell_unless_it_is_empty() {
        assert_eq!(
            login_shell(Some(OsStr::new("/usr/bin/fish"))),
            Path::new("/usr/bin/fish")
        );
        assert_eq!(login_shell(Some(OsStr::new(""))), Path::new(DEFAULT_SHELL));
        assert_eq!(login_shell(None), Path::new(DEFAULT_SHELL));
    }

    #[test]
    fn a_chosen_shell_that_is_not_installed_gives_way_to_the_login_shell() {
        let login = Path::new("/bin/zsh");
        let installed = Path::new("/bin/sh");
        let gone = Path::new("/nowhere/fish");

        assert_eq!(installed_shell(Some(installed), login), installed);
        assert_eq!(installed_shell(Some(gone), login), login);
        assert_eq!(installed_shell(None, login), login);
    }

    #[test]
    fn a_shell_since_removed_or_a_folder_of_its_name_runs_a_command_line_through_sh() {
        let scratch = scratch_dir("shell gone");
        let folder = scratch.path().join("zsh");
        std::fs::create_dir(&folder).unwrap();

        for gone in [
            folder.as_path(),
            Path::new("/missing/zsh"),
            Path::new("/missing/tcsh"),
        ] {
            assert_eq!(
                command_line_invocation(gone),
                (PathBuf::from(FALLBACK_SHELL), &["-c"][..]),
                "{}",
                gone.display()
            );
        }
    }
}
