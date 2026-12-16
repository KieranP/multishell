//! A stand-in's JSON, keyed as the domain types name their fields, with the words
//! `worktrees show` prints. One key or value it cannot read refuses all of it.

use std::cmp::Reverse;

use multishell_core::shared::utc_time::UtcTime;
use serde_json::{Map, Value};

use super::{
    ServiceStandIn, ServiceStandInUnreadable, StandInCheck, StandInFailure, StandInPullRequest,
    StandInRun, are_one,
};
use crate::services::ci_run::{CiJob, CiRun, CiRunStatus, CiWorkflow};
use crate::services::pull_request::{
    PullRequest, PullRequestBlocker, PullRequestReview, PullRequestState,
};
use crate::services::pull_request_checks::PullRequestCheck;
use crate::services::remote_repository::RemoteRepository;
use crate::services::review_threads::{ReviewThread, ThreadComment};

type Parsed<T> = Result<T, ServiceStandInUnreadable>;

const USUAL_BASE: &str = "main";

pub(super) fn stand_in_of(json: &str) -> Parsed<ServiceStandIn> {
    let value: Value = serde_json::from_str(json)
        .map_err(|error| ServiceStandInUnreadable(format!("not JSON: {error}")))?;
    let top = Record::of(&value, String::new(), &["pullRequests", "ciRuns"])?;
    let mut runs = top.each("ciRuns", RUN_KEYS, run)?;
    for (index, it) in runs.iter().enumerate() {
        if runs[..index].iter().any(|seen| seen.run.id == it.run.id) {
            let reason = format!("run {} is given twice", it.run.id);
            return Err(unreadable(&format!("ciRuns.{index}.id"), &reason));
        }
    }
    let mut pull_requests = top.each("pullRequests", PULL_REQUEST_KEYS, pull_request)?;
    for (index, it) in pull_requests.iter().enumerate() {
        let (seen, it) = (&pull_requests[..index], &it.pull_request);
        if seen.iter().any(|seen| are_one(&seen.pull_request, it)) {
            let reason = format!("#{} into {} is given twice", it.number, it.base_branch);
            return Err(unreadable(&format!("pullRequests.{index}.number"), &reason));
        }
    }
    runs.sort_by_key(|it| Reverse(it.run.created_at));
    pull_requests.sort_by_key(|it| Reverse(it.pull_request.updated_at));
    Ok(ServiceStandIn {
        pull_requests,
        runs,
    })
}

const PULL_REQUEST_KEYS: &[&str] = &[
    "number",
    "title",
    "url",
    "state",
    "review",
    "blocker",
    "autoMergesWhenReady",
    "isReadyToMerge",
    "headBranch",
    "headCommit",
    "headRepository",
    "baseBranch",
    "updatedAt",
    "checks",
    "threads",
];

fn pull_request(record: &Record) -> Parsed<StandInPullRequest> {
    let number = record.required("number", number)?;
    let head_repository = record.required("headRepository", repository)?;
    let RemoteRepository { owner, name } = &head_repository;
    let page = format!("https://github.com/{owner}/{name}/pull/{number}");
    let pull_request = PullRequest {
        number,
        title: record.required("title", text)?,
        url: record.optional("url", link)?.unwrap_or(page),
        state: record.required("state", |it| {
            one_of(&PullRequestState::ALL, PullRequestState::word, it)
        })?,
        review: record
            .optional("review", |it| {
                one_of(&PullRequestReview::ALL, PullRequestReview::word, it)
            })?
            .unwrap_or(PullRequestReview::NotRequired),
        blocker: record.optional("blocker", |it| {
            one_of(&PullRequestBlocker::ALL, PullRequestBlocker::word, it)
        })?,
        has_conflict_answer: true,
        auto_merges_when_ready: record
            .optional("autoMergesWhenReady", flag)?
            .unwrap_or_default(),
        is_ready_to_merge: record.optional("isReadyToMerge", flag)?.unwrap_or_default(),
        head_branch: record.required("headBranch", text)?,
        head_commit: record.required("headCommit", text)?,
        head_repository,
        base_branch: record
            .optional("baseBranch", text)?
            .unwrap_or_else(|| USUAL_BASE.to_owned()),
        // Undated is the oldest, which only orders them.
        updated_at: record.optional("updatedAt", date)?.unwrap_or_default(),
    };
    Ok(StandInPullRequest {
        pull_request,
        checks: record.each("checks", CHECK_KEYS, check)?,
        threads: record.each("threads", THREAD_KEYS, thread)?,
    })
}

