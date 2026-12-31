//! How a chosen shell is stored and resolved. The stored value is its path;
//! the login shell has none, being whatever `$SHELL` says on that machine.

use crate::shared::choice::effective_id;
use crate::trimming::trimmed_or_none;

/// A project override meaning "the login shell here" while the global names
/// another. A global of `None` means the same.
pub const LOGIN_SHELL_ID: &str = "login";
/// The path the user typed in settings. A project override of this id means
/// that same path.
pub const CUSTOM_SHELL_ID: &str = "custom";

/// Shells worth looking for on the login shell's PATH beyond `/etc/shells`,
/// which Homebrew installs do not always register.
pub const EXTRA_SHELL_NAMES_TO_SEARCH: [&str; 4] = ["zsh", "bash", "fish", "nu"];

/// The path in force for a project, or `None` for `$SHELL`. The custom id
/// resolves to `custom_path`, and a blank one is `$SHELL` too.
pub(crate) fn effective_shell_path(
    global: Option<&str>,
    project_override: Option<&str>,
    custom_path: &str,
) -> Option<String> {
    let chosen = effective_id(global, project_override, LOGIN_SHELL_ID)?;
    if chosen == CUSTOM_SHELL_ID {
        return trimmed_custom_path(custom_path).map(str::to_owned);
    }
    Some(chosen.to_owned())
}

/// The typed custom path as a tab runs it, `None` where it is blank. The caption under the
/// field reads it too, so both agree on what was typed.
pub fn trimmed_custom_path(custom_path: &str) -> Option<&str> {
    trimmed_or_none(custom_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_project_override_wins_and_login_means_the_login_shell() {
        let path = |global, project| effective_shell_path(global, project, "");
        assert_eq!(path(None, None), None);
        assert_eq!(path(Some("/bin/bash"), None).as_deref(), Some("/bin/bash"));
        assert_eq!(
            path(Some("/bin/bash"), Some("/opt/homebrew/bin/fish")).as_deref(),
            Some("/opt/homebrew/bin/fish")
        );
        assert_eq!(path(Some("/bin/bash"), Some(LOGIN_SHELL_ID)), None);
        assert_eq!(path(Some(""), None), None);
    }

    #[test]
    fn the_custom_id_resolves_to_the_typed_path_or_to_the_login_shell_when_blank() {
        let custom = Some(CUSTOM_SHELL_ID);
        assert_eq!(
            effective_shell_path(custom, None, " /opt/nu ").as_deref(),
            Some("/opt/nu")
        );
        assert_eq!(effective_shell_path(custom, None, "  "), None);
        assert_eq!(effective_shell_path(custom, None, ""), None);
        assert_eq!(
            effective_shell_path(Some("/bin/bash"), custom, "/opt/nu").as_deref(),
            Some("/opt/nu")
        );
        assert_eq!(
            effective_shell_path(custom, Some("/bin/bash"), "/opt/nu").as_deref(),
            Some("/bin/bash")
        );
    }
}
