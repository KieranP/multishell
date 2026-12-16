//! Which catalogue agents a host can start: each one's executable looked up
//! on its login shell's PATH.

use std::ffi::OsStr;
use std::path::PathBuf;

use multishell_core::shared::agents::{AGENTS, agent};
use serde::{Deserialize, Serialize};

use crate::executable::find_executable;
use crate::login_environment::LoginEnvironment;
use crate::shell_integration::command_line_invocation;

/// What a host answers once its login shell has.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostAgents {
    /// What a tab's command runs through, the login shell or `/bin/sh` for it,
    /// whose name says how a custom command's quotes read.
    #[serde(with = "crate::protocol::wire_path")]
    pub shell: PathBuf,
    /// Catalogue ids, in catalogue order.
    pub installed: Vec<String>,
    /// Why the daemon's own PATH stood in for the login shell's.
    pub fallback_reason: Option<String>,
}

impl HostAgents {
    pub fn is_installed(&self, id: &str) -> bool {
        self.installed.iter().any(|it| it == id)
    }
}

pub(crate) fn host_agents(environment: &LoginEnvironment) -> HostAgents {
    HostAgents {
        shell: command_line_invocation(&environment.shell).0,
        installed: AGENTS
            .iter()
            .filter(|agent| executable_of(agent.id, environment).is_some())
            .map(|agent| agent.id.to_owned())
            .collect(),
        fallback_reason: environment.fallback_reason.clone(),
    }
}

/// `None` for an id the catalogue lacks, or one not on the PATH.
pub(crate) fn executable_of(id: &str, environment: &LoginEnvironment) -> Option<PathBuf> {
    let path = environment.path()?;
    find_executable(agent(id)?.executable, OsStr::new(path))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use multishell_test_support::scratch::{scratch_dir, write_script};

    use super::*;

    fn environment(path: &str) -> LoginEnvironment {
        LoginEnvironment {
            shell: PathBuf::from("/bin/zsh"),
            variables: HashMap::from([("PATH".to_owned(), path.to_owned())]),
            fallback_reason: None,
        }
    }

    #[test]
    fn an_agent_is_installed_where_its_executable_is_on_the_login_path() {
        let bin = scratch_dir("agents-bin");
        write_script("exit 0", &bin.path().join("codex")).unwrap();
        write_script("exit 0", &bin.path().join("agy")).unwrap();
        std::fs::create_dir(bin.path().join("claude")).unwrap();

        let found = host_agents(&environment(&bin.path().display().to_string()));

        assert_eq!(found.installed, ["codex", "antigravity"]);
        assert!(found.is_installed("codex"));
        assert!(!found.is_installed("claude"));
        assert_eq!(found.shell, PathBuf::from("/bin/zsh"));
    }

    #[test]
    fn no_path_finds_nothing_and_an_unknown_id_is_never_found() {
        let none = LoginEnvironment {
            variables: HashMap::new(),
            ..environment("")
        };
        assert!(host_agents(&none).installed.is_empty());
        assert_eq!(executable_of("nonesuch", &environment("/bin")), None);
    }
}
