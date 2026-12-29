//! A stand-in's runs printed as `circleci` prints its own, so each call this build
//! makes of it, and any made later, is answered at the seam that would start it.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::io;

use multishell_core::shared::utc_time::UtcTime;
use multishell_subprocess::bounded_run::BoundedEnd;
use multishell_subprocess::program_exit::ProgramExit;
use multishell_subprocess::program_output::ProgramOutput;
use serde_json::{Value, json};

use super::{ServiceStandIn, StandInFailure, StandInRun};
use crate::ci_run::{CiRun, CiRunStatus, CiWorkflow};
use crate::circleci::{EXECUTION_NOTE, JOB_HEADING, WORKFLOW_HEADING};

impl ServiceStandIn {
    /// Fails, with nothing run, for a call it has no answer to.
    pub(crate) fn answer_circleci(
        &self,
        arguments: &[impl AsRef<OsStr>],
    ) -> io::Result<BoundedEnd> {
        let words: Vec<&str> = arguments
            .iter()
            .filter_map(|it| it.as_ref().to_str())
            .collect();
        let printed = match words.as_slice() {
            ["run", "list", options @ ..] => Some(self.run_list(options)),
            ["run", "get", id, options @ ..] => self.run_detail(id, options),
            _ => None,
        };
        let standard_output = printed
            .ok_or_else(|| io::Error::from(io::ErrorKind::Unsupported))?
            .into_bytes();
        Ok(BoundedEnd::Exited(ProgramOutput {
            exit: ProgramExit::Code(0),
            standard_output,
            standard_error: Vec::new(),
        }))
    }

    /// Every project's, as it cannot tell which repository a folder is of; of one
    /// branch, the limit is each repository's, the reader keeping its own.
    fn run_list(&self, options: &[&str]) -> String {
        let option = |name: &str| {
            let at = options.iter().position(|it| *it == name)?;
            options.get(at + 1).copied()
        };
        let branch = option("--branch");
        let limit = branch.and_then(|_| option("--limit")?.parse().ok());
        let mut taken: HashMap<String, usize> = HashMap::new();
        let listed = self.runs.iter().map(|it| &it.run).filter(|run| {
            if branch.is_some_and(|branch| branch != run.branch) {
                return false;
            }
            let count = taken.entry(repository_url(run).to_lowercase()).or_default();
            *count += 1;
            limit.is_none_or(|limit| *count <= limit)
        });
        Value::Array(listed.map(run_record).collect()).to_string()
    }

    fn run_detail(&self, id: &str, options: &[&str]) -> Option<String> {
        let found = self.runs.iter().find(|it| it.run.id == id)?;
        Some(match options.contains(&"--failure-report") {
            true => failure_report(found),
            false => {
                let workflows: Vec<Value> = found.workflows.iter().map(workflow_record).collect();
                json!({ "workflows": workflows }).to_string()
            }
        })
    }
}

fn repository_url(run: &CiRun) -> String {
    let repository = run.repository.as_ref();
    repository.map_or(String::new(), |it| {
        format!("https://github.com/{}/{}", it.owner, it.name)
    })
}

fn run_record(run: &CiRun) -> Value {
    let created_at = run.created_at.map(UtcTime::from_unix_seconds);
    json!({
        "id": run.id,
        "phase": phase_of(run),
        "current_outcome": outcome_of(run.status),
        "branch": run.branch,
        "revision": run.commit,
        "commit": { "subject": run.subject },
        "created_at": created_at.map(UtcTime::iso_8601),
        "repository_url": repository_url(run),
    })
}

fn workflow_record(workflow: &CiWorkflow) -> Value {
    let jobs = workflow.jobs.iter().map(
        |job| json!({ "id": job.id, "name": job.name, "current_outcome": outcome_of(job.status) }),
    );
    json!({
        "name": workflow.name,
        "current_outcome": outcome_of(workflow.status),
        "jobs": jobs.collect::<Vec<_>>(),
    })
}

fn phase_of(run: &CiRun) -> &'static str {
    match run.is_finished {
        true => "ended",
        false => "running",
    }
}

fn outcome_of(status: CiRunStatus) -> &'static str {
    match status {
        CiRunStatus::Passed => "succeeded",
        CiRunStatus::Failed => "failed",
        CiRunStatus::Running => "running",
        CiRunStatus::OnHold => "on_hold",
        CiRunStatus::Cancelled => "canceled",
        CiRunStatus::Unknown => "unknown",
    }
}

/// Those under no workflow first, as a heading holds for all after it.
fn failure_report(run: &StandInRun) -> String {
    let mut failures: Vec<&StandInFailure> = run.failures.iter().collect();
    failures.sort_by_key(|it| {
        (
            it.workflow.is_some(),
            it.workflow.is_some() || it.job.is_some(),
        )
    });
    let mut report = String::new();
    for failure in failures {
        if let Some(workflow) = &failure.workflow {
            report.push_str(&format!("{WORKFLOW_HEADING}{workflow}\n"));
        }
        if let Some(job) = &failure.job {
            report.push_str(&format!("{JOB_HEADING}{job}{EXECUTION_NOTE}0)\n"));
        }
        report.push_str(&failure.text);
        report.push('\n');
    }
    report
}
