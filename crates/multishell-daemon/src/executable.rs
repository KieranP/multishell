use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use rustix::fs::Access;

/// Finds a program on `search_path`. From the Finder the daemon's own PATH
/// is the system directories only; Swift read the login shell's. Absolute,
/// as the program is started in another directory.
pub(crate) fn find_executable(name: &str, search_path: &OsStr) -> Option<PathBuf> {
    std::env::split_paths(search_path)
        .filter(|directory| !directory.as_os_str().is_empty())
        .map(|directory| directory.join(name))
        .find(|candidate| is_runnable_file(candidate))
        .and_then(|found| std::path::absolute(found).ok())
}

/// A file that can be run. Execute permission alone passes a directory, as
/// searchable.
pub(crate) fn is_runnable_file(path: &Path) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    !metadata.is_dir() && rustix::fs::access(path, Access::EXEC_OK).is_ok()
}

/// A chosen shell since uninstalled would fail every start, so the login
/// shell stands in for it.
pub(crate) fn installed_shell<'a>(chosen: Option<&'a Path>, login_shell: &'a Path) -> &'a Path {
    chosen
        .filter(|shell| is_runnable_file(shell))
        .unwrap_or(login_shell)
}

#[cfg(test)]
mod tests {
    use multishell_test_support::scratch::{scratch_dir, write_script};

    use super::*;

    #[test]
    fn a_tool_no_path_directory_holds_is_not_found() {
        let name = format!("definitely-not-a-real-binary-{}", std::process::id());
        assert_eq!(find_executable(&name, OsStr::new("/usr/bin:/bin")), None);
    }

    #[test]
    fn executable_lookup_walks_the_path_in_order_past_files_that_cannot_run() {
        let directory = scratch_dir("path");
        let fake = write_script("exit 0", &directory.path().join("claude")).unwrap();
        std::fs::write(directory.path().join("codex"), "not executable").unwrap();
        let path = format!("/nowhere:{}:/bin", directory.path().display());
        let path = OsStr::new(&path);

        assert_eq!(find_executable("claude", path), Some(fake));
        assert_eq!(find_executable("codex", path), None);
        assert!(find_executable("sh", path).is_some());
    }

    #[test]
    fn a_tool_found_through_a_relative_path_entry_is_named_by_its_absolute_path() {
        let directory = scratch_dir("path");
        let tool = write_script("exit 0", &directory.path().join("ssh")).unwrap();
        let here = std::env::current_dir().unwrap();
        let to_root = "../".repeat(here.components().count() - 1);
        let relative = format!(
            "{to_root}{}",
            directory
                .path()
                .display()
                .to_string()
                .trim_start_matches('/')
        );

        let found = find_executable("ssh", OsStr::new(&relative)).unwrap();

        assert!(found.is_absolute(), "{}", found.display());
        assert_eq!(found.canonicalize().unwrap(), tool.canonicalize().unwrap());
    }

    #[test]
    fn a_directory_of_the_tools_name_is_passed_over_for_the_tool_later_on_the_path() {
        let root = scratch_dir("path");
        let early = root.path().join("early");
        let late = root.path().join("late");
        std::fs::create_dir_all(early.join("git")).unwrap();
        std::fs::create_dir_all(&late).unwrap();
        let tool = write_script("exit 0", &late.join("git")).unwrap();
        let path = format!("{}:{}", early.display(), late.display());

        assert_eq!(find_executable("git", OsStr::new(&path)), Some(tool));
    }

    #[test]
    fn an_executable_file_runs_and_a_directory_or_plain_file_does_not() {
        let root = scratch_dir("runnable");
        let plain = root.path().join("notes.txt");
        std::fs::write(&plain, "").unwrap();

        assert!(is_runnable_file(Path::new("/bin/sh")));
        assert!(!is_runnable_file(root.path()));
        assert!(!is_runnable_file(&plain));
        assert!(!is_runnable_file(&root.path().join("gone")));
    }

    #[test]
    fn a_chosen_shell_that_is_not_installed_gives_way_to_the_login_shell() {
        let login = Path::new("/bin/zsh");
        let installed = Path::new("/bin/sh");
        let gone = Path::new("/nowhere/fish");

        assert_eq!(installed_shell(Some(installed), login), installed);
        assert_eq!(installed_shell(Some(gone), login), login);
        assert_eq!(installed_shell(None, login), login);
    }
}
