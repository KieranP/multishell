//! Auto Rename on the worktree's host: read the branch, ask a catalogue agent once, take the name
//! out of its reply. The app words the outcome. See docs/design/agents/auto-rename.md.

mod prompt;
mod reply;

use std::path::{Path, PathBuf};
use std::time::Duration;

use multishell_core::integrations::agents::agent;
use multishell_core::integrations::pane_variables;
use multishell_core::shared::printable_text::printable;
use multishell_core::shared::system_words::system_words;
use multishell_git::{rename_material, scan_branches};
use multishell_subprocess::bounded_run::{BoundedEnd, OUTPUT_KEPT};
use multishell_subprocess::program_exit::ProgramExit;
use multishell_subprocess::program_output::{OutputTo, ProgramOutput};
use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;

use crate::agent_detection::executable_of;
use crate::login_environment::{LoginEnvironment, ToolRun, run_tool};
use prompt::prompt;
use reply::{ending, name_from};

/// A model on a slow day takes tens of seconds for a long diff; past this
/// nobody is watching the row.
pub(crate) const RUN_BOUND: Duration = Duration::from_secs(90);
/// The run's own hooks report nowhere, or the row's dot would move for a
/// pane that is not there.
const QUIET_HOOKS: [(&str, &str); 2] = [
    (pane_variables::SOCKET, "/dev/null"),
    (pane_variables::PANE_ID, ""),
];

/// One run, as the app chose it: the model and effort already checked
/// against the catalogue.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenameRun {
    #[serde(with = "multishell_core::shared::wire_path")]
    pub worktree: PathBuf,
    /// Where the default branch is read, which the run compares against.
    #[serde(with = "multishell_core::shared::wire_path")]
    pub project: PathBuf,
    pub default_branch_override: Option<String>,
    pub agent: String,
    pub model: Option<String>,
    pub effort: Option<String>,
}

/// How a run ended, and the branch it read, which the app's listing may
/// have caught up with or moved past meanwhile.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenameOutcome {
    pub branch: Option<String>,
    pub result: Result<String, RenameFailure>,
}

/// Why a run left the name as it was.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RenameFailure {
    /// The end of what the agent said, unstyled and trimmed, standard error
    /// first: a warning on one would hide an error on the other.
    AgentFailed {
        exit: ProgramExit,
        said: String,
    },
    CouldNotStart {
        reason: String,
    },
    NoDefaultBranch,
    NoName,
    NoSharedHistory {
        base: String,
    },
    NothingToName,
    NotInstalled,
    TimedOut {
        seconds: u64,
    },
    UnreadableBranch {
        reason: String,
    },
}

impl RenameFailure {
    /// What came after the run had gone on a while, the user perhaps
    /// elsewhere; the rest are known as it starts, the row answering them.
    pub fn arrives_late(&self) -> bool {
        matches!(
            self,
            RenameFailure::AgentFailed { .. }
                | RenameFailure::NoName
                | RenameFailure::TimedOut { .. }
        )
    }
}

/// `None` where `stop` came before the agent answered.
pub(crate) async fn auto_rename(
    git: &Path,
    run: &RenameRun,
    environment: &LoginEnvironment,
    bound: Duration,
    mut stop: oneshot::Receiver<()>,
) -> Option<RenameOutcome> {
    let failed = |branch, failure| {
        Some(RenameOutcome {
            branch,
            result: Err(failure),
        })
    };
    let Some(executable) = executable_of(&run.agent, environment) else {
        return failed(None, RenameFailure::NotInstalled);
    };
    let scanned = scan_branches(git, &run.project, run.default_branch_override.as_deref()).await;
    let Some(base) = scanned.and_then(|scan| scan.default_branch) else {
        return failed(None, RenameFailure::NoDefaultBranch);
    };
    let material = match rename_material(git, &run.worktree, &base).await {
        Err(refusal) => {
            let reason = refusal.to_string();
            return failed(None, RenameFailure::UnreadableBranch { reason });
        }
        Ok(None) => {
            let base = base.short_name;
            return failed(None, RenameFailure::NoSharedHistory { base });
        }
        Ok(Some(material)) => material,
    };
    if material.is_empty() {
        return failed(material.branch, RenameFailure::NothingToName);
    }
    if stop.try_recv().is_ok() {
        return None;
    }
    let result = ask(
        &executable,
        run,
        &prompt(&material),
        environment,
        bound,
        stop,
    )
    .await?;
    Some(RenameOutcome {
        branch: material.branch,
        result,
    })
}

