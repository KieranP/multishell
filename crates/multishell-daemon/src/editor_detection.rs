//! Which catalogue editors have their command on a host's login shell PATH.
//! An application found by its bundle id instead is the app's to look up.

use std::ffi::OsStr;
use std::path::PathBuf;

use multishell_core::shared::editors::{EDITORS, editor};

use crate::executable::find_executable;
use crate::login_environment::LoginEnvironment;

/// Catalogue ids, in catalogue order.
pub(crate) fn editors_on_path(environment: &LoginEnvironment) -> Vec<String> {
    EDITORS
        .iter()
        .filter(|editor| executable_of(editor.id, environment).is_some())
        .map(|editor| editor.id.to_owned())
        .collect()
}

/// `None` for an id the catalogue lacks, or one whose command is not on the PATH.
pub(crate) fn executable_of(id: &str, environment: &LoginEnvironment) -> Option<PathBuf> {
    let path = environment.path()?;
    find_executable(editor(id)?.executable?, OsStr::new(path))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use multishell_test_support::scratch::{scratch_dir, write_script};

    use super::*;

    fn environment(path: Option<&str>) -> LoginEnvironment {
        LoginEnvironment {
            shell: PathBuf::from("/bin/zsh"),
            variables: path
                .map(|path| HashMap::from([("PATH".to_owned(), path.to_owned())]))
                .unwrap_or_default(),
            fallback_reason: None,
        }
    }

    #[test]
    fn an_editor_is_found_by_its_command_on_the_login_path_in_catalogue_order() {
        let bin = scratch_dir("editors-bin");
        write_script("exit 0", &bin.path().join("nvim")).unwrap();
        write_script("exit 0", &bin.path().join("code")).unwrap();
        std::fs::create_dir(bin.path().join("zed")).unwrap();
        std::fs::write(bin.path().join("subl"), "not executable").unwrap();

        let found = editors_on_path(&environment(Some(&bin.path().display().to_string())));

        assert_eq!(found, ["vscode", "nvim"]);
    }

    #[test]
    fn no_path_finds_no_editor() {
        assert!(editors_on_path(&environment(None)).is_empty());
    }
}
