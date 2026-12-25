//! A run of git, and the environment every one is given.

use std::ffi::{OsStr, OsString};
use std::io;
use std::path::Path;
use std::sync::{Arc, OnceLock, PoisonError, RwLock};

use multishell_subprocess::inherited_variables::inherited_variable_names;
use multishell_subprocess::launch::Launch;
use multishell_subprocess::program_exit::ProgramExit;
use multishell_subprocess::program_output::{
    CapturedProgram, ProgramOutput, StreamedProgram, run_to_end,
};
use multishell_subprocess::running_program::{RunEnding, RunningProgram, stop_sent};
use tokio::io::AsyncReadExt;
use tokio::sync::oneshot;

use super::GitRefusal;
use super::command_name::git_command_name;

/// Variables that point git at another repository than the folder's own.
pub const REPOSITORY_LOCATING_VARIABLES: [&str; 16] = [
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_CONFIG",
    "GIT_CONFIG_COUNT",
    "GIT_CONFIG_PARAMETERS",
    "GIT_DIR",
    "GIT_GRAFT_FILE",
    "GIT_IMPLICIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_INTERNAL_SUPER_PREFIX",
    "GIT_NO_REPLACE_OBJECTS",
    "GIT_OBJECT_DIRECTORY",
    "GIT_PREFIX",
    "GIT_REPLACE_REF_BASE",
    "GIT_SHALLOW_FILE",
    "GIT_WORK_TREE",
];

/// Signature lines read as reflog work, hidden untracked files as a clean tree,
/// and columns put every merged branch on one line: each badged a branch wrongly.
const FORCED_CONFIGURATION: [(&str, &str); 3] = [
    ("column.ui", "never"),
    ("log.showSignature", "false"),
    ("status.showUntrackedFiles", "normal"),
];

/// Set beside the git to run, so every run of it has them.
static LOGIN_VARIABLES: RwLock<Option<Variables>> = RwLock::new(None);

type Variables = Arc<Vec<(String, String)>>;

/// Every run of git from now on has `variables`, which a caller takes from the same answer of
/// the login shell as the git it runs.
pub fn set_login_variables(variables: Vec<(String, String)>) {
    *LOGIN_VARIABLES
        .write()
        .unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(variables));
}

/// The login shell's environment the git found runs with; none for a daemon
/// keeping to its own.
fn login_variables() -> Variables {
    LOGIN_VARIABLES
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
        .unwrap_or_default()
}

/// git's output where it succeeded, else what it said.
pub async fn output_of(
    git: &Path,
    folder: &Path,
    arguments: &[impl AsRef<OsStr>],
) -> Result<ProgramOutput, GitRefusal> {
    let output = run(git, folder, arguments)
        .await
        .map_err(|error| GitRefusal::unstarted(&error))?;
    if output.succeeded() {
        Ok(output)
    } else {
        Err(GitRefusal::of(&output, arguments))
    }
}

/// Git in `folder`, with no repository named by the environment and in
/// English, as alerts quote git's own words.
pub async fn run(
    git: &Path,
    folder: &Path,
    arguments: &[impl AsRef<OsStr>],
) -> io::Result<ProgramOutput> {
    run_with_variables(git, folder, arguments, &[]).await
}

/// `run`, with `variables` over the login shell's.
pub async fn run_with_variables(
    git: &Path,
    folder: &Path,
    arguments: &[impl AsRef<OsStr>],
    variables: &[(&str, &str)],
) -> io::Result<ProgramOutput> {
    let mut run = GitRun::of(arguments);
    for (name, value) in variables {
        run.set_variable(name, value);
    }
    run_to_end(&run.launch(git, folder)).await
}

/// `None` where `stop` came first, the group hung up on then killed.
pub async fn run_unless_stopped(
    git: &Path,
    folder: &Path,
    arguments: &[impl AsRef<OsStr>],
    stop: &mut oneshot::Receiver<()>,
) -> io::Result<Option<ProgramOutput>> {
    let run = GitRun::of(arguments);
    let (program, child) = CapturedProgram::start(&run.launch(git, folder))?;
    let (exit, ending) = RunningProgram::new(child)
        .end_or_stop(None, stop_sent(stop))
        .await?;
    match ending {
        RunEnding::Stopped => Ok(None),
        RunEnding::ByItself | RunEnding::TimedOut { .. } => Ok(Some(program.output(exit).await)),
    }
}

