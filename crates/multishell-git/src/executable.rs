//! Which git to run: the one on the login shell's PATH, past Apple's `/usr/bin/git` shim, which
//! looks up the developer tools' git on every call.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use multishell_subprocess::bounded_run::{BoundedEnd, run_bounded};
use multishell_subprocess::executable::{find_executable, find_on_own_path};
use multishell_subprocess::launch::Launch;

use super::output_text::first_path;

const APPLE_SHIM: &str = "/usr/bin/git";
const XCRUN: &str = "/usr/bin/xcrun";
const XCRUN_TIMEOUT: Duration = Duration::from_secs(5);
/// Where xcrun looks after `DEVELOPER_DIR` and xcode-select's link.
const DEFAULT_DEVELOPER_DIRECTORIES: [&str; 2] = [
    "/Applications/Xcode.app/Contents/Developer",
    "/Library/Developer/CommandLineTools",
];
const XCODE_SELECT_LINK: &str = "/var/db/xcode_select_link";

/// git on `search_path`, or where Apple's shim leads when that is the shim.
pub async fn git_on_search_path(search_path: &OsStr) -> Option<PathBuf> {
    resolve_git(
        search_path,
        selected_developer_directory().as_deref(),
        Path::new(APPLE_SHIM),
        Path::new(XCRUN),
    )
    .await
}

/// git from the daemon's own PATH.
pub fn git_on_path() -> Option<PathBuf> {
    find_on_own_path("git")
}

/// The search path's git, or where the shim leads when that is the shim. The
/// shim stays where xcrun cannot say, as a git that runs beats none.
async fn resolve_git(
    search_path: &OsStr,
    developer_directory: Option<&Path>,
    shim: &Path,
    xcrun: &Path,
) -> Option<PathBuf> {
    let found = find_executable("git", search_path)?;
    if found != shim {
        return Some(found);
    }
    // With no developer tools xcrun may raise their install dialog, at every launch.
    if !developer_directory.is_some_and(Path::exists) {
        return Some(found);
    }
    let arguments = ["--find".to_owned(), "git".to_owned()];
    let launch = Launch::new(xcrun, &arguments, Path::new("/"));
    let Ok(BoundedEnd::Exited(output)) = run_bounded(&launch, XCRUN_TIMEOUT).await else {
        return Some(found);
    };
    let runs = |resolved: &PathBuf| {
        output.succeeded()
            && resolved.is_absolute()
            && resolved
                .parent()
                .and_then(|folder| find_executable("git", folder.as_os_str()))
                .is_some_and(|it| it == *resolved)
    };
    let resolved = first_path(&output.standard_output).filter(runs);
    Some(resolved.unwrap_or(found))
}

/// Where xcrun would look, in its order: `DEVELOPER_DIR`, xcode-select's
/// link, then its two defaults. Read off the disk, as asking is a launch.
fn selected_developer_directory() -> Option<PathBuf> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    if let Some(directory) = std::env::var_os("DEVELOPER_DIR").filter(|it| !it.is_empty()) {
        return Some(PathBuf::from(directory));
    }
    if let Ok(linked) = std::fs::read_link(XCODE_SELECT_LINK) {
        return Some(linked);
    }
    DEFAULT_DEVELOPER_DIRECTORIES
        .iter()
        .map(PathBuf::from)
        .find(|it| it.exists())
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use multishell_test_support::scratch::{scratch_dir, write_script};

    use super::*;

    struct Tools {
        _scratch: tempfile::TempDir,
        shim_folder: PathBuf,
        shim: PathBuf,
        real: PathBuf,
        developer: PathBuf,
    }

    fn tools() -> Tools {
        let scratch = scratch_dir("git-lookup");
        let shim_folder = scratch.path().join("usr-bin");
        let real_folder = scratch.path().join("developer/usr/bin");
        std::fs::create_dir_all(&shim_folder).unwrap();
        std::fs::create_dir_all(&real_folder).unwrap();
        let shim = write_script("exit 0", &shim_folder.join("git")).unwrap();
        let real = write_script("exit 0", &real_folder.join("git")).unwrap();
        let developer = scratch.path().join("developer");
        Tools {
            _scratch: scratch,
            shim_folder,
            shim,
            real,
            developer,
        }
    }

    fn xcrun_saying(tools: &Tools, said: &Path) -> PathBuf {
        let body = format!("printf '%s\\n' '{}'", said.display());
        write_script(&body, &tools.shim_folder.join("xcrun")).unwrap()
    }

    #[tokio::test]
    async fn a_git_that_is_not_apples_shim_is_run_as_found() {
        let tools = tools();
        let search = OsString::from(tools.real.parent().unwrap());
        let xcrun = xcrun_saying(&tools, &tools.shim);

        let found = resolve_git(&search, Some(&tools.developer), &tools.shim, &xcrun).await;

        assert_eq!(found, Some(tools.real.clone()));
    }

    #[tokio::test]
    async fn apples_shim_is_passed_for_the_git_xcrun_names() {
        let tools = tools();
        let search = OsString::from(&tools.shim_folder);
        let xcrun = xcrun_saying(&tools, &tools.real);

        let found = resolve_git(&search, Some(&tools.developer), &tools.shim, &xcrun).await;

        assert_eq!(found, Some(tools.real.clone()));
    }

    #[tokio::test]
    async fn the_shim_stays_without_developer_tools_or_a_runnable_answer_from_xcrun() {
        let tools = tools();
        let search = OsString::from(&tools.shim_folder);
        let xcrun = xcrun_saying(&tools, &tools.developer.join("missing/git"));

        let no_tools = resolve_git(&search, None, &tools.shim, &xcrun).await;
        let no_answer = resolve_git(&search, Some(&tools.developer), &tools.shim, &xcrun).await;

        assert_eq!(no_tools, Some(tools.shim.clone()));
        assert_eq!(no_answer, Some(tools.shim.clone()));
    }

    #[tokio::test]
    async fn the_shim_stays_where_xcrun_fails_or_prints_no_whole_path() {
        let tools = tools();
        let search = OsString::from(&tools.shim_folder);
        let fails = format!("echo '{}'; exit 1", tools.real.display());
        for body in [":", "echo", "echo git", "echo 'xcrun: error'", &fails] {
            let xcrun = write_script(body, &tools.shim_folder.join("xcrun")).unwrap();

            let found = resolve_git(&search, Some(&tools.developer), &tools.shim, &xcrun).await;

            assert_eq!(found, Some(tools.shim.clone()), "{body}");
        }
    }
}
