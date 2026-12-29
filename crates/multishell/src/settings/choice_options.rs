//! What the pop-ups list, each option with the value it stands for.

use std::path::Path;

use multishell_core::integrations::agents::{AGENTS, CUSTOM_ID};
use multishell_core::integrations::shells::{CUSTOM_SHELL_ID, LOGIN_SHELL_ID};
use multishell_daemon::{HostAgents, HostShells};

use crate::words::t;

/// What is installed of `catalogue`'s ids and names, in its order, and the chosen one where it is
/// not, labelled by `missing_label`; one the catalogue does not know comes last.
pub(super) fn installed_or_chosen_options(
    catalogue: impl Iterator<Item = (&'static str, &'static str)>,
    chosen: Option<&str>,
    is_installed: impl Fn(&str) -> bool,
    missing_label: impl Fn(&str) -> String,
) -> Vec<(String, Option<String>)> {
    let mut options = Vec::new();
    let mut unknown = chosen;
    for (id, name) in catalogue {
        let is_chosen = chosen == Some(id);
        unknown = unknown.filter(|_| !is_chosen);
        let label = match is_installed(id) {
            true => name.to_owned(),
            false if is_chosen => missing_label(name),
            false => continue,
        };
        options.push((label, Some(id.to_owned())));
    }
    options.extend(unknown.map(|id| (missing_label(id), Some(id.to_owned()))));
    options
}

/// The agent's own choice, what it offers, then a saved one it no longer does, each as written.
pub(super) fn offered_or_saved_options<'a>(
    agents_own: String,
    offered: impl Iterator<Item = &'a str>,
    saved: Option<&'a str>,
) -> Vec<(String, Option<String>)> {
    let mut options = vec![(agents_own, None)];
    let mut unlisted = saved;
    for it in offered {
        unlisted = unlisted.filter(|saved| *saved != it);
        options.push((it.to_owned(), Some(it.to_owned())));
    }
    options.extend(unlisted.map(|it| (it.to_owned(), Some(it.to_owned()))));
    options
}

/// The Default shell pop-up: the login shell, each found, a saved path no
/// longer found, then a custom path. `None` until the host has answered.
pub(super) fn shell_options(
    chosen: Option<&str>,
    shells: Option<&HostShells>,
) -> Vec<(String, Option<String>)> {
    let login = login_shell(shells);
    let login = match shells.is_some_and(|it| !it.is_login_shell_installed) {
        true => t!("option-login-shell-not-installed", shell = login),
        false => t!("option-login-shell", shell = login),
    };
    let mut options = vec![(login, None)];
    let found = shells.map(|it| it.found.as_slice()).unwrap_or_default();
    for path in found {
        options.push((shell_label(path), Some(path.clone())));
    }
    if let Some(path) = chosen.filter(|it| {
        *it != CUSTOM_SHELL_ID && *it != LOGIN_SHELL_ID && !found.iter().any(|path| path == it)
    }) {
        let label = missing_option_label(&shell_label(path), shells.is_some());
        options.push((label, Some(path.to_owned())));
    }
    options.push((t!("option-custom-path"), Some(CUSTOM_SHELL_ID.to_owned())));
    options
}

/// This machine's stands in until the host has answered.
pub(super) fn login_shell(shells: Option<&HostShells>) -> String {
    let shell = shells.map_or_else(multishell_subprocess::login_shell::own_login_shell, |it| {
        it.login_shell.clone()
    });
    shell.display().to_string()
}

fn shell_label(path: &str) -> String {
    let name = Path::new(path)
        .file_name()
        .map(|it| it.to_string_lossy().into_owned())
        .unwrap_or_default();
    t!("option-shell-path", name = name, path = path)
}

/// The Preferred agent pop-up: none, the agents its host has and the chosen
/// one, then the custom command.
pub(super) fn agent_options(
    chosen: Option<&str>,
    agents: Option<&HostAgents>,
) -> Vec<(String, Option<String>)> {
    let mut options = vec![(t!("option-none"), None)];
    options.extend(catalogue_agent_options(
        chosen.filter(|it| *it != CUSTOM_ID),
        agents,
    ));
    options.push((t!("option-custom-command-item"), Some(CUSTOM_ID.to_owned())));
    options
}

