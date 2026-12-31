//! `multishell` on the PATH: a link in `/usr/local/bin` to a build's own helper
//! link, made through the system's administrator prompt.

use std::fs;
use std::io;
use std::path::Path;
use std::process::Command;

use multishell_subprocess::program_exit::ProgramExit;

use crate::CommandFailure;

const TOOL_LINK: &str = "/usr/local/bin/multishell";

/// The helper Cargo builds beside the app; see multishell-cli's Cargo.toml.
pub const BUILT_HELPER_NAME: &str = "multishell-cli";
pub const HELPER_IN_BUNDLE: &str = "Contents/Helpers/multishell";

/// The exit status pkexec gives when the user dismisses its dialog.
const PKEXEC_DISMISSED: i32 = 126;
/// AppleScript's "User canceled." error number, in osascript's error output.
const APPLESCRIPT_CANCELLED: &str = "(-128)";
const APPLESCRIPT_ERROR: &str = "execution error: ";

#[derive(Clone, Debug, PartialEq, Eq)]
struct PrivilegedEnd {
    exit: ProgramExit,
    error_output: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToolInstall {
    Installed,
    /// The user turned the password prompt down; nothing to say.
    Cancelled,
    Failed(CommandFailure),
}

/// What is at `TOOL_LINK`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolLinkState {
    /// Nothing, or a link to a build since deleted, the two Install is offered over.
    Free,
    /// This build's tool or another's, which stays that build's.
    Installed,
    /// Something not of ours, such as a file of the user's own.
    Conflicting,
}

pub fn tool_link_state() -> ToolLinkState {
    state_of(Path::new(TOOL_LINK))
}

fn state_of(link: &Path) -> ToolLinkState {
    let is_there = match fs::read_link(link) {
        Ok(_) => link.exists(),
        Err(_) => fs::symlink_metadata(link).is_ok(),
    };
    if !is_there {
        return ToolLinkState::Free;
    }
    match runs_a_helper(link) {
        true => ToolLinkState::Installed,
        false => ToolLinkState::Conflicting,
    }
}

/// Whether `link` ends at some build's helper: one in a bundle, or as cargo names it, which a
/// Linux install keeps.
fn runs_a_helper(link: &Path) -> bool {
    link.canonicalize()
        .is_ok_and(|tool| tool.ends_with(HELPER_IN_BUNDLE) || tool.ends_with(BUILT_HELPER_NAME))
}

/// Links the tool to `helper_link`, which the daemon points at its helper as it starts, so the
/// tool survives the app moving. Blocks until the user answers the prompt.
pub fn install_linked_to(helper_link: &Path) -> ToolInstall {
    install(helper_link, Path::new(TOOL_LINK), run_privileged)
}

/// Links `link` to `target` through `run_privileged`, the seam tests fake.
fn install(
    target: &Path,
    link: &Path,
    run_privileged: impl FnOnce(&str) -> io::Result<PrivilegedEnd>,
) -> ToolInstall {
    match run_privileged(&install_command(target, link)) {
        Ok(end) if end.exit == ProgramExit::Code(0) => ToolInstall::Installed,
        Ok(end) if is_cancel(&end) => ToolInstall::Cancelled,
        Ok(end) => {
            let said = applescript_message(end.error_output.trim());
            ToolInstall::Failed(CommandFailure::of_ended(end.exit, said))
        }
        Err(error) => ToolInstall::Failed(error.into()),
    }
}

/// `-n` replaces a link to a folder rather than writing inside the folder as
/// root; macOS's `ln` takes it as GNU's does.
fn install_command(target: &Path, link: &Path) -> String {
    let folder = link.parent().unwrap_or(Path::new("/"));
    format!(
        "mkdir -p {} && ln -sfn {} {}",
        shell_quoted(folder),
        shell_quoted(target),
        shell_quoted(link)
    )
}

fn shell_quoted(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', r"'\''"))
}

fn is_cancel(end: &PrivilegedEnd) -> bool {
    end.exit == ProgramExit::Code(PKEXEC_DISMISSED)
        || end.error_output.contains(APPLESCRIPT_CANCELLED)
}

/// osascript wraps the shell's words as `0:73: execution error: <words> (1)`;
/// the alert gives the words alone.
fn applescript_message(said: &str) -> &str {
    let Some((_, message)) = said.split_once(APPLESCRIPT_ERROR) else {
        return said;
    };
    match message.rsplit_once(" (") {
        Some((words, number)) if is_error_number(number) => words,
        _ => message,
    }
}

fn is_error_number(text: &str) -> bool {
    text.strip_suffix(')')
        .is_some_and(|number| number.parse::<i32>().is_ok())
}

