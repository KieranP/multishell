//! Pull requests on GitHub, read through `gh`, which keeps the login and so
//! knows an Enterprise host among the repository's remotes.

pub(super) mod checks;
mod graphql;
pub(super) mod job_log;
pub(super) mod merging;
pub(super) mod repository_choice;
pub(super) mod review_threads;

use std::path::Path;

use multishell_core::shared::decoding::lossy_elements;
use multishell_core::shared::utc_time::UtcTime;
use multishell_daemon::RemoteRepository;
use serde::Deserialize;
use serde_json::Value;

use super::pull_request::{PullRequest, PullRequestBlocker, PullRequestReview, PullRequestState};
use super::readings::ServiceReadFailure;
use super::repository_address::GitHubAddress;
use super::tool_runner::{InstalledTool, first_line};

/// A login shell's `CLICOLOR_FORCE` outranks `NO_COLOR` and colours `--json`;
/// the update check writes a state file.
pub(crate) const QUIET_VARIABLES: &[(&str, &str)] = &[
    ("CLICOLOR_FORCE", "0"),
    ("GH_NO_UPDATE_NOTIFIER", "1"),
    ("GH_NO_EXTENSION_UPDATE_NOTIFIER", "1"),
    ("GH_PROMPT_DISABLED", "1"),
    ("GH_SPINNER_DISABLED", "1"),
    ("NO_COLOR", "1"),
];

/// The newest, open or not; a branch whose own are older is asked alone.
const LIST_LIMIT: &str = "100";
const BRANCH_LIST_LIMIT: &str = "10";
const FIELDS: &str = "number,title,url,state,isDraft,reviewDecision,mergeStateStatus,mergeable,\
    autoMergeRequest,headRefName,headRefOid,headRepository,headRepositoryOwner,baseRefName,\
    updatedAt";
/// GitHub merges these at a click. UNSTABLE also merges, but past a failing
/// check, so it is not called ready.
const READY_MERGE_STATES: [&str; 2] = ["CLEAN", "HAS_HOOKS"];
/// `gh` resolves the repository from the remotes before any network call.
const NOT_HOSTED_PHRASES: [&str; 3] = [
    "none of the git remotes configured for this repository point to a known github host",
    "no git remotes found",
    "not a git repository",
];
const LOGGED_OUT_PHRASES: [&str; 3] = ["gh auth login", "not logged in", "authentication required"];

pub(crate) fn says_logged_out(said: &str) -> bool {
    let folded = said.to_lowercase();
    LOGGED_OUT_PHRASES.iter().any(|it| folded.contains(it))
}

pub(super) fn failure_in(said: &str) -> ServiceReadFailure {
    let folded = said.to_lowercase();
    if NOT_HOSTED_PHRASES.iter().any(|it| folded.contains(it)) {
        ServiceReadFailure::NotHosted
    } else if says_logged_out(said) {
        ServiceReadFailure::LoggedOut
    } else {
        ServiceReadFailure::Said(first_line(said))
    }
}

pub(super) async fn pull_requests(
    gh: &InstalledTool,
    repository: &GitHubAddress,
) -> Result<Vec<PullRequest>, ServiceReadFailure> {
    if let Some(stand_in) = gh.stand_in() {
        return Ok(stand_in.pull_requests());
    }
    list(gh, repository, &["--limit", LIST_LIMIT]).await
}

/// `--head` matches the branch's name in any repository, a fork's too.
pub(super) async fn pull_requests_headed_by(
    gh: &InstalledTool,
    repository: &GitHubAddress,
    branch: &str,
) -> Result<Vec<PullRequest>, ServiceReadFailure> {
    if let Some(stand_in) = gh.stand_in() {
        let mut pull_requests = stand_in.pull_requests();
        pull_requests.retain(|it| it.head_branch == branch);
        return Ok(pull_requests);
    }
    list(
        gh,
        repository,
        &["--head", branch, "--limit", BRANCH_LIST_LIMIT],
    )
    .await
}

