//! CI runs on CircleCI, read through `circleci` 1.0 or later, which keeps the
//! login.

mod failure_report;
mod status_words;

use std::path::Path;

use multishell_core::shared::decoding::{lossy, lossy_elements};
use multishell_core::shared::utc_time::UtcTime;
use multishell_daemon::RemoteRepository;
use serde::Deserialize;
use serde_json::Value;

use super::ci_failure_report::CiFailureReport;
use super::ci_run::{CiJob, CiRun, CiRunStatus, CiWorkflow};
use super::readings::ServiceReadFailure;
use super::repository_address::{CircleCiAddress, NEUTRAL_FOLDER};
use super::tool_runner::{InstalledTool, first_line};

/// 1.23 reads only the second name of the update check's switch.
pub(crate) const QUIET_VARIABLES: &[(&str, &str)] = &[
    ("NO_COLOR", "1"),
    ("CIRCLECI_CLI_SKIP_UPDATE_CHECK", "true"),
    ("CIRCLE_NO_UPDATE_CHECK", "true"),
];
/// The run commands came with 1.0; the 0.1 CLI before it has none of them.
pub(crate) const FIRST_MAJOR_WITH_RUNS: u64 = 1;

/// Covers the branches a sidebar shows in one call; one left out is asked alone.
const RECENT_RUN_LIMIT: &str = "50";
const NOT_HOSTED_CODE: &str = "project.not_found";
const LOGGED_OUT_CODES: [&str; 3] = ["auth.", "unauthorized", "unauthenticated"];
/// Its logged-out wording has not been seen, so plain text is matched too.
const LOGGED_OUT_PHRASES: [&str; 3] = ["auth login", "not authenticated", "unauthorized"];

/// The error 1.11 prints as JSON.
#[derive(Deserialize)]
struct PrintedError {
    code: Option<String>,
    message: Option<String>,
}

pub(crate) fn failure_in(said: &str) -> ServiceReadFailure {
    let Ok(error) = serde_json::from_str::<PrintedError>(said.trim()) else {
        let folded = said.to_lowercase();
        return match LOGGED_OUT_PHRASES.iter().any(|it| folded.contains(it)) {
            true => ServiceReadFailure::LoggedOut,
            false => ServiceReadFailure::Said(first_line(said)),
        };
    };
    let code = error.code.unwrap_or_default().to_lowercase();
    if code == NOT_HOSTED_CODE {
        ServiceReadFailure::NotHosted
    } else if LOGGED_OUT_CODES.iter().any(|it| code.starts_with(it)) {
        ServiceReadFailure::LoggedOut
    } else {
        ServiceReadFailure::Said(first_line(error.message.as_deref().unwrap_or(said)))
    }
}

/// `circleci 1.11.0 (cee106974671)`; the 0.1 CLI printed the bare number.
pub(crate) fn version_in(output: &str) -> Option<(String, u64)> {
    let version = output
        .split_whitespace()
        .find(|word| word.starts_with(|it: char| it.is_ascii_digit()))?;
    let major = version.split('.').next()?.parse().ok()?;
    Some((version.to_owned(), major))
}

/// `circleci version` alone, which asks no service; one that fails to run, a
/// cold start under a scan say, leaves the tool in.
pub(super) async fn can_read(circleci: &InstalledTool) -> bool {
    let Ok(said) = circleci.read(&["version"], Path::new(NEUTRAL_FOLDER)).await else {
        return true;
    };
    version_in(&String::from_utf8_lossy(&said))
        .is_none_or(|(_, major)| major >= FIRST_MAJOR_WITH_RUNS)
}

pub(super) async fn recent_runs(
    circleci: &InstalledTool,
    repository: &CircleCiAddress,
) -> Result<Vec<CiRun>, ServiceReadFailure> {
    let arguments = ["run", "list", "--json", "--limit", RECENT_RUN_LIMIT];
    list(circleci, repository, &arguments).await
}

