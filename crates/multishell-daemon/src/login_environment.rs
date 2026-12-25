//! The environment a terminal on this host has, from one `env -0` through
//! the login shell: a daemon the Finder or ssh started has a poorer PATH.

mod environment_dump;
mod tool_run;

use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use multishell_core::shared::system_words::system_words;
use multishell_subprocess::bounded_run::{BoundedEnd, run_bounded};
use multishell_subprocess::executable::find_executable;
use multishell_subprocess::inherited_variables::inherited_shell_state;
use multishell_subprocess::launch::Launch;
use multishell_subprocess::login_shell::own_login_shell;
use tokio::sync::Mutex;

use crate::shell_integration::command_line_arguments;
use environment_dump::{START_MARKER, parse_environment_dump};
pub use tool_run::{ToolRun, run_tool};

/// Set by the shell the environment was captured from, in the home folder.
const CAPTURE_LOCATION_VARIABLES: [&str; 3] = ["PWD", "OLDPWD", "_"];

/// Slow rc files exist, but past this the daemon would rather run with a
/// poorer PATH than leave the agents unfound.
const LOGIN_SHELL_TIMEOUT: Duration = Duration::from_secs(8);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoginEnvironment {
    /// As `$SHELL` names it, though `/bin/sh` answered for one since removed or
    /// one that takes no `-l -i -c`.
    pub shell: PathBuf,
    pub variables: HashMap<String, String>,
    /// Why the daemon's own environment stands in, or the shell's last answer: it could not
    /// run, timed out, or printed no PATH.
    pub fallback_reason: Option<String>,
}

static ANSWER_OF_THIS_HOST: LastAnswer = LastAnswer(Mutex::const_new(None));

/// What the login shell last said.
struct LastAnswer(Mutex<Option<Arc<LoginEnvironment>>>);

impl LastAnswer {
    /// Asks only the first time; whoever comes meanwhile waits for that answer.
    async fn get(&self, ask: impl Future<Output = LoginEnvironment>) -> Arc<LoginEnvironment> {
        let mut last = self.0.lock().await;
        if let Some(answer) = &*last {
            return answer.clone();
        }
        let answer = Arc::new(ask.await);
        *last = Some(answer.clone());
        answer
    }

    /// The answer before it serves until this one is in, and its variables on past a shell that
    /// failed, beside the reason why.
    async fn ask_again(&self, ask: impl Future<Output = LoginEnvironment>) {
        let mut answer = ask.await;
        let mut last = self.0.lock().await;
        if answer.fallback_reason.is_some()
            && let Some(before) = &*last
        {
            answer.variables.clone_from(&before.variables);
        }
        *last = Some(Arc::new(answer));
    }
}

async fn ask_this_host() -> LoginEnvironment {
    let home = std::env::home_dir().unwrap_or_else(|| PathBuf::from("/"));
    LoginEnvironment::capture(&own_login_shell(), &home, &[], LOGIN_SHELL_TIMEOUT).await
}

impl LoginEnvironment {
    /// Asked once a daemon, and again as the user refreshes what it found.
    pub async fn of_this_host() -> Arc<LoginEnvironment> {
        ANSWER_OF_THIS_HOST.get(ask_this_host()).await
    }

    /// No tool at all, for a test that asks nothing of one.
    pub fn finding_no_tool() -> LoginEnvironment {
        LoginEnvironment {
            shell: PathBuf::from("/bin/sh"),
            variables: HashMap::new(),
            fallback_reason: None,
        }
    }

    pub(crate) async fn ask_this_host_again() {
        ANSWER_OF_THIS_HOST.ask_again(ask_this_host()).await;
    }

    /// `extra` is laid over the daemon's own environment, as a test's
    /// scratch home is. Never fails: the reason goes in `fallback_reason`.
    pub(crate) async fn capture(
        shell: &Path,
        home: &Path,
        extra: &[(String, String)],
        bound: Duration,
    ) -> LoginEnvironment {
        let print = format!("printf '\\n%s\\n' {START_MARKER}; env -0");
        let (program, arguments) = command_line_arguments(shell, &print);
        let mut environment = extra.to_vec();
        // An interactive bash truncates an inherited history file and ksh rewrites it.
        environment.push(("HISTFILE".to_owned(), String::new()));
        let launch = Launch {
            environment: &environment,
            ..Launch::new(&program, &arguments, home)
        };
        let fallback = |reason: String| LoginEnvironment::fallback(shell, reason);
        let output = match run_bounded(&launch, bound, None).await {
            Ok(BoundedEnd::Exited(output)) => output,
            Ok(BoundedEnd::TimedOut | BoundedEnd::Stopped) => {
                return fallback(format!("timed out after {} seconds", bound.as_secs_f64()));
            }
            Err(error) => return fallback(system_words(&error)),
        };
        if !output.succeeded() {
            let ended = || format!("the shell ended with {}", output.exit);
            return fallback(output.error_text().unwrap_or_else(ended));
        }
        let variables = parse_environment_dump(&String::from_utf8_lossy(&output.standard_output));
        if !variables.contains_key("PATH") {
            return fallback("the shell printed no PATH".to_owned());
        }
        LoginEnvironment {
            shell: shell.to_owned(),
            variables,
            fallback_reason: None,
        }
    }

