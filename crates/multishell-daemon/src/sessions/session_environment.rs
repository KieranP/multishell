//! The variables a session's program is given over the daemon's own.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use multishell_core::integrations::pane_variables;

#[cfg(target_os = "macos")]
use super::system_language;
use super::terminal_identity::{TERM_PROGRAM, TERM_PROGRAM_VERSION};
use crate::control::wire_uuid;
use crate::protocol::SessionLaunch;
use crate::shell_integration::IntegrationFiles;

/// What every host can look up, for a session without our terminfo.
const PLAIN_TERM: &str = "xterm-256color";

/// What the daemon has for a session's program to reach it by.
#[derive(Clone, Copy, Default)]
pub(super) struct SessionAccess<'a> {
    pub(super) socket: Option<&'a Path>,
    pub(super) integration: Option<&'a IntegrationFiles>,
    pub(super) helper_folder: Option<&'a Path>,
}

/// The last word on a name stands. `of_shell` is what the shell's start adds and `directory` the
/// folder it starts in, where that is the one asked for.
pub(super) fn session_environment(
    launch: &SessionLaunch,
    access: SessionAccess<'_>,
    of_shell: &[(String, OsString)],
    directory: Option<&Path>,
) -> Vec<(String, OsString)> {
    let mut environment: Vec<(String, OsString)> = Vec::new();
    let mut set = |name: &str, value: &OsStr| environment.push((name.to_owned(), value.to_owned()));
    set("TERM", OsStr::new(PLAIN_TERM));
    set("COLORTERM", OsStr::new("truecolor"));
    set("TERM_PROGRAM", OsStr::new(TERM_PROGRAM));
    set("TERM_PROGRAM_VERSION", OsStr::new(TERM_PROGRAM_VERSION));
    let pane = wire_uuid::text(launch.pane);
    set(pane_variables::PANE_ID, OsStr::new(&pane));
    let app_pid = std::process::id().to_string();
    set(pane_variables::APP_PID, OsStr::new(&app_pid));
    if let Some(socket) = access.socket {
        set(pane_variables::SOCKET, socket.as_os_str());
    }
    for (name, value) in access
        .integration
        .iter()
        .flat_map(|it| it.terminal_environment())
    {
        set(name, &value);
    }
    for (name, value) in &launch.environment {
        set(name, OsStr::new(value));
    }
    if let Some(folder) = access.helper_folder {
        let inherited = variable("PATH", &launch.environment);
        set("PATH", &search_path(folder, inherited.as_deref()));
        set(pane_variables::LEADING_PATH, folder.as_os_str());
    }
    #[cfg(target_os = "macos")]
    if variable("LANG", &launch.environment).is_none_or(|language| language.is_empty()) {
        set("LANG", OsStr::new(&system_language::locale_name()));
    }
    // After the client's, so a ZDOTDIR it set is handed on, not used.
    for (name, value) in of_shell {
        set(name, value);
    }
    if let Some(directory) = directory {
        // A shell not told the name it was started by takes a link's target for it.
        set("PWD", directory.as_os_str());
    }
    environment
}

/// As the client gave it to the session, else as the daemon has it.
pub(super) fn variable(name: &str, given: &[(String, impl AsRef<OsStr>)]) -> Option<OsString> {
    let given = given.iter().rev().find(|(key, _)| key == name);
    given
        .map(|(_, value)| value.as_ref().to_owned())
        .or_else(|| std::env::var_os(name))
}

/// The helper's folder leads, so another build's on the PATH never answers.
fn search_path(helper_folder: &Path, inherited: Option<&OsStr>) -> OsString {
    let folder = helper_folder.as_os_str();
    let others = inherited
        .unwrap_or_default()
        .as_bytes()
        .split(|byte| *byte == b':')
        .filter(|entry| !entry.is_empty() && *entry != folder.as_bytes());
    let mut path = folder.to_owned();
    for entry in others {
        path.push(":");
        path.push(OsStr::from_bytes(entry));
    }
    path
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::test_support::launch_in;

    #[test]
    fn the_helpers_folder_leads_the_path_once_ahead_of_another_builds() {
        let inherited = OsStr::new("/usr/bin:/installed/bin:/build/bin::/bin");
        assert_eq!(
            search_path(Path::new("/build/bin"), Some(inherited)),
            "/build/bin:/usr/bin:/installed/bin:/bin"
        );
        assert_eq!(search_path(Path::new("/build/bin"), None), "/build/bin");
    }

    #[test]
    fn paths_that_are_not_text_reach_the_program_byte_for_byte() {
        let odd = |name: &[u8]| PathBuf::from(OsStr::from_bytes(name));
        let (socket, folder, directory) = (odd(b"/s\xff"), odd(b"/h\xfe"), odd(b"/d\xfd"));
        let launch = SessionLaunch {
            environment: vec![("PATH".to_owned(), "/bin".to_owned())],
            ..launch_in(&directory)
        };
        let access = SessionAccess {
            socket: Some(&socket),
            integration: None,
            helper_folder: Some(&folder),
        };

        let environment = session_environment(&launch, access, &[], Some(&directory));

        let given = |name| variable(name, &environment).unwrap();
        assert_eq!(given(pane_variables::SOCKET), socket);
        assert_eq!(given("PWD"), directory);
        assert_eq!(given("PATH").as_bytes(), b"/h\xfe:/bin");
    }
}
