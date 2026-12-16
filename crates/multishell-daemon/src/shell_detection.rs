//! The shells a host offers for new tabs: those `/etc/shells` lists and the
//! usual ones on its login shell's PATH.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use multishell_core::integrations::shells::EXTRA_SHELL_NAMES_TO_SEARCH;
use serde::{Deserialize, Serialize};

use crate::executable::{find_executable, is_runnable_file};
use crate::login_environment::LoginEnvironment;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostShells {
    /// The shell a pane starts where no other is chosen.
    #[serde(with = "crate::protocol::wire_path")]
    pub login_shell: PathBuf,
    pub is_login_shell_installed: bool,
    /// Each executable once, by its name and then its path.
    pub found: Vec<String>,
}

/// `/etc/shells` as it stands, empty where a host has none.
pub(crate) fn listed_shells() -> String {
    std::fs::read_to_string("/etc/shells").unwrap_or_default()
}

pub(crate) fn host_shells(environment: &LoginEnvironment, listed: &str) -> HostShells {
    let in_the_list = listed
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(PathBuf::from)
        .filter(|path| is_runnable_file(path));
    let on_the_path = EXTRA_SHELL_NAMES_TO_SEARCH.iter().filter_map(|name| {
        let path = environment.path()?;
        find_executable(name, OsStr::new(path))
    });
    let mut found: Vec<String> = in_the_list
        .chain(on_the_path)
        .map(|shell| shell.display().to_string())
        .collect();
    let name = |shell: &String| shell.rsplit('/').next().map(str::to_owned);
    found.sort_by_cached_key(|shell| (name(shell), shell.clone()));
    found.dedup();
    HostShells {
        is_login_shell_installed: is_installed(&environment.shell, environment),
        login_shell: environment.shell.clone(),
        found,
    }
}

/// `$SHELL` may name a shell alone, which the PATH resolves.
fn is_installed(shell: &Path, environment: &LoginEnvironment) -> bool {
    if shell.is_absolute() {
        return is_runnable_file(shell);
    }
    let name = shell.to_string_lossy();
    environment
        .path()
        .is_some_and(|path| find_executable(&name, OsStr::new(path)).is_some())
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use multishell_test_support::scratch::{scratch_dir, write_script};

    use super::*;

    fn environment(shell: &Path, bin: &Path) -> LoginEnvironment {
        LoginEnvironment {
            shell: shell.to_owned(),
            variables: HashMap::from([("PATH".to_owned(), bin.display().to_string())]),
            fallback_reason: None,
        }
    }

    #[test]
    fn listed_shells_and_those_on_the_login_path_are_found_once_each_by_name_then_path() {
        let folder = scratch_dir("shells-bin");
        let script = |place: &str| {
            let path = folder.path().join(place);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            write_script("exit 0", &path).unwrap();
            path.display().to_string()
        };
        let [zsh, late_bash, early_bash] = ["a/zsh", "b/bash", "a/bash"].map(script);
        let fish = script("login/fish");
        let missing = folder.path().join("missing").display().to_string();
        let file = format!("# comment\n{zsh}\n\n{missing}\n{late_bash}\n{early_bash}\n{fish}\n");
        let login = folder.path().join("login");

        let shells = host_shells(&environment(Path::new(&zsh), &login), &file);

        assert_eq!(shells.found, [early_bash, late_bash, fish, zsh]);
        assert!(shells.is_login_shell_installed);
    }

    #[test]
    fn a_shell_only_on_the_login_path_is_found_and_a_login_shell_gone_is_said() {
        let bin = scratch_dir("shells-path");
        let nu = bin.path().join("nu");
        write_script("exit 0", &nu).unwrap();

        let shells = host_shells(
            &environment(&bin.path().join("uninstalled"), bin.path()),
            "",
        );

        assert_eq!(shells.found, [nu.display().to_string()]);
        assert!(!shells.is_login_shell_installed);
    }
}