/// How a streamed run ended: on its own, cut short by its reader, or stopped.
pub(crate) enum StreamEnd {
    Exited {
        exit: ProgramExit,
        standard_error: Vec<u8>,
    },
    CutShort,
    Stopped,
}

/// Git with `locale` set, its standard output handed to `read` as it comes;
/// `read` returning `false` stops the group, as `stop` does.
pub(crate) async fn stream_unless_stopped(
    git: &Path,
    folder: &Path,
    arguments: &[impl AsRef<OsStr>],
    locale: &str,
    stop: &mut oneshot::Receiver<()>,
    mut read: impl FnMut(&[u8]) -> bool,
) -> io::Result<StreamEnd> {
    let mut run = GitRun::of(arguments);
    run.set_variable("LC_ALL", locale);
    let (program, mut output, child) = StreamedProgram::start(&run.launch(git, folder))?;
    let running = RunningProgram::new(child);
    let stopped = stop_sent(stop);
    tokio::pin!(stopped);
    let mut chunk = vec![0; 64 * 1024];
    loop {
        tokio::select! {
            () = &mut stopped => {
                running.stop().await?;
                return Ok(StreamEnd::Stopped);
            }
            count = output.read(&mut chunk) => match count {
                Ok(0) => break,
                Ok(count) if !read(&chunk[..count]) => {
                    running.stop().await?;
                    return Ok(StreamEnd::CutShort);
                }
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => break,
            },
        }
    }
    // Held after a failed read, it would leave git waiting to write.
    drop(output);
    let (exit, ending) = running.end_or_stop(None, stopped).await?;
    match ending {
        RunEnding::Stopped => Ok(StreamEnd::Stopped),
        RunEnding::ByItself | RunEnding::TimedOut { .. } => Ok(StreamEnd::Exited {
            exit,
            standard_error: program.standard_error().await,
        }),
    }
}

/// What every run of git is started with, held while its launch borrows it.
pub(super) struct GitRun {
    arguments: Vec<OsString>,
    environment: Vec<(String, String)>,
    removed: Vec<&'static str>,
}

impl GitRun {
    pub(super) fn of(arguments: &[impl AsRef<OsStr>]) -> GitRun {
        let inherited_locale = inherited_locale_variables().iter().map(String::as_str);
        GitRun {
            arguments: arguments.iter().map(|it| it.as_ref().to_owned()).collect(),
            environment: git_environment(&login_variables()),
            removed: REPOSITORY_LOCATING_VARIABLES
                .into_iter()
                .chain(inherited_locale)
                .collect(),
        }
    }

    pub(super) fn set_variable(&mut self, name: &str, value: &str) {
        self.environment.push((name.to_owned(), value.to_owned()));
    }

    pub(super) fn launch<'a>(&'a self, git: &'a Path, folder: &'a Path) -> Launch<'a, OsString> {
        Launch {
            argument_zero: OsStr::new("git").to_owned(),
            environment: &self.environment,
            removed: &self.removed,
            recorded_name: Some(git_command_name(&self.arguments)),
            ..Launch::new(git, &self.arguments, folder)
        }
    }
}

fn is_locale_variable(name: &str) -> bool {
    name == "LANG" || name == "LANGUAGE" || name.starts_with("LC_")
}

/// Read once, as a running process's environment does not change.
fn inherited_locale_variables() -> &'static [String] {
    static NAMES: OnceLock<Vec<String>> = OnceLock::new();
    NAMES.get_or_init(|| inherited_variable_names(is_locale_variable))
}

/// One of the pairs `GIT_CONFIG_COUNT` counts, where ours go.
fn is_numbered_configuration(name: &str) -> bool {
    ["GIT_CONFIG_KEY_", "GIT_CONFIG_VALUE_"]
        .iter()
        .any(|prefix| name.starts_with(prefix))
}

