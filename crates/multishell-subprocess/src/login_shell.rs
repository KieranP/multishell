//! Which shell is the user's.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::executable::is_runnable_file;

/// zsh has been macOS's shell for new accounts since Catalina.
#[cfg(target_os = "macos")]
const DEFAULT_SHELL: &str = "/bin/zsh";
/// The shell nearly every distribution gives a new account.
#[cfg(target_os = "linux")]
const DEFAULT_SHELL: &str = "/bin/bash";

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

#[cfg(test)]
mod tests {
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
}
