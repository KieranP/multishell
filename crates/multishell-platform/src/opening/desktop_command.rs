//! A program that hands a file to another application, which is given that
//! program's environment.

use std::process::Command;

use multishell_subprocess::inherited_variables::inherited_shell_state;

/// Without what the shell or pane that launched this process kept;
/// docs/design/terminals/sessions.md says why.
pub(super) fn desktop_command(program: &str) -> Command {
    let mut command = Command::new(program);
    for name in inherited_shell_state() {
        command.env_remove(name);
    }
    command
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;
    use std::path::Path;

    use multishell_test_support::rerun::{is_rerun, rerun_holding};

    use crate::opening::applications::open_in_application_command;
    use crate::opening::desktop_entry::desktop_entry_command;
    use crate::opening::text_editor::open_as_text_command;

    #[test]
    fn an_application_opened_is_not_given_the_launching_panes_variables() {
        let test = "opening::desktop_command::tests::\
                    an_application_opened_is_not_given_the_launching_panes_variables";
        let given = [("MULTISHELL_PANE_ID", "a1"), ("MULTISHELL_SOCKET", "/s")];
        if !is_rerun() {
            return rerun_holding(&given, test);
        }
        let target = Path::new("/a.txt");

        for command in [
            open_in_application_command("dev.zed.Zed", target),
            open_as_text_command(target),
            desktop_entry_command("gedit.desktop", target),
        ] {
            for (name, _) in given {
                let is_removed = command.get_envs().any(|it| it == (OsStr::new(name), None));
                assert!(is_removed, "{name} is passed on by {command:?}");
            }
        }
    }
}