/// The login shell's variables less any naming a repository or a locale, then
/// the forced configuration as `GIT_CONFIG_*`; architecture.md and merged-branch.md say why.
fn git_environment(login: &[(String, String)]) -> Vec<(String, String)> {
    let mut environment: Vec<(String, String)> = login
        .iter()
        .filter(|(name, _)| {
            !REPOSITORY_LOCATING_VARIABLES.contains(&name.as_str())
                && !is_locale_variable(name)
                && !is_numbered_configuration(name)
        })
        .cloned()
        .collect();
    environment.push((
        "GIT_CONFIG_COUNT".to_owned(),
        FORCED_CONFIGURATION.len().to_string(),
    ));
    for (index, (key, value)) in FORCED_CONFIGURATION.into_iter().enumerate() {
        environment.push((format!("GIT_CONFIG_KEY_{index}"), key.to_owned()));
        environment.push((format!("GIT_CONFIG_VALUE_{index}"), value.to_owned()));
    }
    environment
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use multishell_test_support::scratch::{scratch_dir, write_script};

    use super::*;
    use crate::test_repository::{git_for_tests, git_in, repository};

    #[test]
    fn git_has_the_login_shells_variables_and_config_files_but_not_its_repository_or_locale() {
        let login = [
            ("PATH", "/opt/homebrew/bin:/usr/bin"),
            ("SSH_AUTH_SOCK", "/tmp/agent.sock"),
            ("GIT_DIR", "/elsewhere/.git"),
            ("LC_ALL", "de_DE.UTF-8"),
            ("GIT_CONFIG_KEY_0", "core.pager"),
            ("GIT_CONFIG_VALUE_7", "less"),
            ("GIT_CONFIG_GLOBAL", "/dotfiles/gitconfig"),
            ("GIT_CONFIG_SYSTEM", "/etc/other"),
            ("GIT_CONFIG_NOSYSTEM", "1"),
        ]
        .map(|(name, value)| (name.to_owned(), value.to_owned()));

        let environment = git_environment(&login);

        let names: Vec<&str> = environment.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(
            names[..6],
            [
                "PATH",
                "SSH_AUTH_SOCK",
                "GIT_CONFIG_GLOBAL",
                "GIT_CONFIG_SYSTEM",
                "GIT_CONFIG_NOSYSTEM",
                "GIT_CONFIG_COUNT"
            ]
        );
        assert!(!names.contains(&"GIT_CONFIG_VALUE_7"));
        let key = environment
            .iter()
            .find(|(name, _)| name == "GIT_CONFIG_KEY_0");
        assert_eq!(key.map(|(_, value)| value.as_str()), Some("column.ui"));
    }

    #[test]
    fn every_variable_git_says_is_a_repositorys_own_is_kept_from_it() {
        let (_scratch, top) = repository();

        let said = git_in(&top, &["rev-parse", "--local-env-vars"]);

        let said: BTreeSet<&str> = said.lines().collect();
        let kept: BTreeSet<&str> = REPOSITORY_LOCATING_VARIABLES.into_iter().collect();
        let missed: Vec<_> = said.difference(&kept).collect();
        assert!(missed.is_empty(), "{missed:?}");
    }

    #[tokio::test]
    async fn a_dropped_stopper_leaves_each_run_to_its_end() {
        let git = git_for_tests();
        let scratch = scratch_dir("git-run");
        let (stop, mut stopped) = oneshot::channel();
        drop(stop);

        for _ in 0..2 {
            let ran = run_unless_stopped(&git, scratch.path(), &["version"], &mut stopped).await;
            assert!(ran.unwrap().is_some_and(|output| output.succeeded()));
            let streamed = stream_unless_stopped(
                &git,
                scratch.path(),
                &["version"],
                "C",
                &mut stopped,
                |_| true,
            )
            .await;
            assert!(matches!(
                streamed.unwrap(),
                StreamEnd::Exited {
                    exit: ProgramExit::Code(0),
                    ..
                }
            ));
        }
    }

    #[tokio::test]
    async fn a_stop_sent_ends_a_run_captured_or_streamed() {
        let scratch = scratch_dir("git-run");
        let git = write_script("sleep 60", &scratch.path().join("git")).unwrap();
        let sent = || {
            let (stop, stopped) = oneshot::channel();
            stop.send(()).unwrap();
            stopped
        };

        let ran = run_unless_stopped(&git, scratch.path(), &["version"], &mut sent()).await;
        let streamed =
            stream_unless_stopped(&git, scratch.path(), &["version"], "C", &mut sent(), |_| {
                true
            })
            .await;

        assert!(ran.unwrap().is_none());
        assert!(matches!(streamed.unwrap(), StreamEnd::Stopped));
    }
}
