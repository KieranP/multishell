//! How a session's shell is started so its integration reaches that session
//! only: zsh rides `ZDOTDIR`, bash `--init-file`, fish `-C`.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use super::IntegrationFiles;
use super::quoting::any_shell_quoted;
use super::scripts::USER_ZDOTDIR_VARIABLE;

/// A shell's program, its name, arguments and the variables it adds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ShellStart {
    pub(crate) program: PathBuf,
    pub(crate) argument_zero: OsString,
    pub(crate) arguments: Vec<String>,
    pub(crate) environment: Vec<(String, String)>,
}

/// Every shell starts as a login shell, as a terminal's does. bash reads no
/// `--init-file` as one, so it runs plain and the file reads the login chain.
pub(crate) fn shell_start(
    shell: &Path,
    files: Option<&IntegrationFiles>,
    inherited_zdotdir: Option<&OsStr>,
) -> ShellStart {
    let mut start = ShellStart {
        program: shell.to_owned(),
        argument_zero: login_argument_zero(shell),
        arguments: Vec::new(),
        environment: Vec::new(),
    };
    let Some(files) = files else {
        return start;
    };
    match executable_name(shell) {
        "zsh" => {
            start.environment.push((
                "ZDOTDIR".to_owned(),
                files.zsh_directory().display().to_string(),
            ));
            if let Some(user) = inherited_zdotdir.filter(|it| !it.is_empty()) {
                start.environment.push((
                    USER_ZDOTDIR_VARIABLE.to_owned(),
                    user.to_string_lossy().into_owned(),
                ));
            }
        }
        "bash" => {
            start.argument_zero = shell.as_os_str().to_owned();
            start.arguments = vec![
                "--init-file".to_owned(),
                files.bash_init().display().to_string(),
                "-i".to_owned(),
            ];
        }
        "fish" => {
            let path = files.fish_init().display().to_string();
            start.arguments = vec![
                "-C".to_owned(),
                format!("source {}", any_shell_quoted(&path)),
            ];
        }
        _ => {}
    }
    start
}

/// A leading dash on the program's name is how every Unix shell is told it is
/// a login shell, as `login` and `exec -l` start one.
fn login_argument_zero(shell: &Path) -> OsString {
    let mut argument = OsString::from("-");
    argument.push(shell.file_name().unwrap_or(shell.as_os_str()));
    argument
}

fn executable_name(shell: &Path) -> &str {
    shell
        .file_name()
        .and_then(OsStr::to_str)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files() -> IntegrationFiles {
        IntegrationFiles::write("/x/multishell").unwrap()
    }

    #[test]
    fn a_login_shell_is_named_with_a_leading_dash() {
        assert_eq!(login_argument_zero(Path::new("/bin/zsh")), "-zsh");
        assert_eq!(
            login_argument_zero(Path::new("/opt/homebrew/bin/fish")),
            "-fish"
        );
    }

    #[test]
    fn zsh_is_pointed_at_our_startup_files_and_told_where_the_users_were() {
        let files = files();
        let start = shell_start(
            Path::new("/bin/zsh"),
            Some(&files),
            Some(OsStr::new("/u/z")),
        );
        assert_eq!(start.argument_zero, "-zsh");
        assert!(start.arguments.is_empty());
        assert_eq!(
            start.environment,
            [
                (
                    "ZDOTDIR".to_owned(),
                    files.zsh_directory().display().to_string()
                ),
                ("MULTISHELL_USER_ZDOTDIR".to_owned(), "/u/z".to_owned()),
            ]
        );
        let unset = shell_start(Path::new("/bin/zsh"), Some(&files), Some(OsStr::new("")));
        assert_eq!(unset.environment.len(), 1, "an empty ZDOTDIR is no user's");
    }

    #[test]
    fn bash_reads_our_init_file_as_an_interactive_shell_that_is_not_a_login_one() {
        let files = files();
        let start = shell_start(Path::new("/bin/bash"), Some(&files), None);
        assert_eq!(start.argument_zero, "/bin/bash");
        assert_eq!(
            start.arguments,
            [
                "--init-file".to_owned(),
                files.bash_init().display().to_string(),
                "-i".to_owned()
            ]
        );
        assert!(start.environment.is_empty());
    }

    #[test]
    fn a_login_fish_sources_our_file_once_its_own_config_has() {
        let files = files();
        let start = shell_start(Path::new("/usr/bin/fish"), Some(&files), None);
        assert_eq!(start.argument_zero, "-fish");
        assert_eq!(start.arguments[0], "-C");
        assert_eq!(
            start.arguments[1],
            format!(
                "source {}",
                any_shell_quoted(&files.fish_init().display().to_string())
            )
        );
    }

    #[test]
    fn another_shell_or_no_integration_starts_a_plain_login_shell() {
        let files = files();
        for start in [
            shell_start(Path::new("/bin/tcsh"), Some(&files), Some(OsStr::new("/u"))),
            shell_start(Path::new("/bin/zsh"), None, Some(OsStr::new("/u"))),
            shell_start(Path::new("/bin/bash"), None, None),
        ] {
            assert!(start.argument_zero.to_string_lossy().starts_with('-'));
            assert!(start.arguments.is_empty());
            assert!(start.environment.is_empty());
        }
    }
}
