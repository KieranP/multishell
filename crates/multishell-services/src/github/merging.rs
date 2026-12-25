//! A merge through `gh`: what the repository allows, and the writes themselves.

use std::io::ErrorKind;
use std::path::Path;
use std::time::Duration;

use multishell_subprocess::bounded_run::BoundedEnd;
use multishell_subprocess::program_exit::ProgramExit;
use serde::Deserialize;

use super::graphql::ask_of_pull_request;
use crate::pull_request_address::PullRequestAddress;
use crate::pull_request_merge::{MergeMessage, MergeMethod, MergeOptions, PullRequestWrite};
use crate::readings::ServiceReadFailure;
use crate::tool_runner::{InstalledTool, ToolAnswer};

const OPTIONS_QUERY: &str = "\
query($owner: String!, $name: String!, $number: Int!) {
  repository(owner: $owner, name: $name) {
    mergeCommitAllowed squashMergeAllowed rebaseMergeAllowed autoMergeAllowed
    viewerPermission viewerDefaultMergeMethod
    pullRequest(number: $number) {
      mergeHeadline: viewerMergeHeadlineText(mergeType: MERGE)
      mergeBody: viewerMergeBodyText(mergeType: MERGE)
      squashHeadline: viewerMergeHeadlineText(mergeType: SQUASH)
      squashBody: viewerMergeBodyText(mergeType: SQUASH)
    }
  }
}";
/// GitHub refuses a merge from these two roles; any other is left for it to judge.
const ROLES_THAT_CANNOT_MERGE: [&str; 2] = ["READ", "TRIAGE"];
/// How a start that ran nothing fails, past which a write may have been sent.
const NEVER_STARTED: [ErrorKind; 3] = [
    ErrorKind::NotFound,
    ErrorKind::PermissionDenied,
    ErrorKind::ArgumentListTooLong,
];
/// Failures before `gh` had a connection to send anything over.
const NEVER_CONNECTED_PHRASES: [&str; 2] = ["dial tcp", "tls handshake"];
const NO_REPOSITORY_TO_MERGE_IN: &str = "a stand-in pull request has no repository to merge in";
/// GitHub's own words for giving up partway, its timeout among the reasons.
const GAVE_UP_PHRASE: &str = "something went wrong while executing your query";

pub(crate) async fn merge_options(
    gh: &InstalledTool,
    runs_in: &Path,
    pull_request_url: &str,
) -> Result<MergeOptions, ServiceReadFailure> {
    if gh.stand_in().is_some() {
        let reason = NO_REPOSITORY_TO_MERGE_IN.to_owned();
        return Err(ServiceReadFailure::Said(reason));
    }
    let address = PullRequestAddress::parse(pull_request_url)?;
    let json = ask_of_pull_request(gh, runs_in, &address, OPTIONS_QUERY, None).await?;
    options_in(&json).ok_or(ServiceReadFailure::UnreadableAnswer)
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum WriteAnswer {
    Accepted,
    Refused { said: String, status: i32 },
    NotSent(ServiceReadFailure),
    Unanswered,
}

/// Run once: whatever comes of it, nothing here sends it again. A stand-in
/// takes it and changes nothing, its pull requests moving only as its list says.
pub(crate) async fn write(
    gh: &InstalledTool,
    runs_in: &Path,
    pull_request_url: &str,
    write: &PullRequestWrite,
    bound: Duration,
) -> WriteAnswer {
    if gh.stand_in().is_some() {
        return WriteAnswer::Accepted;
    }
    if let Err(failure) = PullRequestAddress::parse(pull_request_url) {
        return WriteAnswer::NotSent(failure);
    }
    let Some(arguments) = arguments_of(pull_request_url, write) else {
        return WriteAnswer::NotSent(ServiceReadFailure::UnreadableAnswer);
    };
    match gh.run(&arguments, runs_in, bound).await {
        Ok(BoundedEnd::Exited(output)) => {
            let exit = output.exit;
            answer_of(exit, &output.into())
        }
        Ok(BoundedEnd::TimedOut | BoundedEnd::Stopped) => WriteAnswer::Unanswered,
        Err(error) if NEVER_STARTED.contains(&error.kind()) => {
            WriteAnswer::NotSent(ServiceReadFailure::NotRun)
        }
        Err(_) => WriteAnswer::Unanswered,
    }
}

/// `None` for a merge of no head: `gh` takes a blank one for any.
fn arguments_of(pull_request_url: &str, write: &PullRequestWrite) -> Option<Vec<String>> {
    let mut arguments = vec![
        "pr".to_owned(),
        "merge".to_owned(),
        pull_request_url.to_owned(),
    ];
    match write {
        PullRequestWrite::CancelAutoMerge => arguments.push("--disable-auto".to_owned()),
        PullRequestWrite::Merge(merge) => {
            if merge.head_commit.trim().is_empty() {
                return None;
            }
            arguments.push(flag_of(merge.method).to_owned());
            // Each value is joined to its flag, as a subject may start with `-`.
            arguments.push(format!("--match-head-commit={}", merge.head_commit));
            if let Some(message) = &merge.message {
                arguments.push(format!("--subject={}", message.subject));
                arguments.push(format!("--body={}", message.body));
            }
            if merge.waits_for_checks {
                arguments.push("--auto".to_owned());
            }
        }
    }
    Some(arguments)
}

fn flag_of(method: MergeMethod) -> &'static str {
    match method {
        MergeMethod::Merge => "--merge",
        MergeMethod::Squash => "--squash",
        MergeMethod::Rebase => "--rebase",
    }
}