const CHECK_KEYS: &[&str] = &["name", "workflow", "status", "isRequired", "link", "log"];

fn check(record: &Record) -> Parsed<StandInCheck> {
    let log = record.optional("log", text)?;
    let check = PullRequestCheck {
        name: record.required("name", text)?,
        workflow: record.optional("workflow", text)?,
        status: record.required("status", |it| {
            one_of(&CiRunStatus::ALL, CiRunStatus::word, it)
        })?,
        is_required: record.optional("isRequired", flag)?.unwrap_or_default(),
        link: record.optional("link", link)?,
        is_skipped: false,
        has_log: log.is_some(),
    };
    Ok(StandInCheck { check, log })
}

const THREAD_KEYS: &[&str] = &[
    "id",
    "path",
    "line",
    "originalLine",
    "isOutdated",
    "diffHunk",
    "comments",
];

/// Nothing renders a stand-in's markup, so the page shows its comment as written.
fn thread(record: &Record) -> Parsed<ReviewThread> {
    record.required("comments", Ok)?;
    let comments = record.each("comments", &["id", "author", "body", "url"], comment)?;
    let mut comments = comments.into_iter();
    let Some(first) = comments.next() else {
        let reason = "a thread holds at least its first comment";
        return Err(unreadable(&record.path_of("comments"), reason));
    };
    Ok(ReviewThread {
        id: record.required("id", text)?,
        path: record.required("path", text)?,
        line: record.optional("line", number)?,
        original_line: record.optional("originalLine", number)?,
        is_outdated: record.optional("isOutdated", flag)?.unwrap_or_default(),
        diff_hunk: record.optional("diffHunk", text)?.unwrap_or_default(),
        text: first.body.clone(),
        first,
        replies: comments.collect(),
    })
}

fn comment(record: &Record) -> Parsed<ThreadComment> {
    Ok(ThreadComment {
        id: record.required("id", text)?,
        author: record.optional("author", text)?,
        body: record.required("body", text)?,
        url: record.optional("url", link)?,
    })
}

const RUN_KEYS: &[&str] = &[
    "id",
    "branch",
    "commit",
    "subject",
    "status",
    "isFinished",
    "createdAt",
    "repository",
    "workflows",
    "failures",
];

fn run(record: &Record) -> Parsed<StandInRun> {
    let status = record.required("status", |it| {
        one_of(&CiRunStatus::ALL, CiRunStatus::word, it)
    })?;
    let is_settled = !matches!(status, CiRunStatus::Running | CiRunStatus::OnHold);
    let run = CiRun {
        id: record.required("id", text)?,
        branch: record.required("branch", text)?,
        commit: record.required("commit", text)?,
        subject: record.optional("subject", text)?,
        status,
        is_finished: record.optional("isFinished", flag)?.unwrap_or(is_settled),
        created_at: record.optional("createdAt", date)?,
        repository: record.optional("repository", repository)?,
    };
    Ok(StandInRun {
        run,
        workflows: record.each("workflows", &["name", "status", "jobs"], workflow)?,
        failures: record.each("failures", &["workflow", "job", "text"], failure)?,
    })
}

fn workflow(record: &Record) -> Parsed<CiWorkflow> {
    Ok(CiWorkflow {
        name: record.required("name", text)?,
        status: record.required("status", |it| {
            one_of(&CiRunStatus::ALL, CiRunStatus::word, it)
        })?,
        jobs: record.each("jobs", &["id", "name", "status"], job)?,
    })
}

fn job(record: &Record) -> Parsed<CiJob> {
    Ok(CiJob {
        id: record.optional("id", text)?,
        name: record.required("name", text)?,
        status: record.required("status", |it| {
            one_of(&CiRunStatus::ALL, CiRunStatus::word, it)
        })?,
    })
}

fn failure(record: &Record) -> Parsed<StandInFailure> {
    Ok(StandInFailure {
        workflow: record.optional("workflow", text)?,
        job: record.optional("job", text)?,
        text: record.required("text", text)?,
    })
}