async fn list(
    gh: &InstalledTool,
    repository: &GitHubAddress,
    filter: &[&str],
) -> Result<Vec<PullRequest>, ServiceReadFailure> {
    let arguments = [
        &["pr", "list", "--state", "all"],
        filter,
        &["--json", FIELDS],
    ]
    .concat();
    let arguments = repository.gh_arguments(&arguments)?;
    pull_requests_in(&gh.read(&arguments, &repository.runs_in).await?)
}

/// `gh` follows GitHub's redirect from a renamed or moved repository's old URL.
pub(super) async fn repository_named_by(
    gh: &InstalledTool,
    runs_in: &Path,
    remote_url: &str,
) -> Result<RemoteRepository, ServiceReadFailure> {
    if gh.stand_in().is_some() {
        return RemoteRepository::from_remote_url(remote_url).ok_or(ServiceReadFailure::NotHosted);
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Answer {
        name_with_owner: String,
    }
    let arguments = ["repo", "view", remote_url, "--json", "nameWithOwner"];
    let json = gh.read(&arguments, runs_in).await?;
    serde_json::from_slice::<Answer>(&json)
        .ok()
        .and_then(|it| RemoteRepository::from_owner_and_name(&it.name_with_owner))
        .ok_or(ServiceReadFailure::UnreadableAnswer)
}

/// A record that does not name what the row needs costs itself alone; output
/// that is not a JSON array fails the read.
fn pull_requests_in(json: &[u8]) -> Result<Vec<PullRequest>, ServiceReadFailure> {
    let answer: Vec<Value> =
        serde_json::from_slice(json).map_err(|_| ServiceReadFailure::UnreadableAnswer)?;
    Ok(lossy_elements::<Record>(Value::Array(answer))
        .into_iter()
        .filter_map(Record::into_pull_request)
        .collect())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    number: u64,
    title: String,
    url: String,
    state: String,
    is_draft: Option<bool>,
    review_decision: Option<String>,
    merge_state_status: Option<String>,
    mergeable: Option<String>,
    /// `null` while auto-merge is off; its contents are not read.
    auto_merge_request: Option<Value>,
    head_ref_name: String,
    head_ref_oid: String,
    head_repository: HeadRepository,
    head_repository_owner: HeadOwner,
    base_ref_name: String,
    updated_at: String,
}

#[derive(Deserialize)]
struct HeadRepository {
    name: String,
}

#[derive(Deserialize)]
struct HeadOwner {
    login: String,
}

impl Record {
    fn into_pull_request(self) -> Option<PullRequest> {
        let state = match self.state.as_str() {
            "OPEN" if self.is_draft == Some(true) => PullRequestState::Draft,
            "OPEN" => PullRequestState::Open,
            "CLOSED" => PullRequestState::Closed,
            "MERGED" => PullRequestState::Merged,
            _ => return None,
        };
        let review = match self.review_decision.as_deref() {
            Some("APPROVED") => PullRequestReview::Approved,
            Some("CHANGES_REQUESTED") => PullRequestReview::ChangesRequested,
            Some("REVIEW_REQUIRED") => PullRequestReview::Required,
            _ => PullRequestReview::NotRequired,
        };
        let blocker = self.blocker();
        let is_ready_to_merge = state == PullRequestState::Open
            && blocker.is_none()
            && self
                .merge_state_status
                .as_deref()
                .is_some_and(|it| READY_MERGE_STATES.contains(&it));
        Some(PullRequest {
            updated_at: UtcTime::parse_iso_8601(&self.updated_at)?.unix_seconds(),
            number: self.number,
            title: self.title,
            url: self.url,
            state,
            review,
            blocker,
            has_conflict_answer: blocker == Some(PullRequestBlocker::Conflicts)
                || self.mergeable.as_deref() != Some("UNKNOWN"),
            auto_merges_when_ready: self.auto_merge_request.is_some(),
            is_ready_to_merge,
            head_branch: self.head_ref_name,
            head_commit: self.head_ref_oid,
            head_repository: RemoteRepository {
                owner: self.head_repository_owner.login,
                name: self.head_repository.name,
            },
            base_branch: self.base_ref_name,
        })
    }

    /// GitHub works the merge state out lazily and answers `UNKNOWN` until it
    /// has, so a conflict is taken from either field.
    fn blocker(&self) -> Option<PullRequestBlocker> {
        let state = self.merge_state_status.as_deref();
        if self.mergeable.as_deref() == Some("CONFLICTING") || state == Some("DIRTY") {
            return Some(PullRequestBlocker::Conflicts);
        }
        match state {
            Some("BEHIND") => Some(PullRequestBlocker::BehindBase),
            Some("BLOCKED") => Some(PullRequestBlocker::Blocked),
            _ => None,
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    const MERGED: &str = r#"[{"autoMergeRequest":null,"baseRefName":"main","headRefName":"more-highlighting","headRefOid":"b315c8c4fa48dea06f0c9f19388c0bd949879949","headRepository":{"id":"R_1","name":"app","nameWithOwner":"octocat/app"},"headRepositoryOwner":{"id":"U_1","name":"Octo Cat","login":"octocat"},"isCrossRepository":false,"isDraft":false,"mergeStateStatus":"UNKNOWN","mergeable":"UNKNOWN","mergedAt":"2026-10-22T06:25:46Z","number":3,"reviewDecision":"","state":"MERGED","title":"Highlight Svelte","updatedAt":"2026-10-22T06:25:49Z","url":"https://github.com/octocat/app/pull/3"}]"#;

    /// One record of `gh pr list`'s shape, `fields` laid over an open one.
    pub(crate) fn record(number: u64, fields: &Value) -> Value {
        let mut record = serde_json::json!({
            "autoMergeRequest": null,
            "baseRefName": "main",
            "headRefName": "feat",
            "headRefOid": "abc123",
            "headRepository": {"name": "app"},
            "headRepositoryOwner": {"login": "octocat"},
            "isDraft": false,
            "mergeStateStatus": "CLEAN",
            "mergeable": "MERGEABLE",
            "number": number,
            "reviewDecision": "",
            "state": "OPEN",
            "title": format!("Pull request {number}"),
            "updatedAt": "2026-10-20T01:00:00Z",
            "url": format!("https://github.com/octocat/app/pull/{number}"),
        });
        for (name, value) in fields.as_object().unwrap() {
            record[name] = value.clone();
        }
        record
    }

    fn read(fields: Value) -> PullRequest {
        let json = Value::Array(vec![record(7, &fields)]).to_string();
        pull_requests_in(json.as_bytes()).unwrap().remove(0)
    }

    #[test]
    fn a_merged_pull_request_reads_as_gh_prints_it() {
        let read = pull_requests_in(MERGED.as_bytes()).unwrap();

        assert_eq!(
            read,
            [PullRequest {
                number: 3,
                title: "Highlight Svelte".to_owned(),
                url: "https://github.com/octocat/app/pull/3".to_owned(),
                state: PullRequestState::Merged,
                review: PullRequestReview::NotRequired,
                blocker: None,
                has_conflict_answer: false,
                auto_merges_when_ready: false,
                is_ready_to_merge: false,
                head_branch: "more-highlighting".to_owned(),
                head_commit: "b315c8c4fa48dea06f0c9f19388c0bd949879949".to_owned(),
                head_repository: RemoteRepository {
                    owner: "octocat".to_owned(),
                    name: "app".to_owned(),
                },
                base_branch: "main".to_owned(),
                updated_at: 1_792_650_349,
            }]
        );
    }

    #[test]
    fn an_open_pull_request_says_its_review_its_blocker_and_auto_merge() {
        use serde_json::json;
        let behind = read(json!({
            "reviewDecision": "REVIEW_REQUIRED",
            "mergeStateStatus": "BEHIND",
            "autoMergeRequest": {"mergeMethod": "SQUASH"},
        }));
        assert_eq!(behind.state, PullRequestState::Open);
        assert_eq!(behind.review, PullRequestReview::Required);
        assert_eq!(behind.blocker, Some(PullRequestBlocker::BehindBase));
        assert!(behind.auto_merges_when_ready && !behind.is_ready_to_merge);

        let blocked = read(json!({
            "reviewDecision": "CHANGES_REQUESTED",
            "mergeStateStatus": "BLOCKED",
        }));
        assert_eq!(blocked.review, PullRequestReview::ChangesRequested);
        assert_eq!(blocked.blocker, Some(PullRequestBlocker::Blocked));
        assert_eq!(
            read(json!({"isDraft": true})).state,
            PullRequestState::Draft
        );
        assert_eq!(
            read(json!({"state": "CLOSED"})).state,
            PullRequestState::Closed
        );
    }

    #[test]
    fn a_conflict_is_taken_from_either_field_and_one_not_looked_for_is_not_answered() {
        use serde_json::json;
        for fields in [
            json!({"mergeable": "CONFLICTING", "mergeStateStatus": "UNKNOWN"}),
            json!({"mergeable": "UNKNOWN", "mergeStateStatus": "DIRTY"}),
            json!({"mergeable": "CONFLICTING", "mergeStateStatus": "CLEAN"}),
        ] {
            let read = read(fields);
            assert_eq!(read.blocker, Some(PullRequestBlocker::Conflicts));
            assert!(read.has_conflict_answer && !read.is_ready_to_merge);
        }
        let unlooked = read(json!({"mergeable": "UNKNOWN", "mergeStateStatus": "UNKNOWN"}));
        assert_eq!(unlooked.blocker, None);
        assert!(!unlooked.has_conflict_answer);
    }

    #[test]
    fn only_an_open_pull_request_github_calls_clean_is_ready_to_merge() {
        use serde_json::json;
        for (state, is_draft, is_ready) in [
            ("CLEAN", false, true),
            ("HAS_HOOKS", false, true),
            ("CLEAN", true, false),
            ("UNSTABLE", false, false),
            ("BLOCKED", false, false),
            ("UNKNOWN", false, false),
        ] {
            let read = read(json!({"mergeStateStatus": state, "isDraft": is_draft}));
            assert_eq!(read.is_ready_to_merge, is_ready, "{state} {is_draft}");
        }
        assert!(!read(json!({"state": "MERGED"})).is_ready_to_merge);
    }

    #[test]
    fn a_record_missing_a_field_or_naming_an_unknown_state_costs_itself_alone() {
        use serde_json::json;
        let list = json!([
            record(1, &json!({})),
            record(2, &json!({"state": "QUEUED"})),
            {"number": "three"},
            record(4, &json!({})),
        ]);
        let numbers: Vec<u64> = pull_requests_in(list.to_string().as_bytes())
            .unwrap()
            .iter()
            .map(|it| it.number)
            .collect();
        assert_eq!(numbers, [1, 4]);
        assert_eq!(
            pull_requests_in(b"Welcome to GitHub CLI!"),
            Err(ServiceReadFailure::UnreadableAnswer)
        );
    }

    #[test]
    fn a_failed_call_says_whether_the_repository_or_the_login_is_missing() {
        assert_eq!(
            failure_in(
                "none of the git remotes configured for this repository point to a known GitHub host. To tell gh about a new GitHub host, please use `gh auth login`"
            ),
            ServiceReadFailure::NotHosted
        );
        assert_eq!(
            failure_in("To get started with GitHub CLI, please run:  gh auth login"),
            ServiceReadFailure::LoggedOut
        );
        assert_eq!(
            failure_in("\nerror connecting to api.github.com\ncheck your internet"),
            ServiceReadFailure::Said("error connecting to api.github.com".to_owned())
        );
    }
}
