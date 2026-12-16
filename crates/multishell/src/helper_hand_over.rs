//! The helper this app came with, and the arguments the app's own executable
//! passes to it: a shell that rebuilds PATH can find the app as `multishell`.

use std::ffi::{OsStr, OsString};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The helper Cargo builds beside the app; see multishell-cli's Cargo.toml.
const BUILT_HELPER_NAME: &str = "multishell-cli";
const HELPER_IN_BUNDLE: &str = "Contents/Helpers/multishell";
/// Not beside the app's executable, where codesign takes every file for code.
const HOST_BUILDS_IN_BUNDLE: &str = "Contents/Resources";

/// Returns where the app should start; with a command to run, becomes the
/// helper and never returns.
pub(crate) fn become_helper_if_asked() {
    let Some(arguments) = helper_arguments(std::env::args_os()) else {
        return;
    };
    let Some(helper) = own_helper() else {
        eprintln!("multishell: this build has no helper beside it");
        std::process::exit(1);
    };
    let error = Command::new(&helper)
        .arg0("multishell")
        .args(arguments)
        .exec();
    eprintln!("multishell: {}: {error}", helper.display());
    std::process::exit(1);
}

/// `None` starts the app: no arguments, or AppKit's own, which are a single
/// dash and a name, as `-psn_` and `-AppleLanguages` are.
fn helper_arguments(given: impl IntoIterator<Item = OsString>) -> Option<Vec<OsString>> {
    let given: Vec<OsString> = given.into_iter().skip(1).collect();
    let first = given.first()?.to_string_lossy();
    let is_appkits = first.starts_with('-') && !first.starts_with("--") && first != "-h";
    (!is_appkits).then_some(given)
}

/// `None` where no helper was built.
pub(crate) fn own_helper() -> Option<PathBuf> {
    helper_of(&std::env::current_exe().ok()?)
}

/// Through any link to `app`, whose own folder holds no helper.
fn helper_of(app: &Path) -> Option<PathBuf> {
    let app = app.canonicalize().ok()?;
    bundle_of(&app)
        .map(|bundle| bundle.join(HELPER_IN_BUNDLE))
        .into_iter()
        .chain([app.with_file_name(BUILT_HELPER_NAME)])
        .find(|helper| helper.is_file())
}

/// Where this app's builds of the helper for remote hosts would be.
pub(crate) fn own_folder_of_host_builds() -> Option<PathBuf> {
    folder_of_host_builds(&std::env::current_exe().ok()?)
}

fn folder_of_host_builds(app: &Path) -> Option<PathBuf> {
    let app = app.canonicalize().ok()?;
    bundle_of(&app)
        .map(|bundle| bundle.join(HOST_BUILDS_IN_BUNDLE))
        .or_else(|| app.parent().map(Path::to_owned))
        .filter(|folder| folder.is_dir())
}

fn bundle_of(app: &Path) -> Option<&Path> {
    app.ancestors()
        .find(|folder| folder.extension() == Some(OsStr::new("app")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn handed_over(line: &[&str]) -> Option<Vec<OsString>> {
        helper_arguments(["/A/Multishell"].iter().chain(line).map(OsString::from))
    }

    #[test]
    fn a_command_typed_at_the_app_goes_to_the_helper_whole() {
        for line in [
            &["help"][..],
            &["--help"],
            &["-h"],
            &["tabs", "open", "w-0123abcd", "-x"],
        ] {
            let whole = line.iter().map(OsString::from).collect();
            assert_eq!(handed_over(line), Some(whole), "{line:?}");
        }
    }

    #[test]
    fn a_launch_with_no_arguments_or_appkits_own_starts_the_app() {
        for line in [
            &[][..],
            &["-psn_0_12345"],
            &["-NSDocumentRevisionsDebugMode", "YES"],
            &["-AppleLanguages", "(de)"],
        ] {
            assert_eq!(handed_over(line), None, "{line:?}");
        }
    }

    #[test]
    fn the_helper_and_hosts_builds_are_found_in_the_bundle_or_beside_the_app_a_link_leads_to() {
        let scratch = tempfile::tempdir().unwrap();
        let root = scratch.path().canonicalize().unwrap();
        let file_at = |path: &str| {
            let file = root.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, "").unwrap();
            file
        };
        let bundled_app = file_at("X.app/Contents/MacOS/Multishell");
        let bundled = file_at("X.app/Contents/Helpers/multishell");
        let built_app = file_at("target/Multishell");
        let built = file_at("target/multishell-cli");
        let link = root.join("link");
        std::os::unix::fs::symlink(&bundled_app, &link).unwrap();

        std::fs::create_dir(root.join("X.app/Contents/Resources")).unwrap();

        assert_eq!(
            folder_of_host_builds(&link),
            Some(root.join("X.app/Contents/Resources"))
        );
        assert_eq!(folder_of_host_builds(&built_app), Some(root.join("target")));
        assert_eq!(helper_of(&link), Some(bundled));
        assert_eq!(helper_of(&built_app), Some(built));
        assert_eq!(helper_of(&file_at("alone/Multishell")), None);
    }
}
