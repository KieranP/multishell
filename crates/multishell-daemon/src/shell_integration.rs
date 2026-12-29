//! The integration a session's shell starts with, never written into a user's own files. See
//! docs/design/terminals/shell-integration.md.

mod action_tab;
mod ghostty_files;
mod launch;
#[cfg(test)]
mod script_tests;
mod scripts;
mod sh_script;

use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};

use multishell_core::file_write::{is_write_under_way, write_atomically_unsynced};
use multishell_core::on_disk::says_nothing_is_there;
use multishell_core::process_log::log_error;
use tempfile::TempDir;

pub(crate) use action_tab::{ActionTab, action_then_shell};
use ghostty_files::{
    GHOSTTY_TERM, RESOURCE_FILES, RESOURCES_FOLDER, TERMINFO_FILES, TERMINFO_FOLDER,
};
pub(crate) use launch::{ShellStart, command_then_shell, shell_start};
pub(crate) use sh_script::{DirectoryInSh, EVAL_SCRIPT_COMMAND, SCRIPT_VARIABLE};

const PRIVATE_FOLDER_MODE: u32 = 0o700;
const ZSH_FOLDER: &str = "zsh";
const BASH_INIT: &str = "bash/init.bash";
const FISH_INIT: &str = "fish/init.fish";

/// The files a session's shell and programs read, in a folder only this user
/// can enter; written at each start, so a new build's scripts take over.
pub(crate) struct IntegrationFiles {
    root: IntegrationFolder,
    helper: String,
}

/// A temporary folder goes with the daemon, which suits a test. A named one stays, as macOS empties
/// temporary folders after three days, under a live shell.
enum IntegrationFolder {
    Temporary(TempDir),
    Named(PathBuf),
}

impl IntegrationFolder {
    fn path(&self) -> &Path {
        match self {
            IntegrationFolder::Temporary(folder) => folder.path(),
            IntegrationFolder::Named(folder) => folder,
        }
    }
}

impl IntegrationFiles {
    /// `helper` is empty where there is none; zsh then reports over the socket itself and bash and
    /// fish report nothing. `folder` is `None` for a temporary one.
    pub(crate) fn write(helper: &str, folder: Option<&Path>) -> io::Result<IntegrationFiles> {
        let root = match folder {
            None => IntegrationFolder::Temporary(
                // tempfile leaves a folder's mode to the umask.
                tempfile::Builder::new()
                    .prefix("multishell-shell-integration-")
                    .permissions(fs::Permissions::from_mode(PRIVATE_FOLDER_MODE))
                    .tempdir()?,
            ),
            Some(folder) => {
                fs::DirBuilder::new()
                    .recursive(true)
                    .mode(PRIVATE_FOLDER_MODE)
                    .create(folder)?;
                fs::set_permissions(folder, fs::Permissions::from_mode(PRIVATE_FOLDER_MODE))?;
                IntegrationFolder::Named(folder.to_path_buf())
            }
        };
        let files: HashMap<PathBuf, Vec<u8>> = contents(helper)
            .into_iter()
            .map(|(name, text)| (root.path().join(name), text))
            .collect();
        for (path, text) in &files {
            write_where_different(path, text)?;
        }
        if let Err(error) = remove_all_but(&files, root.path()) {
            log_error("removing an older build's shell integration", &error);
        }
        Ok(IntegrationFiles {
            root,
            helper: helper.to_owned(),
        })
    }

    pub(crate) fn helper(&self) -> Option<&str> {
        Some(self.helper.as_str()).filter(|it| !it.is_empty())
    }

    /// What a zsh session's `ZDOTDIR` names.
    fn zsh_directory(&self) -> PathBuf {
        self.root.path().join(ZSH_FOLDER)
    }

    fn bash_init(&self) -> PathBuf {
        self.root.path().join(BASH_INIT)
    }

    fn fish_init(&self) -> PathBuf {
        self.root.path().join(FISH_INIT)
    }