fn run_privileged(command: &str) -> io::Result<PrivilegedEnd> {
    let output = privileged_command(command).output()?;
    Ok(PrivilegedEnd {
        exit: output.status.into(),
        error_output: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

/// The command goes in as an argument, never as script text, so no path can
/// end the AppleScript literal; docs/design/smaller-decisions.md.
#[cfg(target_os = "macos")]
fn privileged_command(command: &str) -> Command {
    let mut osascript = Command::new("/usr/bin/osascript");
    osascript.args([
        "-e",
        "on run argv",
        "-e",
        "do shell script (item 1 of argv) with administrator privileges",
        "-e",
        "end run",
        command,
    ]);
    osascript
}

#[cfg(target_os = "linux")]
fn privileged_command(command: &str) -> Command {
    let mut pkexec = Command::new("pkexec");
    pkexec.args(["/bin/sh", "-c", command]);
    pkexec
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;
    use std::path::PathBuf;

    use multishell_test_support::scratch::scratch_dir;

    use super::*;

    fn run_unprivileged(command: &str) -> io::Result<PrivilegedEnd> {
        let output = Command::new("/bin/sh").args(["-c", command]).output()?;
        Ok(PrivilegedEnd {
            exit: output.status.into(),
            error_output: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }

    fn ended(code: i32, error_output: &str) -> io::Result<PrivilegedEnd> {
        Ok(PrivilegedEnd {
            exit: ProgramExit::Code(code),
            error_output: error_output.to_owned(),
        })
    }

    /// This build's and a debug build's helpers with their links, a Linux install, another
    /// account's state directory, and a folder on the PATH.
    struct Machine(tempfile::TempDir);

    const BUNDLED: &str = "Multishell.app/Contents/Helpers/multishell";
    const BUILT: &str = "target/debug/multishell-cli";
    const INSTALLED_ON_LINUX: &str = "libexec/multishell/multishell-cli";

    impl Machine {
        fn new() -> Machine {
            let machine = Machine(scratch_dir("command-line-tool"));
            for folder in ["path", "state/bin", "state/bin.debug", "other/bin"] {
                fs::create_dir_all(machine.at(folder)).unwrap();
            }
            for helper in [BUNDLED, BUILT, INSTALLED_ON_LINUX] {
                let helper = machine.at(helper);
                fs::create_dir_all(helper.parent().unwrap()).unwrap();
                fs::write(helper, "").unwrap();
            }
            for (helper, link) in [
                (BUNDLED, "state/bin/multishell"),
                (BUILT, "state/bin.debug/multishell"),
                (BUILT, "other/bin/multishell"),
            ] {
                symlink(machine.at(helper), machine.at(link)).unwrap();
            }
            machine
        }

        fn at(&self, path: &str) -> PathBuf {
            self.0.path().join(path)
        }

        fn state_with_tool_linked_to(&self, target: &str) -> ToolLinkState {
            symlink(self.at(target), self.at("path/multishell")).unwrap();
            self.state()
        }

        fn state(&self) -> ToolLinkState {
            state_of(&self.at("path/multishell"))
        }
    }

    #[test]
    fn the_tool_is_offered_over_nothing_or_a_dangling_link() {
        assert_eq!(Machine::new().state(), ToolLinkState::Free);
        let linked = Machine::new().state_with_tool_linked_to("state/bin.gone/multishell");
        assert_eq!(linked, ToolLinkState::Free);
    }

    #[test]
    fn a_link_to_any_builds_helper_is_the_tool_installed() {
        for target in [
            "state/bin/multishell",
            "state/bin.debug/multishell",
            "other/bin/multishell",
            BUNDLED,
            INSTALLED_ON_LINUX,
        ] {
            let linked = Machine::new().state_with_tool_linked_to(target);
            assert_eq!(linked, ToolLinkState::Installed, "{target}");
        }
    }

    #[test]
    fn a_file_or_link_that_is_no_builds_conflicts() {
        let machine = Machine::new();
        fs::write(machine.at("path/multishell"), "#!/bin/sh\n").unwrap();
        assert_eq!(machine.state(), ToolLinkState::Conflicting);

        let machine = Machine::new();
        fs::write(machine.at("other/multishell"), "").unwrap();
        let linked = machine.state_with_tool_linked_to("other/multishell");
        assert_eq!(linked, ToolLinkState::Conflicting);
    }

    #[test]
    fn an_install_makes_the_folder_and_links_the_tool_to_the_target() {
        let root = scratch_dir("command-line-tool");
        let link = root.path().join("usr local/bin/multishell");
        let target = root.path().join("bin's/multishell");

        let outcome = install(&target, &link, run_unprivileged);

        assert_eq!(outcome, ToolInstall::Installed);
        assert_eq!(fs::read_link(&link).unwrap(), target);
    }

    #[test]
    fn installing_over_a_link_chain_ending_in_a_folder_replaces_the_link_and_leaves_the_folder_alone()
     {
        let root = scratch_dir("command-line-tool");
        let folder = root.path().join("victim");
        fs::create_dir(&folder).unwrap();
        let shared = root.path().join("shared");
        symlink(&folder, &shared).unwrap();
        let link = root.path().join("multishell");
        symlink(&shared, &link).unwrap();
        let target = root.path().join("helper");

        let outcome = install(&target, &link, run_unprivileged);

        assert_eq!(outcome, ToolInstall::Installed);
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
        assert_eq!(fs::read_link(&link).unwrap(), target);
    }

    #[test]
    fn a_dismissed_prompt_is_a_cancel_and_anything_else_failing_says_why() {
        let (target, link) = (Path::new("/t"), Path::new("/l/multishell"));
        let said = |words: &str| ToolInstall::Failed(CommandFailure::Said(words.to_owned()));
        let macos_cancel = |_: &str| ended(1, "execution error: User canceled. (-128)\n");
        assert_eq!(install(target, link, macos_cancel), ToolInstall::Cancelled);
        assert_eq!(
            install(target, link, |_| ended(PKEXEC_DISMISSED, "")),
            ToolInstall::Cancelled
        );
        assert_eq!(
            install(target, link, |_| ended(1, "ln: Permission denied\n")),
            said("ln: Permission denied")
        );
        assert_eq!(
            install(target, link, |_| ended(3, "")),
            ToolInstall::Failed(CommandFailure::Ended(ProgramExit::Code(3)))
        );
        let macos_failure = |_: &str| {
            ended(
                1,
                "0:73: execution error: mkdir: /usr/local/bin: Permission denied (1)\n",
            )
        };
        assert_eq!(
            install(target, link, macos_failure),
            said("mkdir: /usr/local/bin: Permission denied")
        );
        let missing = |_: &str| Err(io::Error::from(io::ErrorKind::NotFound));
        assert!(matches!(
            install(target, link, missing),
            ToolInstall::Failed(_)
        ));
    }
}