pub(super) async fn newest_run_on(
    circleci: &InstalledTool,
    repository: &CircleCiAddress,
    branch: &str,
) -> Result<Option<CiRun>, ServiceReadFailure> {
    let runs = runs_on(circleci, repository, branch, 1).await?;
    Ok(runs.into_iter().next())
}

/// The newest `limit` of the branch's runs, newest first.
pub(super) async fn runs_on(
    circleci: &InstalledTool,
    repository: &CircleCiAddress,
    branch: &str,
    limit: usize,
) -> Result<Vec<CiRun>, ServiceReadFailure> {
    let limit = limit.to_string();
    let arguments = [
        "run", "list", "--json", "--limit", &limit, "--branch", branch,
    ];
    list(circleci, repository, &arguments).await
}

async fn list(
    circleci: &InstalledTool,
    repository: &CircleCiAddress,
    arguments: &[&str],
) -> Result<Vec<CiRun>, ServiceReadFailure> {
    // A stand-in's runs are of every repository, one on no service too.
    let answer = match circleci.stand_in() {
        Some(_) => circleci.read(arguments, &repository.runs_in).await?,
        None => {
            let arguments = repository.circleci_arguments(arguments)?;
            circleci.read(&arguments, &repository.runs_in).await?
        }
    };
    runs_in(&answer)
}

pub(super) async fn workflows_of(
    circleci: &InstalledTool,
    runs_in: &Path,
    run: &str,
) -> Result<Vec<CiWorkflow>, ServiceReadFailure> {
    let arguments = ["run", "get", run, "--json", "--no-interactive"];
    workflows_in(&circleci.read(&arguments, runs_in).await?)
}

pub(super) async fn failure_report_of(
    circleci: &InstalledTool,
    runs_in: &Path,
    run: &str,
) -> Result<CiFailureReport, ServiceReadFailure> {
    let arguments = ["run", "get", run, "--failure-report", "--no-interactive"];
    let printed = circleci.read(&arguments, runs_in).await?;
    Ok(failure_report::report_in(&printed))
}

/// Each with a name; a run stopped before any workflow began lists none.
fn workflows_in(json: &[u8]) -> Result<Vec<CiWorkflow>, ServiceReadFailure> {
    let run: RunDetailRecord =
        serde_json::from_slice(json).map_err(|_| ServiceReadFailure::UnreadableAnswer)?;
    let workflow = |it: WorkflowRecord| CiWorkflow {
        status: it.progress.status(),
        name: it.name,
        jobs: it.jobs.into_iter().map(JobRecord::into_job).collect(),
    };
    Ok(run.workflows.into_iter().map(workflow).collect())
}

/// `null` is Go's empty list. A record missing what the row needs costs itself
/// alone; output that is not a JSON array fails the read.
fn runs_in(json: &[u8]) -> Result<Vec<CiRun>, ServiceReadFailure> {
    let answer: Option<Vec<Value>> =
        serde_json::from_slice(json).map_err(|_| ServiceReadFailure::UnreadableAnswer)?;
    Ok(
        lossy_elements::<RunRecord>(Value::Array(answer.unwrap_or_default()))
            .into_iter()
            .filter_map(RunRecord::into_run)
            .collect(),
    )
}

/// How a run, a workflow and a job each say where they stand.
#[derive(Deserialize)]
struct Progress {
    phase: Option<String>,
    outcome: Option<String>,
    current_outcome: Option<String>,
}

impl Progress {
    /// Words this build does not know are kept as such, so no run before is
    /// shown in this one's place.
    fn status(&self) -> CiRunStatus {
        status_words::status(
            self.phase.as_deref(),
            self.outcome.as_deref(),
            self.current_outcome.as_deref(),
        )
        .unwrap_or(CiRunStatus::Unknown)
    }
}