    pub fn path(&self) -> Option<&str> {
        self.variables.get("PATH").map(String::as_str)
    }

    /// A program on the PATH. Blocks on a stat for each folder of it.
    pub fn find(&self, name: &str) -> Option<PathBuf> {
        find_executable(name, OsStr::new(self.path()?))
    }

    /// For a program started in `directory`, which a CLI reading `PWD` then
    /// finds there. `extra` is laid over the login shell's own.
    pub(crate) fn variables_in(
        &self,
        directory: &Path,
        extra: &[(&str, &str)],
    ) -> Vec<(String, String)> {
        self.variables
            .iter()
            .filter(|(key, _)| !CAPTURE_LOCATION_VARIABLES.contains(&key.as_str()))
            .map(|(key, value)| (key.clone(), value.clone()))
            .chain(
                extra
                    .iter()
                    .map(|(key, value)| ((*key).to_owned(), (*value).to_owned())),
            )
            .chain([("PWD".to_owned(), directory.display().to_string())])
            .collect()
    }

    fn fallback(shell: &Path, reason: String) -> LoginEnvironment {
        LoginEnvironment {
            shell: shell.to_owned(),
            variables: std::env::vars_os()
                .map(|(key, value)| {
                    (
                        key.to_string_lossy().into_owned(),
                        value.to_string_lossy().into_owned(),
                    )
                })
                .filter(|(key, _)| !inherited_shell_state().contains(key))
                .collect(),
            fallback_reason: Some(reason),
        }
    }
}

