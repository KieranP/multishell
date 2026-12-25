//! A pull request's checks as `gh pr checks` lists them, and the head they are of.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use multishell_core::shared::decoding::lossy_elements;
use multishell_subprocess::program_output::ProgramOutput;
use serde::Deserialize;
use serde_json::Value;

use super::job_log::Job;
use crate::ci_run::CiRunStatus;
use crate::pull_request::PullRequest;
use crate::pull_request_address::PullRequestAddress;
use crate::pull_request_checks::PullRequestCheck;
use crate::readings::ServiceReadFailure;
use crate::tool_runner::InstalledTool;

const FIELDS: &str = "name,workflow,bucket,link";
const NO_CHECKS_PHRASES: [&str; 2] = ["no checks reported", "no required checks reported"];

/// What a rerun keeps, and what `--required` names a check by.
type CheckKey = (Option<String>, String);

/// The checks, then the head, which is the one they are of unless a push came
/// before the second answer.
pub(crate) async fn checks_then_head(
    gh: &InstalledTool,
    runs_in: &Path,
    pull_request: &PullRequest,
) -> Result<(Vec<PullRequestCheck>, String), ServiceReadFailure> {
    let checks = checks(gh, runs_in, pull_request).await?;
    let head = head_commit(gh, runs_in, pull_request).await?;
    Ok((checks, head))
}

/// Two calls, `--required` being the only way `gh` says which are.
async fn checks(
    gh: &InstalledTool,
    runs_in: &Path,
    pull_request: &PullRequest,
) -> Result<Vec<PullRequestCheck>, ServiceReadFailure> {
    if let Some(stand_in) = gh.stand_in() {
        return Ok(stand_in.checks_of(pull_request));
    }
    let url = pull_request.url.as_str();
    let every = ["pr", "checks", url, "--json", FIELDS];
    let only_required = ["pr", "checks", url, "--required", "--json", FIELDS];
    let (every, required) = tokio::join!(
        gh.read_where(&every, runs_in, list_printed),
        gh.read_where(&only_required, runs_in, list_printed),
    );
    let required = records_in(&required?)?
        .iter()
        .filter_map(Record::key)
        .collect();
    let records = records_in(&every?)?;
    let address = PullRequestAddress::parse(url)?;
    Ok(newest_of_each(records, &required, &address))
}

