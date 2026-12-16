//! The shells a host offers for new tabs: those `/etc/shells` lists, then the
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
    /// Each executable once, `/etc/shells`' order first.
    pub found: Vec<String>,
}

/// `/etc/shells` as it stands, empty where a host has none.
pub(crate) fn listed_shells() -> String {
    std::fs::read_to_string("/etc/shells").unwrap_or_default()
}

pub(crate) fn host_shells(environment: &LoginEnvironment, listed: &str) -> HostShells {
    let mut found: Vec<String> = Vec::new();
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
    for shell in in_the_list.chain(on_the_path) {
        let shell = shell.display().to_string();
        if !found.contains(&shell) {
            found.push(shell);
        }
    }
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
    fn the_listed_shells_come_first_then_those_on_the_login_path_each_once() {
        let bin = scratch_dir("shells-bin");
        let script = |name: &str| {
            let path = bin.path().join(name);
            write_script("exit 0", &path).unwrap();
            path.display().to_string()
        };
        let (fish, listed) = (script("fish"), script("listed"));
        let missing = bin.path().join("missing").display().to_string();
        let file = format!("# comment\n{listed}\n\n{missing}\n{fish}\n");

        let shells = host_shells(&environment(Path::new(&listed), bin.path()), &file);

        assert_eq!(shells.found, [listed, fish]);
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