fn answer_of(exit: ProgramExit, answer: &ToolAnswer) -> WriteAnswer {
    if answer.succeeded {
        return WriteAnswer::Accepted;
    }
    let ProgramExit::Code(status) = exit else {
        return WriteAnswer::Unanswered;
    };
    let said = [&answer.error, &answer.output]
        .map(|it| it.trim())
        .into_iter()
        .find(|it| !it.is_empty())
        .unwrap_or_default();
    match says_the_answer_was_lost(said) {
        true => WriteAnswer::Unanswered,
        false => WriteAnswer::Refused {
            said: said.to_owned(),
            status,
        },
    }
}

/// A request that failed once it could have been sent, or a server error,
/// either of which GitHub may have merged behind.
fn says_the_answer_was_lost(said: &str) -> bool {
    let folded = said.to_lowercase();
    let is_server_error = folded
        .lines()
        .any(|line| line.starts_with("http 5") || line.starts_with("non-200 ok status code: 5"));
    let is_lost_request = folded.contains("post \"http")
        && !NEVER_CONNECTED_PHRASES.iter().any(|it| folded.contains(it));
    is_server_error || is_lost_request || folded.contains(GAVE_UP_PHRASE)
}

#[derive(Deserialize)]
struct Envelope {
    data: Option<Answer>,
}

#[derive(Deserialize)]
struct Answer {
    repository: Option<Repository>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Repository {
    merge_commit_allowed: Option<bool>,
    squash_merge_allowed: Option<bool>,
    rebase_merge_allowed: Option<bool>,
    auto_merge_allowed: Option<bool>,
    viewer_permission: Option<String>,
    viewer_default_merge_method: Option<String>,
    pull_request: Option<Messages>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Messages {
    merge_headline: Option<String>,
    merge_body: Option<String>,
    squash_headline: Option<String>,
    squash_body: Option<String>,
}

fn options_in(json: &[u8]) -> Option<MergeOptions> {
    let repository = serde_json::from_slice::<Envelope>(json)
        .ok()?
        .data?
        .repository?;
    let messages = repository.pull_request?;
    let methods: Vec<MergeMethod> = [
        (MergeMethod::Merge, repository.merge_commit_allowed),
        (MergeMethod::Squash, repository.squash_merge_allowed),
        (MergeMethod::Rebase, repository.rebase_merge_allowed),
    ]
    .into_iter()
    .filter(|(_, is_allowed)| *is_allowed == Some(true))
    .map(|(method, _)| method)
    .collect();
    let preferred = match repository.viewer_default_merge_method.as_deref() {
        Some("MERGE") => Some(MergeMethod::Merge),
        Some("SQUASH") => Some(MergeMethod::Squash),
        Some("REBASE") => Some(MergeMethod::Rebase),
        _ => None,
    };
    let default_method = preferred
        .filter(|it| methods.contains(it))
        .or_else(|| methods.first().copied())?;
    let message = |method, headline: Option<String>, body: Option<String>| {
        let message = MergeMessage {
            subject: headline?,
            body: body
                .unwrap_or_default()
                .replace("\r\n", "\n")
                .replace('\r', "\n"),
        };
        Some((method, message))
    };
    let role = repository.viewer_permission.as_deref();
    Some(MergeOptions {
        methods,
        default_method,
        messages: [
            message(
                MergeMethod::Merge,
                messages.merge_headline,
                messages.merge_body,
            ),
            message(
                MergeMethod::Squash,
                messages.squash_headline,
                messages.squash_body,
            ),
        ]
        .into_iter()
        .flatten()
        .collect(),
        allows_auto_merge: repository.auto_merge_allowed == Some(true),
        viewer_may_merge: role.is_none_or(|it| !ROLES_THAT_CANNOT_MERGE.contains(&it)),
    })
}