fn unreadable(path: &str, reason: &str) -> ServiceStandInUnreadable {
    ServiceStandInUnreadable(match path {
        "" => reason.to_owned(),
        path => format!("at {path}: {reason}"),
    })
}

/// One object of the JSON, and where it is: `ciRuns.1`.
struct Record<'a> {
    values: &'a Map<String, Value>,
    path: String,
}

impl<'a> Record<'a> {
    /// A key nothing reads, a typo among them, refuses it.
    fn of(value: &'a Value, path: String, keys: &[&str]) -> Parsed<Record<'a>> {
        let Value::Object(values) = value else {
            return Err(unreadable(&path, "expected an object"));
        };
        let record = Record { values, path };
        match values.keys().find(|key| !keys.contains(&key.as_str())) {
            Some(unknown) => {
                let reason = format!("no stand-in field is named {unknown}");
                Err(unreadable(&record.path_of(unknown), &reason))
            }
            None => Ok(record),
        }
    }

    fn path_of(&self, key: &str) -> String {
        match self.path.as_str() {
            "" => key.to_owned(),
            path => format!("{path}.{key}"),
        }
    }

    /// `None` where the key is missing or `null`.
    fn optional<T>(
        &self,
        key: &str,
        read: impl FnOnce(&'a Value) -> Result<T, String>,
    ) -> Parsed<Option<T>> {
        let value = self.values.get(key).filter(|it| !it.is_null());
        value
            .map(read)
            .transpose()
            .map_err(|reason| unreadable(&self.path_of(key), &reason))
    }

    fn required<T>(
        &self,
        key: &str,
        read: impl FnOnce(&'a Value) -> Result<T, String>,
    ) -> Parsed<T> {
        self.optional(key, read)?
            .ok_or_else(|| unreadable(&self.path_of(key), &format!("{key} is missing")))
    }

    /// Each object of the list at `key`, none where it is missing.
    fn each<T>(
        &self,
        key: &str,
        keys: &[&str],
        read: impl Fn(&Record) -> Parsed<T>,
    ) -> Parsed<Vec<T>> {
        let list = self.optional(key, |it| it.as_array().ok_or("expected a list".to_owned()))?;
        let items = list.into_iter().flatten().enumerate();
        items
            .map(|(index, item)| {
                let path = format!("{}.{index}", self.path_of(key));
                read(&Record::of(item, path, keys)?)
            })
            .collect()
    }
}

fn text(value: &Value) -> Result<String, String> {
    let text = value.as_str().ok_or("expected a string")?;
    Ok(text.to_owned())
}

fn number(value: &Value) -> Result<u64, String> {
    Ok(value.as_u64().ok_or("expected a whole number")?)
}

fn flag(value: &Value) -> Result<bool, String> {
    Ok(value.as_bool().ok_or("expected true or false")?)
}

fn link(value: &Value) -> Result<String, String> {
    match text(value)? {
        blank if blank.trim().is_empty() => Err("expected a URL".to_owned()),
        link => Ok(link),
    }
}

/// In seconds since the epoch.
fn date(value: &Value) -> Result<u64, String> {
    let text = text(value)?;
    let date = UtcTime::parse_iso_8601(&text).ok_or(format!("{text} is not an ISO 8601 date"))?;
    Ok(date.unix_seconds())
}

fn one_of<T: Copy>(all: &[T], word: fn(T) -> &'static str, value: &Value) -> Result<T, String> {
    let given = text(value)?;
    let found = all.iter().find(|it| word(**it) == given);
    found.copied().ok_or_else(|| {
        let known: Vec<&str> = all.iter().map(|it| word(*it)).collect();
        format!("{given} is not one of {}", known.join(", "))
    })
}

/// A remote's URL or `owner/name`, not a path, relative or not, or a file's URL.
fn repository(value: &Value) -> Result<RemoteRepository, String> {
    let text = text(value)?;
    let is_owner_and_name =
        !text.contains(':') && text.split('/').all(|it| !matches!(it, "" | "." | ".."));
    RemoteRepository::from_remote_url(&text)
        .or_else(|| {
            is_owner_and_name
                .then(|| RemoteRepository::from_owner_and_name(&text))
                .flatten()
        })
        .ok_or(format!("{text} names no owner/name"))
}