/// `agents` is `None` until the host has answered.
pub(super) fn catalogue_agent_options(
    chosen: Option<&str>,
    agents: Option<&HostAgents>,
) -> Vec<(String, Option<String>)> {
    installed_or_chosen_options(
        AGENTS.iter().map(|it| (it.id, it.name)),
        chosen,
        |id| agents.is_some_and(|it| it.is_installed(id)),
        |name| missing_option_label(name, agents.is_some()),
    )
}

/// A saved choice not found, called missing only once what is installed is known.
pub(super) fn missing_option_label(name: &str, has_answered: bool) -> String {
    match has_answered {
        true => t!("option-not-installed", name = name),
        false => name.to_owned(),
    }
}

pub(super) fn title_of<'a, T: PartialEq + 'a>(
    options: impl IntoIterator<Item = &'a (String, T)>,
    chosen: &T,
) -> String {
    options
        .into_iter()
        .find(|(_, value)| value == chosen)
        .map(|(label, _)| label.clone())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zsh_only(is_login_shell_installed: bool) -> HostShells {
        HostShells {
            login_shell: "/opt/bin/fish".into(),
            is_login_shell_installed,
            found: vec!["/bin/zsh".to_owned()],
        }
    }

    #[test]
    fn a_saved_shell_no_longer_found_stays_listed_as_not_installed() {
        let options = shell_options(Some("/usr/bin/gone"), Some(&zsh_only(true)));
        let ids: Vec<Option<&str>> = options.iter().map(|(_, id)| id.as_deref()).collect();
        assert_eq!(
            ids,
            [
                None,
                Some("/bin/zsh"),
                Some("/usr/bin/gone"),
                Some(CUSTOM_SHELL_ID)
            ]
        );
        assert_eq!(
            options[2].0,
            t!("option-not-installed", name = shell_label("/usr/bin/gone"))
        );
    }

    #[test]
    fn a_saved_shell_is_not_called_missing_before_the_host_has_answered() {
        let options = shell_options(Some("/usr/bin/fish"), None);
        assert_eq!(options[1].0, shell_label("/usr/bin/fish"));
    }

    #[test]
    fn the_login_shell_is_the_hosts_and_said_to_be_missing_where_it_is_gone() {
        assert_eq!(
            shell_options(None, Some(&zsh_only(true)))[0].0,
            t!("option-login-shell", shell = "/opt/bin/fish")
        );
        assert_eq!(
            shell_options(None, Some(&zsh_only(false)))[0].0,
            t!("option-login-shell-not-installed", shell = "/opt/bin/fish")
        );
    }

    fn labels(options: &[(String, Option<String>)]) -> Vec<&str> {
        options.iter().map(|(label, _)| label.as_str()).collect()
    }

    #[test]
    fn a_chosen_agent_is_not_called_missing_before_the_host_has_answered() {
        let custom = t!("option-custom-command-item");
        assert_eq!(
            labels(&agent_options(Some("codex"), None)),
            ["None", "Codex", &custom]
        );
        assert_eq!(
            labels(&agent_options(Some("codex"), Some(&HostAgents::default()))),
            ["None", "Codex (not installed)", &custom]
        );
    }

    #[test]
    fn the_agent_list_keeps_a_saved_agent_this_build_does_not_know() {
        let none_installed = HostAgents::default();
        let options = agent_options(Some("future-agent"), Some(&none_installed));
        assert_eq!(options[1].0, "future-agent (not installed)");
        assert_eq!(options[1].1.as_deref(), Some("future-agent"));
    }

    #[test]
    fn a_chosen_custom_command_is_listed_once() {
        let options = agent_options(Some(CUSTOM_ID), Some(&HostAgents::default()));
        assert_eq!(options.len(), 2);
    }
}
