//! The integration a session's shell starts with: prompt and command marks,
//! its directory and title, and later its reports. Never written into a user's
//! own files. See Docs/design/terminals/shell-integration.md.

mod action_tab;
mod launch;
#[cfg(test)]
mod script_tests;
mod scripts;
mod sh_script;

use std::fs;
use std::io;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};

use tempfile::TempDir;

pub(crate) use action_tab::{ActionTab, action_then_shell};
pub(crate) use launch::{ShellStart, command_line_invocation, command_then_shell, shell_start};
pub(crate) use sh_script::{DirectoryInSh, EVAL_SCRIPT_COMMAND, SCRIPT_VARIABLE};

const PRIVATE_FOLDER_MODE: u32 = 0o700;
const ZSH_FOLDER: &str = "zsh";
const BASH_INIT: &str = "bash/init.bash";
const FISH_INIT: &str = "fish/init.fish";

/// The generated startup files, in a folder only this user can enter that
/// goes with the daemon; written afresh each start, so a new build's scripts take over.
pub(crate) struct IntegrationFiles {
    root: IntegrationFolder,
    helper: String,
}

/// A temporary folder for a daemon inside the app. A long-lived one names its
/// own, as a cleaner of temporary folders may empty one under its shells.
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

impl Drop for IntegrationFolder {
    fn drop(&mut self) {
        if let IntegrationFolder::Named(folder) = self {
            let _gone_already = fs::remove_dir_all(folder);
        }
    }
}

impl IntegrationFiles {
    /// `helper` is empty where there is none; zsh then reports over the
    /// socket itself and bash and fish report nothing. `folder` is `None`
    /// for a temporary one; a named one is emptied first.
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
                match fs::remove_dir_all(folder) {
                    Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                    _ => {}
                }
                fs::DirBuilder::new()
                    .recursive(true)
                    .mode(PRIVATE_FOLDER_MODE)
                    .create(folder)?;
                fs::set_permissions(folder, fs::Permissions::from_mode(PRIVATE_FOLDER_MODE))?;
                IntegrationFolder::Named(folder.to_path_buf())
            }
        };
        let files = IntegrationFiles {
            root,
            helper: helper.to_owned(),
        };
        for (name, text) in scripts::zsh_files(helper) {
            write_creating_folder(&files.zsh_directory().join(name), &text)?;
        }
        write_creating_folder(&files.bash_init(), &scripts::bash_init(helper))?;
        write_creating_folder(&files.fish_init(), &scripts::fish_init(helper))?;
        Ok(files)
    }

    pub(crate) fn helper(&self) -> Option<&str> {
        Some(self.helper.as_str()).filter(|it| !it.is_empty())
    }

    /// What a zsh session's `ZDOTDIR` names.
    pub(crate) fn zsh_directory(&self) -> PathBuf {
        self.root.path().join(ZSH_FOLDER)
    }

    pub(crate) fn bash_init(&self) -> PathBuf {
        self.root.path().join(BASH_INIT)
    }

    pub(crate) fn fish_init(&self) -> PathBuf {
        self.root.path().join(FISH_INIT)
    }
}

fn write_creating_folder(path: &Path, text: &str) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(path, text)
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
    fn a_named_folder_outside_the_temporary_ones_is_emptied_kept_private_and_goes_with_the_files() {
        let scratch = multishell_test_support::scratch::scratch_dir("integration");
        let folder = scratch.path().join("build/shell-integration");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("left-by-a-crash"), "").unwrap();

        let files = IntegrationFiles::write("/x/multishell", Some(&folder)).unwrap();

        assert_eq!(files.zsh_directory(), folder.join(ZSH_FOLDER));
        assert!(files.bash_init().is_file());
        assert!(!folder.join("left-by-a-crash").exists());
        let mode = fs::metadata(&folder).unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0, "{mode:o}");
        drop(files);
        assert!(!folder.exists());
    }
}