/// Every name in the daemon's own environment, for a launch to take out where
/// the login shell's stands in for it.
pub(crate) fn daemon_variable_names() -> Vec<String> {
    std::env::vars_os()
        .map(|(key, _)| key.to_string_lossy().into_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use multishell_test_support::rerun::{is_rerun, rerun_holding};
    use multishell_test_support::scratch::{scratch_dir, write_script};
    use multishell_test_support::shells::{ScratchShell, is_installed, long_history};

    use super::*;

    const ZSH: &str = "/bin/zsh";
    const PATIENCE: Duration = Duration::from_secs(20);

    async fn capture(shell: &ScratchShell, bound: Duration) -> LoginEnvironment {
        LoginEnvironment::capture(&shell.path, shell.home(), &shell.environment(), bound).await
    }

    #[tokio::test]
    async fn a_login_shell_answers_with_the_path_its_own_rc_files_built() {
        if !is_installed(ZSH) {
            return;
        }
        let shell = ScratchShell::new(ZSH);
        shell.write_startup_file(".zshrc", "export PATH=/opt/marker/bin:$PATH\n");

        let environment = capture(&shell, PATIENCE).await;

        assert!(
            environment
                .path()
                .is_some_and(|path| path.starts_with("/opt/marker/bin:")),
            "{environment:?}"
        );
        assert_eq!(environment.fallback_reason, None);
        assert_eq!(environment.shell, Path::new(ZSH));
    }

    #[tokio::test]
    async fn a_greeting_shaped_like_an_assignment_is_not_taken_for_a_variable() {
        if !is_installed(ZSH) {
            return;
        }
        let shell = ScratchShell::new(ZSH);
        shell.write_startup_file(".zshrc", "printf 'motd=welcome back'\n");

        let environment = capture(&shell, PATIENCE).await;

        assert_eq!(environment.variables.get("motd"), None);
        assert_eq!(
            environment.variables.get("HOME").map(PathBuf::from),
            Some(shell.home().to_path_buf())
        );
    }

    #[tokio::test]
    async fn the_capture_leaves_zsh_history_alone_though_an_rc_file_names_it() {
        if !is_installed(ZSH) {
            return;
        }
        let shell = ScratchShell::new(ZSH);
        let history = shell.home().join(".zsh_history");
        std::fs::write(&history, long_history()).unwrap();
        shell.write_startup_file(
            ".zshrc",
            &format!(
                "HISTFILE={}\nSAVEHIST=10\nsetopt share_history inc_append_history\n",
                history.display()
            ),
        );

        capture(&shell, PATIENCE).await;

        assert_eq!(std::fs::read_to_string(&history).unwrap(), long_history());
    }

    #[tokio::test]
    async fn the_capture_leaves_a_history_file_its_environment_names_alone() {
        if !is_installed("/bin/bash") {
            return;
        }
        let shell = ScratchShell::new("/bin/bash");
        let history = shell.home().join("bash_history");
        std::fs::write(&history, long_history()).unwrap();
        shell.write_startup_file(".bash_profile", "HISTFILESIZE=10\n");
        let mut environment = shell.environment();
        environment.push(("HISTFILE".to_owned(), history.display().to_string()));

        LoginEnvironment::capture(&shell.path, shell.home(), &environment, PATIENCE).await;

        assert_eq!(std::fs::read_to_string(&history).unwrap(), long_history());
    }

    #[tokio::test]
    async fn a_shell_that_hangs_falls_back_to_the_daemons_own_environment_and_says_why() {
        if !is_installed(ZSH) {
            return;
        }
        let shell = ScratchShell::new(ZSH);
        shell.write_startup_file(".zshrc", "sleep 30\n");

        let started = Instant::now();
        let environment = capture(&shell, Duration::from_millis(300)).await;

        assert_eq!(
            environment.fallback_reason.as_deref(),
            Some("timed out after 0.3 seconds")
        );
        assert_eq!(environment.path(), std::env::var("PATH").ok().as_deref());
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[tokio::test]
    async fn a_shell_since_removed_is_still_named_while_sh_answers_with_a_path() {
        let removed = Path::new("/missing/zsh");
        let home = scratch_dir("shell gone");

        let environment = LoginEnvironment::capture(removed, home.path(), &[], PATIENCE).await;

        assert_eq!(environment.fallback_reason, None);
        assert!(environment.path().is_some());
        let shells = crate::shell_detection::host_shells(&environment, "");
        assert_eq!(shells.login_shell, removed);
        assert!(!shells.is_login_shell_installed);
        let agents = crate::agent_detection::host_agents(&environment);
        assert_eq!(agents.shell, Path::new("/bin/sh"));
    }

    #[tokio::test]
    async fn the_daemons_own_environment_stands_in_without_what_its_launching_shell_kept() {
        let kept = [("__MISE_DIFF", "launching"), ("MISE_DATA_DIR", "chosen")];
        let test = "login_environment::tests::the_daemons_own_environment_stands_in_without_what_its_launching_shell_kept";
        if !is_rerun() {
            return rerun_holding(&kept, test);
        }

        let folder = scratch_dir("shell that fails");
        let failing = write_script("exit 1", &folder.path().join("zsh")).unwrap();
        let environment = LoginEnvironment::capture(&failing, Path::new("/"), &[], PATIENCE).await;

        assert_eq!(
            environment.fallback_reason.as_deref(),
            Some("the shell ended with status 1")
        );
        assert_eq!(environment.variables.get("__MISE_DIFF"), None);
        assert_eq!(
            environment
                .variables
                .get("MISE_DATA_DIR")
                .map(String::as_str),
            Some("chosen")
        );
    }

    fn answer_on(path: &str) -> LoginEnvironment {
        LoginEnvironment {
            shell: PathBuf::from("/bin/zsh"),
            variables: HashMap::from([("PATH".to_owned(), path.to_owned())]),
            fallback_reason: None,
        }
    }

    #[tokio::test]
    async fn the_shell_is_asked_once_and_again_only_when_told_to() {
        let last = LastAnswer(Mutex::const_new(None));
        let path = async |answer: LoginEnvironment| {
            let answer = last.get(async { answer }).await;
            answer.path().map(str::to_owned)
        };
        assert_eq!(path(answer_on("/first")).await.as_deref(), Some("/first"));
        assert_eq!(path(answer_on("/unasked")).await.as_deref(), Some("/first"));

        last.ask_again(async { answer_on("/second") }).await;

        assert_eq!(
            path(answer_on("/unasked")).await.as_deref(),
            Some("/second")
        );
    }

    #[tokio::test]
    async fn a_shell_that_fails_when_asked_again_leaves_the_variables_it_gave_and_says_why() {
        let last = LastAnswer(Mutex::const_new(None));
        last.get(async { answer_on("/first") }).await;
        let failing = LoginEnvironment {
            fallback_reason: Some("timed out".to_owned()),
            ..answer_on("/the/daemons/own")
        };

        last.ask_again(async { failing }).await;
        let kept = last.get(async { answer_on("/unasked") }).await;
        last.ask_again(async { answer_on("/mended") }).await;
        let mended = last.get(async { answer_on("/unasked") }).await;

        assert_eq!(kept.path(), Some("/first"));
        assert_eq!(kept.fallback_reason.as_deref(), Some("timed out"));
        assert_eq!(mended.path(), Some("/mended"));
        assert_eq!(mended.fallback_reason, None);
    }

    #[tokio::test]
    async fn the_answer_before_serves_while_the_shell_is_asked_again() {
        let last = LastAnswer(Mutex::const_new(None));
        last.get(async { answer_on("/first") }).await;
        let asking = last.ask_again(std::future::pending());
        tokio::pin!(asking);
        let has_answered = tokio::time::timeout(Duration::ZERO, &mut asking).await;
        assert!(has_answered.is_err());

        let answer = last.get(async { answer_on("/unasked") }).await;

        assert_eq!(answer.path(), Some("/first"));
    }
}
