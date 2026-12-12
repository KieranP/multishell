//! The stable path hook lines name, pointed at the running daemon's helper.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::Path;

use crate::agent_hooks::integration::home_directory;
use crate::state_paths::StatePaths;

/// Points this build's link beside the socket at `helper`; a failure is
/// reported and left, as the terminals work without hooks.
pub(crate) fn point_beside_socket(socket: &Path, helper: &Path) {
    let Some(directory) = socket.parent() else {
        return;
    };
    let link = StatePaths::for_this_build_in(directory.to_path_buf()).helper_link();
    if let Err(error) = point(&link, helper) {
        eprintln!(
            "multishell: pointing {} at the helper: {error}",
            link.display()
        );
    }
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
    fn the_daemon_links_its_helper_in_the_folder_its_socket_is_in() {
        let root = scratch_dir("helper-link");
        let socket = root.path().join("multishell.sock");
        point_beside_socket(&socket, Path::new("/bin/helper"));
        let link = StatePaths::for_this_build_in(root.path().to_path_buf()).helper_link();
        assert_eq!(fs::read_link(link).unwrap(), Path::new("/bin/helper"));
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
