//! What the app asks a host's ssh to run. Each goes through `sh -c` where it needs a shell, as the
//! user's own may be fish or csh.

use std::path::Path;

use super::build_shelf::{HostSystem, is_build_id};
use crate::host_daemon::{SERVE_COMMAND, STDIO_FLAG};
use crate::state_paths::HELPER_NAME;

/// Where builds sit on a host, from its user's home, where ssh starts a command.
pub(crate) const INSTALL_FOLDER: &str = ".multishell-server";
/// Printed first, so a startup file that prints on a host never reads as an answer.
const PROBE_MARKER: &str = "--multishell-probe--";

/// No prompt (a password asked with no terminal would hang), and a dead
/// connection noticed in under a minute.
const SSH_OPTIONS: [&str; 9] = [
    "-T",
    "-o",
    "BatchMode=yes",
    "-o",
    "ConnectTimeout=10",
    "-o",
    "ServerAliveInterval=15",
    "-o",
    "ServerAliveCountMax=3",
];

/// A build shrinks to under half; a terminal's small messages would gain nothing.
const COPY_OPTIONS: [&str; 2] = ["-o", "Compression=yes"];

/// ssh's arguments to run `command` on `destination`.
pub(super) fn ssh_arguments(destination: &str, command: &str) -> Vec<String> {
    arguments_with(&[], destination, command)
}

/// ssh's arguments to copy a build of `length` bytes to `destination`.
pub(super) fn install_arguments(destination: &str, id: &str, length: u64) -> Vec<String> {
    arguments_with(&COPY_OPTIONS, destination, &install_command(id, length))
}

/// `--` keeps a destination from reading as an option.
fn arguments_with(options: &[&str], destination: &str, command: &str) -> Vec<String> {
    SSH_OPTIONS
        .iter()
        .chain(options)
        .map(|option| (*option).to_owned())
        .chain(["--".to_owned(), destination.to_owned(), command.to_owned()])
        .collect()
}

/// The host's system, then every build installed there.
pub(super) fn probe_command() -> String {
    format!(
        "sh -c 'echo {PROBE_MARKER}; uname -s; uname -m; \
         ls -1d {INSTALL_FOLDER}/*/{HELPER_NAME} 2>/dev/null; true'"
    )
}

/// What the probe found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Probe {
    pub(super) system: HostSystem,
    pub(super) installed: Vec<String>,
}

pub(super) fn parse_probe(output: &[u8]) -> Option<Probe> {
    let text = String::from_utf8_lossy(output);
    let mut lines = text
        .lines()
        .skip_while(|line| line.trim() != PROBE_MARKER)
        .skip(1);
    let (kernel, machine) = (lines.next()?, lines.next()?);
    let installed = lines
        .filter_map(|line| {
            let id = line
                .strip_prefix(INSTALL_FOLDER)?
                .strip_prefix('/')?
                .strip_suffix(HELPER_NAME)?
                .strip_suffix('/')?;
            is_build_id(id).then(|| id.to_owned())
        })
        .collect();
    Some(Probe {
        system: HostSystem::from_uname(kernel, machine),
        installed,
    })
}

/// Renamed in only once all `length` bytes came, as `cat` ends quietly on a cut connection. `$$`,
/// the shell's pid, keeps two aliases of one host off one partial file.
fn install_command(id: &str, length: u64) -> String {
    let folder = format!("{INSTALL_FOLDER}/{id}");
    let partial = format!("{folder}/{HELPER_NAME}.partial.$$");
    format!(
        "sh -c 'umask 077 && mkdir -p {folder} && trap \"rm -f {partial}\" EXIT \
         && cat > {partial} && test $(wc -c < {partial}) -eq {length} \
         && chmod 700 {partial} && mv -f {partial} {folder}/{HELPER_NAME}'"
    )
}

pub(super) fn relay_command(id: &str) -> String {
    format!("{INSTALL_FOLDER}/{id}/{HELPER_NAME} {SERVE_COMMAND} --{STDIO_FLAG}")
}

