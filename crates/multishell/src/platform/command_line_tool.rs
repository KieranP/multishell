//! `multishell` on the PATH: a link in `/usr/local/bin` to this build's own
//! helper link, made through the system's administrator prompt.

use std::fs;
use std::io;
use std::path::Path;
use std::process::Command;

use crate::app::state_paths;
use crate::words::t;

pub(crate) const TOOL_LINK: &str = "/usr/local/bin/multishell";

/// The exit status pkexec gives when the user dismisses its dialog.
const PKEXEC_DISMISSED: i32 = 126;
/// AppleScript's "User canceled." error number, in osascript's error output.
const APPLESCRIPT_CANCELLED: &str = "(-128)";
const APPLESCRIPT_ERROR: &str = "execution error: ";

#[derive(Clone, Debug, PartialEq, Eq)]
struct PrivilegedEnd {
    code: Option<i32>,
    error_output: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ToolInstall {
    Installed,
    /// The user turned the password prompt down; nothing to say.
    Cancelled,
    /// In the system's own words.
    Failed(String),
}

/// Install is offered over nothing or a dangling link only, never over
/// another build's link or a file of the user's own.
pub(crate) fn is_installed(link: &Path) -> bool {
    match fs::read_link(link) {
        Ok(_) => link.exists(),
        Err(_) => fs::symlink_metadata(link).is_ok(),
    }
}

/// Links the tool to this build's helper link, which the daemon points at its
/// helper as it starts, so the tool survives the app moving. Blocks until the
/// user answers the prompt.
pub(crate) fn install_for_this_build() -> ToolInstall {
    let Some(paths) = state_paths() else {
        return ToolInstall::Failed(t!("error-agent-hooks-no-home"));
    };
    install(&paths.helper_link(), Path::new(TOOL_LINK), run_privileged)
}

/// Links `link` to `target` through `run_privileged`, the seam tests fake.
fn install(
    target: &Path,
    link: &Path,
    run_privileged: impl FnOnce(&str) -> io::Result<PrivilegedEnd>,
) -> ToolInstall {
    match run_privileged(&install_command(target, link)) {
        Ok(end) if end.code == Some(0) => ToolInstall::Installed,
        Ok(end) if is_cancel(&end) => ToolInstall::Cancelled,
        Ok(end) => ToolInstall::Failed(failure_words(&end)),
        Err(error) => ToolInstall::Failed(error.to_string()),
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
    end.code == Some(PKEXEC_DISMISSED) || end.error_output.contains(APPLESCRIPT_CANCELLED)
}

fn failure_words(end: &PrivilegedEnd) -> String {
    let said = applescript_message(end.error_output.trim());
    match (said.is_empty(), end.code) {
        (false, _) => said.to_owned(),
        (true, Some(code)) => t!("error-exit-status", status = code),
        (true, None) => t!("error-ended-by-signal"),
    }
}

/// osascript wraps the shell's words as `0:73: execution error: <words> (1)`;
/// the alert gives the words alone, as Swift's did.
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
        code: output.status.code(),
        error_output: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

/// The command goes in as an argument, never as script text, so no path can
/// end the AppleScript literal; Docs/design/smaller-decisions.md.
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

    use super::*;

    fn run_unprivileged(command: &str) -> io::Result<PrivilegedEnd> {
        let output = Command::new("/bin/sh").args(["-c", command]).output()?;
        Ok(PrivilegedEnd {
            code: output.status.code(),
            error_output: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }

    fn ended(code: i32, error_output: &str) -> io::Result<PrivilegedEnd> {
        Ok(PrivilegedEnd {
            code: Some(code),
            error_output: error_output.to_owned(),
        })
    }

    #[test]
    fn the_tool_is_offered_over_nothing_or_a_dangling_link_only() {
        let root = tempfile::tempdir().unwrap();
        let tool = root.path().join("multishell");
        let helper = root.path().join("helper");
        fs::write(&helper, "").unwrap();

        assert!(!is_installed(&tool), "nothing there");
        symlink(root.path().join("gone"), &tool).unwrap();
        assert!(!is_installed(&tool), "a link to a build since deleted");
        fs::remove_file(&tool).unwrap();
        symlink(&helper, &tool).unwrap();
        assert!(is_installed(&tool), "a build's own link");
        fs::remove_file(&tool).unwrap();
        fs::write(&tool, "#!/bin/sh\n").unwrap();
        assert!(is_installed(&tool), "a file of the user's own");
    }

    #[test]
    fn an_install_makes_the_folder_and_links_the_tool_to_the_target() {
        let root = tempfile::tempdir().unwrap();
        let link = root.path().join("usr local/bin/multishell");
        let target = root.path().join("bin's/multishell");

        let outcome = install(&target, &link, run_unprivileged);

        assert_eq!(outcome, ToolInstall::Installed);
        assert_eq!(fs::read_link(&link).unwrap(), target);
    }

    #[test]
    fn installing_over_a_link_chain_ending_in_a_folder_replaces_the_link_and_leaves_the_folder_alone()
     {
        let root = tempfile::tempdir().unwrap();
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
        let macos_cancel = |_: &str| ended(1, "execution error: User canceled. (-128)\n");
        assert_eq!(install(target, link, macos_cancel), ToolInstall::Cancelled);
        assert_eq!(
            install(target, link, |_| ended(PKEXEC_DISMISSED, "")),
            ToolInstall::Cancelled
        );
        assert_eq!(
            install(target, link, |_| ended(1, "ln: Permission denied\n")),
            ToolInstall::Failed("ln: Permission denied".to_owned())
        );
        assert_eq!(
            install(target, link, |_| ended(3, "")),
            ToolInstall::Failed("Exit status 3.".to_owned())
        );
        let macos_failure = |_: &str| {
            ended(
                1,
                "0:73: execution error: mkdir: /usr/local/bin: Permission denied (1)\n",
            )
        };
        assert_eq!(
            install(target, link, macos_failure),
            ToolInstall::Failed("mkdir: /usr/local/bin: Permission denied".to_owned())
        );
        let missing = |_: &str| Err(io::Error::from(io::ErrorKind::NotFound));
        assert!(matches!(
            install(target, link, missing),
            ToolInstall::Failed(_)
        ));
    }
}