async fn ask(
    executable: &Path,
    run: &RenameRun,
    prompt: &str,
    environment: &LoginEnvironment,
    bound: Duration,
    stop: oneshot::Receiver<()>,
) -> Option<Result<String, RenameFailure>> {
    let one_shot = &agent(&run.agent)?.one_shot;
    let arguments = one_shot.arguments(prompt, run.model.as_deref(), run.effort.as_deref());
    let agents_own: Vec<(&str, &str)> = one_shot
        .environment
        .iter()
        .chain(&QUIET_HOOKS)
        .copied()
        .collect();
    let run = ToolRun {
        executable,
        arguments: &arguments,
        directory: &run.worktree,
        quiet: &agents_own,
        unset: &[],
        bound,
        stop: Some(stop),
        output: OutputTo::Memory(OUTPUT_KEPT),
        recorded_name: None,
    };
    match run_tool(run, environment).await {
        Err(error) => Some(Err(RenameFailure::CouldNotStart {
            reason: system_words(&error),
        })),
        Ok(BoundedEnd::Stopped) => None,
        Ok(BoundedEnd::TimedOut) => Some(Err(RenameFailure::TimedOut {
            seconds: bound.as_secs(),
        })),
        Ok(BoundedEnd::Exited(output)) => Some(answer(&output)),
    }
}