    /// What tells a session's programs which terminal they are in.
    pub(crate) fn terminal_environment(&self) -> [(&'static str, OsString); 3] {
        let folder = |name| self.root.path().join(name).into_os_string();
        [
            ("TERM", GHOSTTY_TERM.into()),
            ("TERMINFO", folder(TERMINFO_FOLDER)),
            ("GHOSTTY_RESOURCES_DIR", folder(RESOURCES_FOLDER)),
        ]
    }
}

fn contents(helper: &str) -> Vec<(PathBuf, Vec<u8>)> {
    let zsh = scripts::zsh_files(helper)
        .into_iter()
        .map(|(name, text)| (Path::new(ZSH_FOLDER).join(name), text.into_bytes()));
    let others = [
        (BASH_INIT.into(), scripts::bash_init(helper).into_bytes()),
        (FISH_INIT.into(), scripts::fish_init(helper).into_bytes()),
    ];
    let terminfo = TERMINFO_FILES
        .into_iter()
        .map(|(name, entry)| (Path::new(TERMINFO_FOLDER).join(name), entry.to_vec()));
    let resources = RESOURCE_FILES.iter().map(|(name, text)| {
        (
            Path::new(RESOURCES_FOLDER).join(name),
            text.as_bytes().to_vec(),
        )
    });
    zsh.chain(others).chain(terminfo).chain(resources).collect()
}

/// A shell may be reading the same file for another copy of this build, or as it is replaced.
fn write_where_different(path: &Path, text: &[u8]) -> io::Result<()> {
    if fs::read(path).is_ok_and(|written| written == text) {
        return Ok(());
    }
    write_atomically_unsynced(path, text)
}

/// An older build's `.zlogin` would still be read. Another copy starting now is left its writes,
/// and one renamed or swept meanwhile is gone already.
fn remove_all_but(files: &HashMap<PathBuf, Vec<u8>>, folder: &Path) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            remove_all_but(files, &path)?;
        } else if !files.contains_key(&path) && !is_write_under_way(&path) {
            match fs::remove_file(&path) {
                Err(error) if !says_nothing_is_there(&error) => return Err(error),
                _ => {}
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_startup_file_is_written_in_a_folder_only_this_user_enters() {
        let files = IntegrationFiles::write("/x/multishell", None).unwrap();
        for name in [".zshenv", ".zprofile", ".zshrc"] {
            assert!(files.zsh_directory().join(name).is_file(), "{name}");
        }
        assert!(files.bash_init().is_file());
        assert!(files.fish_init().is_file());
        let mode = fs::metadata(files.root.path())
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o077, 0, "{mode:o}");
    }

    #[test]
    fn the_folder_goes_with_the_files() {
        let files = IntegrationFiles::write("", None).unwrap();
        let root = files.root.path().to_owned();
        drop(files);
        assert!(!root.exists());
    }

    #[test]
    fn a_named_folder_is_private_holds_only_this_builds_files_and_outlives_them() {
        let scratch = multishell_test_support::scratch::scratch_dir("integration");
        let folder = scratch.path().join("build/shell-integration");
        fs::create_dir_all(folder.join("zsh")).unwrap();
        fs::write(folder.join("zsh/.zlogin"), "left by an older build").unwrap();

        let files = IntegrationFiles::write("/x/multishell", Some(&folder)).unwrap();

        assert_eq!(files.zsh_directory(), folder.join(ZSH_FOLDER));
        assert!(!folder.join("zsh/.zlogin").exists());
        let mode = fs::metadata(&folder).unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0, "{mode:o}");
        drop(files);
        assert!(folder.join(BASH_INIT).is_file());
    }

    #[test]
    fn a_shell_reading_a_file_as_it_is_rewritten_reads_the_whole_of_the_one_it_opened() {
        use std::io::Read as _;
        let scratch = multishell_test_support::scratch::scratch_dir("integration");
        let zshrc = scratch.path().join("zsh/.zshrc");
        fs::create_dir(scratch.path().join("zsh")).unwrap();
        fs::write(&zshrc, "an older build's").unwrap();
        multishell_test_support::scratch::set_mode(&zshrc, 0o600);
        let mut opened = fs::File::open(&zshrc).unwrap();

        let _files = IntegrationFiles::write("/x/multishell", Some(scratch.path())).unwrap();

        let mut read = String::new();
        opened.read_to_string(&mut read).unwrap();
        assert_eq!(read, "an older build's");
        assert_ne!(fs::read_to_string(&zshrc).unwrap(), "an older build's");
        let mode = fs::metadata(&zshrc).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn a_write_a_crash_left_unfinished_is_swept_and_one_under_way_is_not() {
        let scratch = multishell_test_support::scratch::scratch_dir("integration");
        let under_way = scratch.path().join(".multishell-write-now");
        let left = scratch.path().join(".multishell-write-left");
        fs::write(&under_way, "").unwrap();
        let hour_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        fs::File::create(&left)
            .unwrap()
            .set_modified(hour_ago)
            .unwrap();

        IntegrationFiles::write("/x/multishell", Some(scratch.path())).unwrap();

        assert!(under_way.exists());
        assert!(!left.exists());
    }

    #[test]
    fn copies_starting_together_each_have_their_files_written() {
        let scratch = multishell_test_support::scratch::scratch_dir("integration");
        let mut failures: Vec<String> = Vec::new();
        std::thread::scope(|scope| {
            let copies: Vec<_> = (0..4)
                .map(|copy| {
                    let folder = scratch.path();
                    scope.spawn(move || {
                        (0..20)
                            .filter_map(|start| {
                                let helper = format!("/x/{copy}/{start}/multishell");
                                let written = IntegrationFiles::write(&helper, Some(folder));
                                written.err().map(|error| error.to_string())
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            for copy in copies {
                failures.extend(copy.join().unwrap());
            }
        });

        assert!(failures.is_empty(), "{}: {}", failures.len(), failures[0]);
    }

    #[test]
    fn a_second_copy_of_the_build_leaves_the_files_the_first_ones_shells_read() {
        let scratch = multishell_test_support::scratch::scratch_dir("integration");
        let first = IntegrationFiles::write("/x/multishell", Some(scratch.path())).unwrap();
        let written_at = || fs::metadata(first.bash_init()).unwrap().modified().unwrap();
        let before = written_at();

        drop(IntegrationFiles::write("/x/multishell", Some(scratch.path())).unwrap());

        assert_eq!(written_at(), before);
    }
}
