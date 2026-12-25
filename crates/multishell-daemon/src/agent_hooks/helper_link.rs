//! The stable path hook lines name, pointed at the running daemon's helper.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use multishell_core::process_log::log_error;

use crate::agent_hooks::integration::home_directory;
use crate::daemon::LaunchFileFailure;
use crate::state_paths::{HELPER_NAME, StatePaths};

/// The link hook lines name, in the folder the socket is in.
pub(crate) fn link_beside_socket(socket: &Path) -> Option<PathBuf> {
    Some(paths_beside_socket(socket)?.helper_link())
}

/// Points this build's links beside the socket at `helper`, each whatever became of the other, and
/// gives the first failure.
pub(crate) fn point_beside_socket(socket: &Path, helper: &Path) -> Option<LaunchFileFailure> {
    let paths = paths_beside_socket(socket)?;
    let mut first_failure = None;
    for link in [paths.helper_link(), paths.installed_tool_link()] {
        if let Err(error) = point(&link, helper) {
            log_error(
                &format!("pointing {} at the helper", link.display()),
                &error,
            );
            first_failure.get_or_insert(LaunchFileFailure { path: link, error });
        }
    }
    first_failure
}

fn paths_beside_socket(socket: &Path) -> Option<StatePaths> {
    Some(StatePaths::for_this_build_in(
        socket.parent()?.to_path_buf(),
    ))
}

/// Where a pane finds `multishell`. Cargo's `multishell-cli` goes by its link:
/// in its own folder a disk blind to case would run the app, `Multishell`.
pub(crate) fn folder_on_path(helper: &Path, link: Option<&Path>) -> Option<PathBuf> {
    let named = if helper.file_name().is_some_and(|name| name == HELPER_NAME) {
        helper
    } else {
        link?
    };
    named.parent().map(Path::to_path_buf)
}

/// Points `link` at `helper`, replacing whatever was there.
fn point(link: &Path, helper: &Path) -> io::Result<()> {
    if let Some(folder) = link.parent() {
        fs::create_dir_all(folder)?;
    }
    if fs::read_link(link).is_ok_and(|target| target == helper) {
        return Ok(());
    }
    if fs::symlink_metadata(link).is_ok() {
        fs::remove_file(link)?;
    }
    std::os::unix::fs::symlink(helper, link)
}

/// The helper as a hook should reference it: through `$HOME`, so a synced
/// dotfile still resolves on another machine.
pub fn helper_reference(environment: &HashMap<String, String>) -> Option<String> {
    let link = StatePaths::for_this_build()?.helper_link();
    Some(abbreviating_home(&link, &home_directory(environment)))
}

fn abbreviating_home(path: &Path, home: &Path) -> String {
    match path.strip_prefix(home) {
        Ok(below) if home != Path::new("/") => format!("$HOME/{}", below.display()),
        _ => path.display().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use multishell_test_support::scratch::scratch_dir;

    use super::*;

    #[test]
    fn the_link_is_made_then_moved_to_a_new_helper_and_a_file_in_its_place_is_replaced() {
        let root = scratch_dir("helper-link");
        let link = root.path().join("bin.debug/multishell");
        let first = root.path().join("first");
        let second = root.path().join("second");
        point(&link, &first).unwrap();
        assert_eq!(fs::read_link(&link).unwrap(), first);
        point(&link, &first).unwrap();
        point(&link, &second).unwrap();
        assert_eq!(fs::read_link(&link).unwrap(), second);
        fs::remove_file(&link).unwrap();
        fs::write(&link, "stale").unwrap();
        point(&link, &first).unwrap();
        assert_eq!(fs::read_link(&link).unwrap(), first);
    }

    #[test]
    fn the_daemon_links_its_helper_for_hooks_and_the_installed_tool_where_its_socket_is() {
        let root = scratch_dir("helper-link");
        let socket = root.path().join("multishell.sock");
        let failure = point_beside_socket(&socket, Path::new("/bin/helper"));
        assert!(failure.is_none(), "{failure:?}");
        let paths = StatePaths::for_this_build_in(root.path().to_path_buf());
        for link in [paths.helper_link(), paths.installed_tool_link()] {
            assert_eq!(fs::read_link(link).unwrap(), Path::new("/bin/helper"));
        }
    }

    #[test]
    fn a_pane_finds_the_helper_in_its_own_folder_or_its_links_where_it_is_named_otherwise() {
        let link = Path::new("/state/bin.debug/multishell");
        for (helper, link, folder) in [
            (
                "/A.app/Helpers/multishell",
                Some(link),
                Some("/A.app/Helpers"),
            ),
            (
                "/target/debug/multishell-cli",
                Some(link),
                Some("/state/bin.debug"),
            ),
            ("/target/debug/multishell-cli", None, None),
        ] {
            assert_eq!(
                folder_on_path(Path::new(helper), link),
                folder.map(PathBuf::from),
                "{helper}"
            );
        }
    }

    #[test]
    fn the_helper_reference_goes_through_home() {
        let home = Path::new("/Users/me");
        assert_eq!(
            abbreviating_home(&home.join("Library/x/bin/multishell"), home),
            "$HOME/Library/x/bin/multishell"
        );
        assert_eq!(
            abbreviating_home(Path::new("/opt/bin/multishell"), home),
            "/opt/bin/multishell"
        );
        let environment = HashMap::from([("HOME".to_owned(), "/Users/me".to_owned())]);
        let reference = helper_reference(&environment).unwrap();
        assert!(reference.ends_with("/multishell"), "{reference}");
    }
}