fn answer(output: &ProgramOutput) -> Result<String, RenameFailure> {
    if !output.succeeded() {
        // Unstyled before the trim, or a styled tail trims to nothing.
        let said: Vec<String> = [&output.standard_error, &output.standard_output]
            .into_iter()
            .map(|stream| {
                printable(&String::from_utf8_lossy(stream))
                    .trim()
                    .to_owned()
            })
            .filter(|text| !text.is_empty())
            .collect();
        return Err(RenameFailure::AgentFailed {
            exit: output.exit,
            said: ending(&said.join("\n")),
        });
    }
    name_from(&String::from_utf8_lossy(&output.standard_output)).ok_or(RenameFailure::NoName)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use multishell_git::test_repository::{git_for_tests, git_in, repository};
    use multishell_test_support::scratch::{scratch_dir, write_script};
    use multishell_test_support::wait::poll_until_async;

    use super::*;
    use crate::running_operations::tests::never_stopped;

    struct Scene {
        _scratch: tempfile::TempDir,
        _bin: tempfile::TempDir,
        top: PathBuf,
        environment: LoginEnvironment,
        heard: PathBuf,
    }

    /// A repository on `work` with one commit, and a fake `claude` on the
    /// login PATH that writes what it was handed to `heard`, then runs `body`.
    fn scene(body: &str) -> Scene {
        let (scratch, top) = repository();
        git_in(&top, &["checkout", "-q", "-b", "work"]);
        std::fs::write(top.join("export.txt"), "csv\n").unwrap();
        git_in(&top, &["add", "export.txt"]);
        git_in(&top, &["commit", "-q", "-m", "Add billing export"]);
        let bin = scratch_dir("agent-bin");
        let heard = bin.path().join("heard");
        let script = format!(
            "printf '%s\\n' \"$@\" > '{heard}'\n\
             printf 'PWD=%s SOCKET=%s OLDPWD=%s\\n' \"$PWD\" \"$MULTISHELL_SOCKET\" \"${{OLDPWD-unset}}\" >> '{heard}'\n{body}",
            heard = heard.display()
        );
        write_script(&script, &bin.path().join("claude")).unwrap();
        let path = format!("{}:/usr/bin:/bin", bin.path().display());
        let environment = LoginEnvironment {
            shell: PathBuf::from("/bin/sh"),
            variables: HashMap::from([
                ("PATH".to_owned(), path),
                ("HOME".to_owned(), scratch.path().display().to_string()),
                ("OLDPWD".to_owned(), "/captured/there".to_owned()),
            ]),
            fallback_reason: None,
        };
        Scene {
            _scratch: scratch,
            _bin: bin,
            top,
            environment,
            heard,
        }
    }

    fn run(scene: &Scene) -> RenameRun {
        RenameRun {
            worktree: scene.top.clone(),
            project: scene.top.clone(),
            default_branch_override: None,
            agent: "claude".to_owned(),
            model: Some("haiku".to_owned()),
            effort: None,
        }
    }

    async fn outcome(scene: &Scene, bound: Duration) -> Option<RenameOutcome> {
        auto_rename(
            &git_for_tests(),
            &run(scene),
            &scene.environment,
            bound,
            never_stopped(),
        )
        .await
    }

    #[tokio::test]
    async fn the_agent_runs_once_in_the_worktree_with_its_hooks_quiet_and_names_the_branch() {
        let scene = scene("echo '**\"Billing export\"**'");

        let outcome = outcome(&scene, RUN_BOUND).await.unwrap();

        assert_eq!(outcome.branch.as_deref(), Some("work"));
        assert_eq!(outcome.result, Ok("Billing export".to_owned()));
        let heard = std::fs::read_to_string(&scene.heard).unwrap();
        let lines: Vec<&str> = heard.lines().collect();
        assert_eq!(
            lines[..9],
            [
                "-p",
                "--no-session-persistence",
                "--strict-mcp-config",
                "--setting-sources",
                "user",
                "--tools",
                "",
                "--model",
                "haiku"
            ]
        );
        assert!(heard.contains("Commit subjects, newest first:\n- Add billing export"));
        assert!(heard.contains(&format!(
            "PWD={} SOCKET=/dev/null OLDPWD=unset",
            scene.top.display()
        )));
    }

    #[tokio::test]
    async fn a_failing_agent_is_quoted_standard_error_first_and_unstyled() {
        let scene = scene("echo 'banner'\necho '\u{1b}[31mnot logged in\u{1b}[0m' >&2\nexit 3");

        let outcome = outcome(&scene, RUN_BOUND).await.unwrap();

        assert_eq!(
            outcome.result,
            Err(RenameFailure::AgentFailed {
                exit: ProgramExit::Code(3),
                said: "not logged in\nbanner".to_owned()
            })
        );
    }

    #[tokio::test]
    async fn an_agent_a_signal_ended_is_said_to_have_been_and_not_to_have_exited() {
        let scene = scene("kill -KILL $$");

        let outcome = outcome(&scene, RUN_BOUND).await.unwrap();

        assert_eq!(
            outcome.result,
            Err(RenameFailure::AgentFailed {
                exit: ProgramExit::Signal(9),
                said: String::new()
            })
        );
    }

    #[tokio::test]
    async fn an_agent_past_the_bound_is_stopped_and_said_to_have_timed_out() {
        let scene = scene("sleep 30");

        let outcome = outcome(&scene, Duration::from_millis(300)).await.unwrap();

        assert_eq!(outcome.result, Err(RenameFailure::TimedOut { seconds: 0 }));
    }

    #[tokio::test]
    async fn a_run_stopped_while_its_agent_answers_has_no_outcome() {
        let scene = scene("sleep 30");
        let (stop, stopped) = oneshot::channel();
        let stopping_once_asked = async {
            assert!(poll_until_async(Duration::from_secs(20), || scene.heard.exists()).await);
            stop.send(()).unwrap();
        };

        let (git, run) = (git_for_tests(), run(&scene));
        let renaming = auto_rename(&git, &run, &scene.environment, RUN_BOUND, stopped);
        let (outcome, ()) = tokio::join!(renaming, stopping_once_asked);

        assert_eq!(outcome, None);
    }

    #[tokio::test]
    async fn a_run_stopped_during_the_git_reads_asks_no_agent_at_all() {
        let scene = scene("sleep 30");
        let (stop, stopped) = oneshot::channel();
        stop.send(()).unwrap();
        let unspawnable = RenameRun {
            model: Some("haiku\0".to_owned()),
            ..run(&scene)
        };

        let outcome = auto_rename(
            &git_for_tests(),
            &unspawnable,
            &scene.environment,
            RUN_BOUND,
            stopped,
        )
        .await;

        assert_eq!(outcome, None);
    }

    #[tokio::test]
    async fn a_branch_with_nothing_of_its_own_asks_no_agent() {
        let scene = scene("echo 'Should not run'");
        git_in(&scene.top, &["checkout", "-q", "-b", "empty", "main"]);

        let outcome = outcome(&scene, RUN_BOUND).await.unwrap();

        assert_eq!(outcome.result, Err(RenameFailure::NothingToName));
        assert_eq!(outcome.branch.as_deref(), Some("empty"));
        assert!(!scene.heard.exists());
    }

    #[tokio::test]
    async fn a_project_with_no_default_branch_is_said_to_have_none() {
        let scene = scene("echo 'Should not run'");
        git_in(&scene.top, &["branch", "-m", "main", "trunk"]);

        let outcome = outcome(&scene, RUN_BOUND).await.unwrap();

        assert_eq!(outcome.result, Err(RenameFailure::NoDefaultBranch));
        assert!(!scene.heard.exists());
    }

    #[tokio::test]
    async fn an_agent_not_on_the_login_path_is_not_installed() {
        let scene = scene("true");
        let mut environment = scene.environment.clone();
        environment
            .variables
            .insert("PATH".to_owned(), "/usr/bin:/bin".to_owned());

        let outcome = auto_rename(
            &git_for_tests(),
            &run(&scene),
            &environment,
            RUN_BOUND,
            never_stopped(),
        )
        .await
        .unwrap();

        assert_eq!(outcome.result, Err(RenameFailure::NotInstalled));
    }

    #[test]
    fn only_what_comes_once_the_agent_has_run_arrives_late() {
        assert!(RenameFailure::NoName.arrives_late());
        assert!(RenameFailure::TimedOut { seconds: 90 }.arrives_late());
        assert!(!RenameFailure::NothingToName.arrives_late());
        assert!(!RenameFailure::NotInstalled.arrives_late());
    }
}