/// Whether this helper is one an app copied to a host, not one an app there runs.
pub(crate) fn is_copied_build(helper: &Path) -> bool {
    let install_folder = helper.parent().and_then(Path::parent);
    install_folder.is_some_and(|folder| folder.ends_with(INSTALL_FOLDER))
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::Duration;

    use multishell_test_support::scratch::scratch_dir;
    use multishell_test_support::wait::poll_until;

    use super::*;

    #[test]
    fn the_probe_skips_what_a_startup_file_printed_and_keeps_only_whole_builds() {
        let output = format!(
            "Welcome to the box\n{PROBE_MARKER}\nLinux\naarch64\n\
             {INSTALL_FOLDER}/0123456789abcdef/multishell\n\
             {INSTALL_FOLDER}/not-a-build/multishell\n"
        );

        let probe = parse_probe(output.as_bytes()).unwrap();

        assert_eq!(probe.system.to_string(), "linux-aarch64");
        assert_eq!(probe.installed, ["0123456789abcdef"]);
    }

    #[test]
    fn a_probe_with_no_marker_or_no_system_is_no_answer() {
        assert_eq!(parse_probe(b"Linux\naarch64\n"), None);
        assert_eq!(
            parse_probe(format!("{PROBE_MARKER}\nLinux\n").as_bytes()),
            None
        );
    }

    #[test]
    fn ssh_is_told_never_to_prompt_and_the_destination_comes_after_the_options() {
        let arguments = ssh_arguments("build-box", "true");
        assert!(arguments.contains(&"BatchMode=yes".to_owned()));
        assert_eq!(
            arguments[arguments.len() - 3..],
            ["--", "build-box", "true"]
        );
    }

    #[test]
    fn only_the_copy_of_a_build_is_compressed() {
        let is_compressed = |command: &str| {
            let arguments = ssh_arguments("build-box", command);
            arguments.contains(&"Compression=yes".to_owned())
        };

        assert!(!is_compressed(&probe_command()));
        assert!(!is_compressed(&relay_command("0123456789abcdef")));
        let copy = install_arguments("build-box", "0123456789abcdef", 1);
        assert!(copy.contains(&"Compression=yes".to_owned()));
        assert!(copy.contains(&"BatchMode=yes".to_owned()));
        assert_eq!(
            copy[copy.len() - 3..],
            ["--", "build-box", &install_command("0123456789abcdef", 1)]
        );
    }

    #[test]
    fn every_command_names_the_build_by_its_folder_under_the_home() {
        assert_eq!(
            relay_command("0123456789abcdef"),
            ".multishell-server/0123456789abcdef/multishell daemon --stdio"
        );
        let install = install_command("0123456789abcdef", 1);
        assert!(
            install.starts_with("sh -c 'umask 077 && mkdir -p .multishell-server/0123456789abcdef")
        );
        assert!(
            install
                .ends_with("multishell.partial.$$ .multishell-server/0123456789abcdef/multishell'")
        );
    }

    fn run_install(bytes: &[u8], length: u64) -> (tempfile::TempDir, std::process::ExitStatus) {
        use std::io::Write;
        let home = scratch_dir("ssh-commands");
        let mut install = std::process::Command::new("/bin/sh")
            .arg("-c")
            .arg(install_command("0123456789abcdef", length))
            .current_dir(home.path())
            .env("HISTFILE", "")
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        install.stdin.take().unwrap().write_all(bytes).unwrap();
        let status = install.wait().unwrap();
        (home, status)
    }

    fn start_install(home: &Path, length: u64) -> std::process::Child {
        std::process::Command::new("/bin/sh")
            .arg("-c")
            .arg(install_command("0123456789abcdef", length))
            .current_dir(home)
            .env("HISTFILE", "")
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap()
    }

    fn partial_copies(home: &Path) -> usize {
        let folder = home.join(INSTALL_FOLDER).join("0123456789abcdef");
        std::fs::read_dir(folder).map_or(0, |entries| {
            entries
                .flatten()
                .filter(|entry| entry.file_name().to_string_lossy().contains("partial"))
                .count()
        })
    }

    #[test]
    fn two_copies_of_one_build_at_once_both_land_whole() {
        use std::io::Write;
        let home = scratch_dir("ssh-commands");
        let bytes = b"fifteen bytes..";
        let mut slow = start_install(home.path(), 15);
        let mut slow_input = slow.stdin.take().unwrap();
        slow_input.write_all(&bytes[..5]).unwrap();
        slow_input.flush().unwrap();
        let is_under_way = || partial_copies(home.path()) > 0;
        assert!(poll_until(Duration::from_secs(10), is_under_way));

        let mut fast = start_install(home.path(), 15);
        fast.stdin.take().unwrap().write_all(bytes).unwrap();
        let fast_status = fast.wait().unwrap();
        slow_input.write_all(&bytes[5..]).unwrap();
        drop(slow_input);
        let slow_status = slow.wait().unwrap();

        let installed = home
            .path()
            .join(INSTALL_FOLDER)
            .join("0123456789abcdef")
            .join(HELPER_NAME);
        assert!(fast_status.success() && slow_status.success());
        assert_eq!(std::fs::read(installed).unwrap(), bytes);
        assert_eq!(partial_copies(home.path()), 0);
    }

    #[test]
    fn a_copy_cut_short_fails_and_is_never_named_as_the_build() {
        let (home, status) = run_install(b"fifteen bytes..", 20);

        let installed = home
            .path()
            .join(INSTALL_FOLDER)
            .join("0123456789abcdef")
            .join(HELPER_NAME);
        assert!(!status.success());
        assert!(!installed.exists());
    }

    #[test]
    fn a_whole_copy_is_named_as_the_build() {
        let (home, status) = run_install(b"fifteen bytes..", 15);

        let installed = home
            .path()
            .join(INSTALL_FOLDER)
            .join("0123456789abcdef")
            .join(HELPER_NAME);
        assert!(status.success());
        assert_eq!(std::fs::read(installed).unwrap(), b"fifteen bytes..");
    }
}
