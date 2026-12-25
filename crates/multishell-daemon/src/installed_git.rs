//! Which git this host's daemon runs: the one its login shell finds, looked for again as the
//! shell is asked again.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use multishell_git::{git_on_path, git_on_search_path, set_login_variables};
use tokio::sync::Mutex;

use crate::login_environment::LoginEnvironment;

static FINDS_THROUGH_LOGIN_SHELL: AtomicBool = AtomicBool::new(false);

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
    set_login_variables(variables.collect());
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
    git_on_search_path(&search_path).await
}