#[derive(Deserialize)]
struct RunDetailRecord {
    #[serde(default, deserialize_with = "lossy")]
    workflows: Vec<WorkflowRecord>,
}

#[derive(Deserialize)]
struct WorkflowRecord {
    name: String,
    #[serde(flatten)]
    progress: Progress,
    #[serde(default, deserialize_with = "lossy")]
    jobs: Vec<JobRecord>,
}

#[derive(Deserialize)]
struct JobRecord {
    id: Option<String>,
    name: String,
    #[serde(flatten)]
    progress: Progress,
}

impl JobRecord {
    fn into_job(self) -> CiJob {
        CiJob {
            status: self.progress.status(),
            id: self.id,
            name: self.name,
        }
    }
}

#[derive(Deserialize)]
struct RunRecord {
    id: String,
    #[serde(flatten)]
    progress: Progress,
    /// `null` for a run of a tag, which no worktree's branch is.
    branch: Option<String>,
    revision: String,
    commit: Option<Commit>,
    created_at: Option<String>,
    repository_url: Option<String>,
}

#[derive(Deserialize)]
struct Commit {
    subject: Option<String>,
}

impl RunRecord {
    fn into_run(self) -> Option<CiRun> {
        let status = self.progress.status();
        Some(CiRun {
            is_finished: status_words::is_finished(self.progress.phase.as_deref(), status),
            id: self.id,
            branch: self.branch?,
            commit: self.revision,
            subject: self
                .commit
                .and_then(|it| it.subject)
                .map(|it| it.trim().to_owned())
                .filter(|it| !it.is_empty()),
            status,
            created_at: self.created_at.as_deref().and_then(unix_seconds_in),
            repository: self
                .repository_url
                .as_deref()
                .and_then(RemoteRepository::from_remote_url),
        })
    }
}

