//! Which shells the settings may name, wherever they are set from.

use std::path::Path;

use multishell_core::integrations::shells::{CUSTOM_SHELL_ID, LOGIN_SHELL_ID};
use multishell_subprocess::executable::is_runnable_file;

/// The login shell, the custom path, or a program by its full path. One on
/// another host cannot be looked at from here, so any path there will do.
pub(crate) fn is_shell_choice(id: &str, is_remote: bool) -> bool {
    [LOGIN_SHELL_ID, CUSTOM_SHELL_ID].contains(&id)
        || (id.starts_with('/') && (is_remote || is_runnable_file(Path::new(id))))
}

#[cfg(test)]
mod tests {
    use std::fs::Permissions;
    use std::os::unix::fs::PermissionsExt;

    use multishell_test_support::scratch::{scratch_dir, write_script};

    use super::*;

    #[test]
    fn a_shell_this_account_may_not_run_is_a_choice_only_on_another_host() {
        let scratch = scratch_dir("shell-choice");
        let shell = write_script("exit 0", &scratch.path().join("fish")).unwrap();
        let id = shell.to_str().unwrap();
        assert!(is_shell_choice(id, false));

        const FOR_OTHERS_ALONE: u32 = 0o011;
        std::fs::set_permissions(&shell, Permissions::from_mode(FOR_OTHERS_ALONE)).unwrap();

        let is_root = std::fs::read(&shell).is_ok();
        assert_eq!(is_shell_choice(id, false), is_root);
        assert!(is_shell_choice(id, true));
    }
}
