//! Which git to run: the one a terminal on this host would, from the login
//! shell's PATH, past Apple's `/usr/bin/git` shim, which looks up the
//! developer tools' git on every call. See Docs/design/architecture.md.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, PoisonError, RwLock};
use std::time::Duration;

use tokio::sync::Mutex;

use crate::bounded_run::{BoundedEnd, run_bounded};
use crate::executable::find_executable;
use crate::login_environment::LoginEnvironment;
use crate::process::Launch;

const APPLE_SHIM: &str = "/usr/bin/git";
const XCRUN: &str = "/usr/bin/xcrun";
const XCRUN_TIMEOUT: Duration = Duration::from_secs(5);
/// Where xcrun looks after `DEVELOPER_DIR` and xcode-select's link.
const DEFAULT_DEVELOPER_DIRECTORIES: [&str; 2] = [
    "/Applications/Xcode.app/Contents/Developer",
    "/Library/Developer/CommandLineTools",
];
const XCODE_SELECT_LINK: &str = "/var/db/xcode_select_link";

static FINDS_THROUGH_LOGIN_SHELL: AtomicBool = AtomicBool::new(false);
/// Set with the git found, so every run of it has them.
static LOGIN_VARIABLES: RwLock<Option<Variables>> = RwLock::new(None);

type Variables = Arc<Vec<(String, String)>>;

struct FoundGit {
    git: Option<PathBuf>,
    /// The answer it was found on; another has git looked for again.
    login: Arc<LoginEnvironment>,
}

/// A daemon serving the app finds git as a terminal on its host would; one
/// under test keeps to its own PATH and never starts the account's shell.
pub(crate) fn find_git_through_login_shell() {
    FINDS_THROUGH_LOGIN_SHELL.store(true, Ordering::Relaxed);
}

/// Found once for each answer of the login shell.
pub(crate) async fn git_executable() -> Option<PathBuf> {
    if !FINDS_THROUGH_LOGIN_SHELL.load(Ordering::Relaxed) {
        return git_on_path();
    }
    static FOUND: Mutex<Option<FoundGit>> = Mutex::const_new(None);
    let login = LoginEnvironment::of_this_host().await;
    let mut last = FOUND.lock().await;
    if let Some(found) = last.as_ref().filter(|it| Arc::ptr_eq(&it.login, &login)) {
        return found.git.clone();
    }
    let git = git_on_login_path(&login).await;
    let variables = login.variables.iter();
    let variables = variables.map(|(name, value)| (name.clone(), value.clone()));
    *LOGIN_VARIABLES
        .write()
        .unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(variables.collect()));
    *last = Some(FoundGit {
        git: git.clone(),
        login,
    });
    git
}

async fn git_on_login_path(login: &LoginEnvironment) -> Option<PathBuf> {
    let search_path = login
        .path()
        .map(OsString::from)
        .or_else(|| std::env::var_os("PATH"))?;
    resolve_git(
        &search_path,
        selected_developer_directory().as_deref(),
        Path::new(APPLE_SHIM),
        Path::new(XCRUN),
    )
    .await
}

/// The login shell's environment the git found runs with; none for a daemon
/// keeping to its own.
pub(super) fn login_variables() -> Variables {
    LOGIN_VARIABLES
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
        .unwrap_or_default()
}

/// git from the daemon's own PATH.
pub(crate) fn git_on_path() -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|path| find_executable("git", &path))
}

/// The search path's git, or where the shim leads when that is the shim. The
/// shim stays where xcrun cannot say, as a git that runs beats none.
async fn resolve_git(
    search_path: &OsString,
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
    let launch = Launch {
        program: xcrun,
        argument_zero: xcrun.as_os_str().to_owned(),
        arguments: &arguments,
        directory: Path::new("/"),
        environment: &[],
        removed: &[],
    };
    let Ok(BoundedEnd::Exited(output)) = run_bounded(&launch, XCRUN_TIMEOUT, None).await else {
        return Some(found);
    };
    let said = String::from_utf8_lossy(&output.standard_output)
        .trim()
        .to_owned();
    let resolved = PathBuf::from(said);
    let runs = output.succeeded()
        && resolved.is_absolute()
        && resolved
            .parent()
            .and_then(|folder| find_executable("git", folder.as_os_str()))
            .is_some_and(|it| it == resolved);
    Some(if runs { resolved } else { found })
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
}