/// `2026-10-27 01:05 UTC` as 1.11 prints it, else ISO 8601.
fn unix_seconds_in(text: &str) -> Option<u64> {
    let printed = text.strip_suffix(" UTC").map(|it| format!("{it}Z"));
    UtcTime::parse_iso_8601(printed.as_deref().unwrap_or(text)).map(UtcTime::unix_seconds)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RUN_LIST: &str = r#"[
      {"id":"run-1","phase":"ended","current_outcome":"succeeded","branch":"issue-8","revision":"aaa1111","repository_url":"https://github.com/acme/app","commit":{"subject":"Read the pull request","author_name":"Someone"},"created_at":"2026-10-27 01:05 UTC"},
      {"id":"run-2","phase":"ended","current_outcome":"failed","branch":"main","revision":"bbb2222","repository_url":"https://github.com/acme/app","commit":{"subject":"Fix the build"},"created_at":"2026-10-26 21:32 UTC"},
      {"id":"run-3","phase":"started","branch":"spike/keys","revision":"ccc3333","created_at":"yesterday"},
      {"id":"tag","phase":"ended","current_outcome":"succeeded","branch":null,"revision":"ddd4444"},
      {"id":"run-4","phase":"mystery","current_outcome":"mystery","branch":"odd","revision":"eee5555"},
      {"id":"half"}
    ]"#;

    #[test]
    fn each_branch_run_reads_with_its_commit_subject_status_and_time() {
        let runs = runs_in(RUN_LIST.as_bytes()).unwrap();

        assert_eq!(
            runs[0],
            CiRun {
                id: "run-1".to_owned(),
                branch: "issue-8".to_owned(),
                commit: "aaa1111".to_owned(),
                subject: Some("Read the pull request".to_owned()),
                status: CiRunStatus::Passed,
                is_finished: true,
                created_at: Some(1_793_063_100),
                repository: RemoteRepository::from_remote_url("https://github.com/acme/app"),
            }
        );
        let rest: Vec<(&str, CiRunStatus, bool, Option<u64>)> = runs[1..]
            .iter()
            .map(|it| {
                (
                    it.branch.as_str(),
                    it.status,
                    it.is_under_way(),
                    it.created_at,
                )
            })
            .collect();
        assert_eq!(
            rest,
            [
                ("main", CiRunStatus::Failed, false, Some(1_793_050_320)),
                ("spike/keys", CiRunStatus::Running, true, None),
                ("odd", CiRunStatus::Unknown, false, None),
            ]
        );
    }

    #[test]
    fn a_run_with_one_job_failed_is_failed_and_still_under_way() {
        let json = r#"[{"id":"a","phase":"running","current_outcome":"failing","branch":"main","revision":"abc1234"}]"#;
        let run = runs_in(json.as_bytes()).unwrap().remove(0);
        assert_eq!(run.status, CiRunStatus::Failed);
        assert!(run.is_under_way());
    }

    #[test]
    fn a_runs_workflows_list_every_named_job_with_its_id_and_status() {
        let json = r#"{"id":"run-2","phase":"ended","outcome":"failed","branch":"main","revision":"bbb2222",
          "workflows":[{"id":"w1","name":"prep_and_test","phase":"ended","outcome":"failed","duration":"26m37s","jobs":[
            {"id":"j1","name":"prep","phase":"ended","outcome":"succeeded","type":"build"},
            {"id":null,"name":"approve","phase":"mystery"},
            {"id":"j3","phase":"ended","outcome":"succeeded"}]},
            {"name":"nightly","phase":"started","jobs":null}]}"#;
        let job = |id: Option<&str>, name: &str, status| CiJob {
            id: id.map(str::to_owned),
            name: name.to_owned(),
            status,
        };

        assert_eq!(
            workflows_in(json.as_bytes()).unwrap(),
            [
                CiWorkflow {
                    name: "prep_and_test".to_owned(),
                    status: CiRunStatus::Failed,
                    jobs: vec![
                        job(Some("j1"), "prep", CiRunStatus::Passed),
                        job(None, "approve", CiRunStatus::Unknown),
                    ],
                },
                CiWorkflow {
                    name: "nightly".to_owned(),
                    status: CiRunStatus::Running,
                    jobs: Vec::new(),
                },
            ]
        );
        assert_eq!(workflows_in(br#"{"id":"run-2"}"#), Ok(Vec::new()));
        assert_eq!(
            workflows_in(b"Error: not logged in"),
            Err(ServiceReadFailure::UnreadableAnswer)
        );
    }

    #[test]
    fn a_null_list_is_no_runs_and_words_are_a_failed_read() {
        assert_eq!(runs_in(b"null\n"), Ok(Vec::new()));
        assert_eq!(
            runs_in(b"Error: not logged in"),
            Err(ServiceReadFailure::UnreadableAnswer)
        );
    }

    #[test]
    fn a_run_ran_the_commit_its_seven_characters_name() {
        let run = runs_in(RUN_LIST.as_bytes()).unwrap().remove(0);
        assert!(run.ran("aaa1111000000000000000000000000000000000"));
        assert!(!run.ran("aaa1112000000000000000000000000000000000"));
        assert!(!run.ran("aaa"));
    }

    #[test]
    fn a_failed_call_is_read_from_its_code_and_message_else_its_words() {
        let not_found = r#"{"error":true,"code":"project.not_found","message":"No project found for \"gh/acme/app\".\nAPI: {}","exit_code":5}"#;
        assert_eq!(failure_in(not_found), ServiceReadFailure::NotHosted);
        assert_eq!(
            failure_in(r#"{"code":"auth.required","message":"No token"}"#),
            ServiceReadFailure::LoggedOut
        );
        assert_eq!(
            failure_in(r#"{"code":"server.error","message":"Unavailable\nTry again"}"#),
            ServiceReadFailure::Said("Unavailable".to_owned())
        );
        assert_eq!(
            failure_in("Error: not authenticated"),
            ServiceReadFailure::LoggedOut
        );
    }
}
