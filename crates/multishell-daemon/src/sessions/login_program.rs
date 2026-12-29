//! A Mac's pane starts its shell under `login`, as Terminal does, so the pane is
//! listed by `who` and greeted. See docs/design/terminals/sessions.md.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use multishell_core::integrations::shells::any_shell_quoted_line;
use multishell_subprocess::process_table::child_processes;
use rustix::process::{Pid, getpgid};

use crate::shell_integration::ShellStart;

const LOGIN: &str = "/usr/bin/login";
/// It takes the name a program is started by, which `login` cannot be given.
const BASH: &str = "/bin/bash";
const SILENCING_FILE: &str = ".hushlogin";

struct Account {
    name: String,
    home: PathBuf,
}

/// `start` under `login`. `None` where `home` is not the account's own, as
/// `login` would set it to that, and on Linux, whose `login` only root may run.
pub(super) fn under_login(start: &ShellStart, home: Option<&OsStr>) -> Option<ShellStart> {
    let account = own_account()?;
    (home? == account.home).then(|| start_as(start, &account))
}

#[cfg(target_os = "macos")]
fn own_account() -> Option<Account> {
    let user = nix::unistd::User::from_uid(nix::unistd::getuid()).ok()??;
    Some(Account {
        name: user.name,
        home: user.dir,
    })
}

#[cfg(target_os = "linux")]
fn own_account() -> Option<Account> {
    None
}

/// `-f` asks for no password, `-l` stays in the folder and `-p` keeps the environment.
fn start_as(start: &ShellStart, account: &Account) -> ShellStart {
    let is_silenced = account.home.join(SILENCING_FILE).exists();
    let flags = is_silenced.then_some("-q").into_iter().chain(["-flp"]);
    let line = replacing_line(start);
    let program = [BASH, "--noprofile", "--norc", "-c", &line];
    ShellStart {
        program: Path::new(LOGIN).to_owned(),
        argument_zero: LOGIN.into(),
        arguments: flags
            .chain([account.name.as_str()])
            .chain(program)
            .map(str::to_owned)
            .collect(),
        environment: start.environment.clone(),
    }
}

/// The line that has bash become `start`'s program.
fn replacing_line(start: &ShellStart) -> String {
    let argument_zero = start.argument_zero.to_string_lossy();
    let program = start.program.to_string_lossy();
    let arguments = start.arguments.iter().map(String::as_str);
    let words = ["exec", "-a", &argument_zero, &program];
    any_shell_quoted_line(words.into_iter().chain(arguments))
}

/// The group the program under `login` leads, `login`'s own until it leads one.
pub(super) fn program_group(login: i32) -> i32 {
    let group_of = |pid: &i32| getpgid(Pid::from_raw(*pid)).ok();
    child_processes(login)
        .iter()
        .find_map(group_of)
        .map_or(login, |group| group.as_raw_nonzero().get())
}

#[cfg(test)]
mod tests {
    use std::process::Command;
    use std::time::Duration;

    use multishell_test_support::scratch::scratch_dir;
    use multishell_test_support::wait::poll_until;

    use super::*;

    fn start(arguments: &[&str]) -> ShellStart {
        ShellStart {
            program: "/bin/sh".into(),
            argument_zero: "-sh".into(),
            arguments: arguments.iter().map(|it| (*it).to_owned()).collect(),
            environment: vec![("ZDOTDIR".to_owned(), "/files".into())],
        }
    }

    fn account(home: &Path) -> Account {
        Account {
            name: "someone".to_owned(),
            home: home.to_owned(),
        }
    }

    #[test]
    fn the_shell_keeps_its_name_arguments_and_environment_under_login() {
        let home = scratch_dir("login-program");
        let script = "printf '%s|' \"$0\" \"$@\"";

        let started = start_as(
            &start(&["-c", script, "-sh", "it's\n!2 $x"]),
            &account(home.path()),
        );

        assert_eq!(started.program, Path::new("/usr/bin/login"));
        assert_eq!(started.arguments[..2], ["-flp", "someone"]);
        assert_eq!(started.environment, start(&[]).environment);
        let (program, arguments) = started.arguments[2..].split_first().unwrap();
        let output = Command::new(program).args(arguments).output().unwrap();
        assert_eq!(
            String::from_utf8(output.stdout).unwrap(),
            "-sh|it's\n!2 $x|"
        );
    }

    #[test]
    fn a_hushlogin_file_in_the_home_silences_the_greeting() {
        let home = scratch_dir("login-program");
        std::fs::write(home.path().join(".hushlogin"), "").unwrap();

        let started = start_as(&start(&[]), &account(home.path()));

        assert_eq!(started.arguments[..3], ["-q", "-flp", "someone"]);
    }

    #[test]
    fn a_home_that_is_not_the_accounts_is_kept_by_starting_without_login() {
        let home = scratch_dir("login-program");

        assert_eq!(
            under_login(&start(&[]), Some(home.path().as_os_str())),
            None
        );
        assert_eq!(under_login(&start(&[]), None), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_home_that_is_the_accounts_starts_the_shell_under_login() {
        let account = own_account().unwrap();

        let started = under_login(&start(&[]), Some(account.home.as_os_str())).unwrap();

        assert_eq!(started.program, Path::new("/usr/bin/login"));
        assert!(started.arguments.contains(&account.name));
    }

    #[test]
    fn a_shell_leading_a_group_of_its_own_is_the_one_signalled() {
        let mut parent = Command::new("/bin/bash")
            .args(["--noprofile", "--norc", "-c", "set -m; sleep 30 & wait"])
            .spawn()
            .unwrap();
        let login = parent.id() as i32;

        let leads_its_own = poll_until(Duration::from_secs(8), || program_group(login) != login);
        let group = program_group(login);
        multishell_subprocess::process_group::kill_group(group);
        let _ended = parent.wait().unwrap();

        assert!(leads_its_own);
        assert_eq!(program_group(login), login);
    }
}