/// The commit it heads now, which a push since the list was read has moved.
async fn head_commit(
    gh: &InstalledTool,
    runs_in: &Path,
    pull_request: &PullRequest,
) -> Result<String, ServiceReadFailure> {
    if gh.stand_in().is_some() {
        return Ok(pull_request.head_commit.clone());
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Answer {
        head_ref_oid: String,
    }
    let asked = ["pr", "view", &pull_request.url, "--json", "headRefOid"];
    let json = gh.read(&asked, runs_in).await?;
    serde_json::from_slice::<Answer>(&json)
        .map(|it| it.head_ref_oid)
        .map_err(|_| ServiceReadFailure::UnreadableAnswer)
}

/// `gh` exits 1 for a failing check and 8 for a pending one, its list printed
/// either way, and 1 with no list where there are no checks.
fn list_printed(output: &ProgramOutput) -> Option<Vec<u8>> {
    let printed = output.standard_output.trim_ascii_start();
    if output.succeeded() || printed.starts_with(b"[") {
        return Some(output.standard_output.clone());
    }
    let said = String::from_utf8_lossy(&output.standard_error);
    let says_none = NO_CHECKS_PHRASES.iter().any(|it| said.contains(it));
    says_none.then(|| b"[]".to_vec())
}

#[derive(Deserialize)]
struct Record {
    name: Option<String>,
    workflow: Option<String>,
    /// `gh`'s own sorting of the state.
    bucket: Option<String>,
    link: Option<String>,
}

fn records_in(json: &[u8]) -> Result<Vec<Record>, ServiceReadFailure> {
    let answer: Vec<Value> =
        serde_json::from_slice(json).map_err(|_| ServiceReadFailure::UnreadableAnswer)?;
    Ok(lossy_elements(Value::Array(answer)))
}

impl Record {
    fn workflow(&self) -> Option<String> {
        let workflow = self.workflow.as_deref().map(str::trim);
        workflow.filter(|it| !it.is_empty()).map(str::to_owned)
    }

    fn key(&self) -> Option<CheckKey> {
        Some((self.workflow(), self.name.clone()?))
    }

    /// A rerun's job has the higher one in its link, `.../job/119668904437`.
    fn job_number(&self) -> u64 {
        let link = self.link.as_deref().unwrap_or_default();
        let path = link.split(['?', '#']).next().unwrap_or_default();
        let last = path.trim_end_matches('/').rsplit('/').next();
        last.and_then(|it| it.parse().ok()).unwrap_or_default()
    }

    fn into_check(
        self,
        is_required: bool,
        pull_request: &PullRequestAddress,
    ) -> Option<PullRequestCheck> {
        let status = match self.bucket.as_deref()? {
            "pass" => CiRunStatus::Passed,
            "fail" => CiRunStatus::Failed,
            "pending" => CiRunStatus::Running,
            "skipping" | "cancel" => CiRunStatus::Cancelled,
            _ => return None,
        };
        Some(PullRequestCheck {
            workflow: self.workflow(),
            status,
            is_required,
            is_skipped: self.bucket.as_deref() == Some("skipping"),
            has_log: self
                .link
                .as_deref()
                .is_some_and(|it| Job::at(it, &pull_request.host).is_some()),
            link: self.link,
            name: self.name?,
        })
    }
}

/// `gh` lists a rerun beside the run it replaced.
fn newest_of_each(
    records: Vec<Record>,
    required: &HashSet<CheckKey>,
    pull_request: &PullRequestAddress,
) -> Vec<PullRequestCheck> {
    let mut places: HashMap<CheckKey, usize> = HashMap::new();
    let mut newest: Vec<(CheckKey, Record)> = Vec::new();
    for record in records {
        let Some(key) = record.key() else { continue };
        match places.get(&key).and_then(|it| newest.get_mut(*it)) {
            Some((_, kept)) if kept.job_number() >= record.job_number() => {}
            Some((_, kept)) => *kept = record,
            None => {
                places.insert(key.clone(), newest.len());
                newest.push((key, record));
            }
        }
    }
    newest
        .into_iter()
        .filter_map(|(key, record)| record.into_check(required.contains(&key), pull_request))
        .collect()
}

#[cfg(test)]
mod tests {
    use multishell_subprocess::program_exit::ProgramExit;
    use serde_json::json;

    use super::*;

    fn read(records: &Value, required: &Value) -> Vec<PullRequestCheck> {
        let required = records_in(required.to_string().as_bytes()).unwrap();
        let required = required.iter().filter_map(Record::key).collect();
        let records = records_in(records.to_string().as_bytes()).unwrap();
        let address = PullRequestAddress::parse("https://github.com/octocat/app/pull/7");
        newest_of_each(records, &required, &address.unwrap())
    }

    #[test]
    fn a_rerun_is_listed_once_as_its_newest_job_in_the_first_ones_place() {
        let job =
            |number: u64| format!("https://github.com/octocat/app/actions/runs/1/job/{number}");
        let listed = read(
            &json!([
                {"name": "build", "workflow": "CI", "bucket": "fail", "link": job(11)},
                {"name": "lint", "workflow": "CI", "bucket": "pass", "link": job(12)},
                {"name": "build", "workflow": "CI", "bucket": "pass", "link": job(90)},
                {"name": "lint", "workflow": "CI", "bucket": "fail", "link": job(9)},
                {"name": "build", "workflow": "", "bucket": "pending", "link": ""},
            ]),
            &json!([{"name": "build", "workflow": "CI"}]),
        );

        let said: Vec<_> = listed
            .iter()
            .map(|it| {
                (
                    it.workflow.as_deref(),
                    it.name.as_str(),
                    it.status,
                    it.is_required,
                )
            })
            .collect();
        assert_eq!(
            said,
            [
                (Some("CI"), "build", CiRunStatus::Passed, true),
                (Some("CI"), "lint", CiRunStatus::Passed, false),
                (None, "build", CiRunStatus::Running, false),
            ]
        );
    }

    #[test]
    fn a_check_has_a_log_where_it_is_an_actions_job_of_the_pull_requests_host() {
        let listed = read(
            &json!([
                {"name": "a", "bucket": "fail",
                 "link": "https://github.com/octocat/app/actions/runs/1/job/2"},
                {"name": "b", "bucket": "fail", "link": "https://circleci.com/gh/octocat/app/1"},
                {"name": "c", "bucket": "fail"},
            ]),
            &json!([]),
        );

        let with_logs: Vec<bool> = listed.iter().map(|it| it.has_log).collect();
        assert_eq!(with_logs, [true, false, false]);
    }

    #[test]
    fn a_skipped_check_reads_as_cancelled_and_is_told_from_one_stopped() {
        let listed = read(
            &json!([
                {"name": "a", "bucket": "skipping"},
                {"name": "b", "bucket": "cancel"},
                {"name": "c", "bucket": "unheard of"},
            ]),
            &json!([{"name": "a"}, {"name": "b"}]),
        );

        assert_eq!(listed.len(), 2);
        assert!(listed.iter().all(|it| it.status == CiRunStatus::Cancelled));
        assert!(!listed[0].fails_as_required() && listed[1].fails_as_required());
    }

    #[test]
    fn a_list_counts_whatever_the_exit_and_no_checks_is_an_empty_one() {
        let printed = |output: &str, error: &str| {
            list_printed(&ProgramOutput {
                standard_output: output.into(),
                standard_error: error.into(),
                exit: ProgramExit::Code(1),
            })
        };

        assert_eq!(printed("[{}]", "").unwrap(), b"[{}]");
        for said in NO_CHECKS_PHRASES {
            assert_eq!(
                printed("", &format!("{said} on the 'feat' branch")).unwrap(),
                b"[]"
            );
        }
        assert_eq!(printed("", "error connecting to api.github.com"), None);
    }
}
