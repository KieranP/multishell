//! A pull request's unresolved review threads. No `gh pr` command says whether
//! one is resolved, so GitHub's GraphQL API is asked through `gh api`.

use std::path::Path;

use serde::Deserialize;

use super::graphql::ask_of_pull_request;
use crate::services::pull_request::PullRequest;
use crate::services::readings::ServiceReadFailure;
use crate::services::review_threads::ReviewThread;
use crate::services::tool_runner::InstalledTool;

/// A hundred threads each, the most GitHub gives.
const PAGE_LIMIT: usize = 10;
const QUERY: &str = "\
query($owner: String!, $name: String!, $number: Int!, $after: String) {
  repository(owner: $owner, name: $name) {
    pullRequest(number: $number) {
      reviewThreads(first: 100, after: $after) {
        pageInfo { hasNextPage endCursor }
        nodes {
          isResolved isOutdated path line originalLine
          comments(first: 1) { nodes { author { login } bodyText url } }
        }
      }
    }
  }
}";

pub(in crate::services) async fn unresolved_threads(
    gh: &InstalledTool,
    worktree: &Path,
    pull_request: &PullRequest,
) -> Result<Vec<ReviewThread>, ServiceReadFailure> {
    if let Some(stand_in) = gh.stand_in() {
        return Ok(stand_in.threads_of(pull_request));
    }
    let mut threads = Vec::new();
    let mut next: Option<String> = None;
    for _ in 0..PAGE_LIMIT {
        let asking = ask_of_pull_request(
            gh,
            worktree,
            &pull_request.url,
            pull_request.number,
            QUERY,
            next.as_deref(),
        );
        let page = page_in(&asking.await?)?;
        threads.extend(page.nodes.into_iter().filter_map(Record::into_thread));
        next = page
            .page_info
            .end_cursor
            .filter(|_| page.page_info.has_next_page);
        if next.is_none() {
            break;
        }
    }
    Ok(threads)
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
    pull_request: Option<PullRequestRecord>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PullRequestRecord {
    review_threads: Page,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    page_info: PageInfo,
    nodes: Vec<Record>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PageInfo {
    has_next_page: bool,
    end_cursor: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    is_resolved: bool,
    is_outdated: bool,
    path: String,
    line: Option<u64>,
    original_line: Option<u64>,
    comments: Comments,
}

#[derive(Deserialize)]
struct Comments {
    nodes: Vec<Comment>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Comment {
    author: Option<Author>,
    body_text: String,
    url: Option<String>,
}

#[derive(Deserialize)]
struct Author {
    login: String,
}

fn page_in(json: &[u8]) -> Result<Page, ServiceReadFailure> {
    serde_json::from_slice::<Envelope>(json)
        .ok()
        .and_then(|it| Some(it.data?.repository?.pull_request?.review_threads))
        .ok_or(ServiceReadFailure::UnreadableAnswer)
}

impl Record {
    fn into_thread(self) -> Option<ReviewThread> {
        if self.is_resolved {
            return None;
        }
        let first = self.comments.nodes.into_iter().next()?;
        Some(ReviewThread {
            path: self.path,
            line: self.line,
            original_line: self.original_line,
            is_outdated: self.is_outdated,
            author: first.author.map(|it| it.login),
            text: first.body_text,
            url: first.url,
        })
    }
}

#[cfg(test)]
pub(in crate::services) mod tests {
    use serde_json::{Value, json};

    use super::*;

    /// One page of GitHub's answer.
    pub(in crate::services) fn page(threads: &Value, next: Option<&str>) -> Value {
        json!({"data": {"repository": {"pullRequest": {"reviewThreads": {
            "pageInfo": {"hasNextPage": next.is_some(), "endCursor": next.unwrap_or("last")},
            "nodes": threads,
        }}}}})
    }

    pub(in crate::services) fn thread(path: &str, fields: &Value) -> Value {
        let mut thread = json!({
            "isResolved": false,
            "isOutdated": false,
            "path": path,
            "line": 12,
            "originalLine": 10,
            "comments": {"nodes": [{
                "author": {"login": "octocat"},
                "bodyText": "Guard it.",
                "url": "https://github.com/octocat/app/pull/7#discussion_r1",
            }]},
        });
        for (name, value) in fields.as_object().unwrap() {
            thread[name] = value.clone();
        }
        thread
    }

    #[test]
    fn a_resolved_thread_and_one_with_no_comment_are_left_out() {
        let nodes = json!([
            thread("a.rs", &json!({})),
            thread("b.rs", &json!({"isResolved": true})),
            thread("c.rs", &json!({"comments": {"nodes": []}})),
            thread(
                "d.rs",
                &json!({
                    "isOutdated": true,
                    "line": null,
                    "comments": {"nodes": [{"author": null, "bodyText": "Gone.", "url": null}]},
                })
            ),
        ]);
        let read = page_in(page(&nodes, None).to_string().as_bytes()).unwrap();
        let threads: Vec<_> = read
            .nodes
            .into_iter()
            .filter_map(Record::into_thread)
            .collect();

        assert_eq!(
            threads,
            [
                ReviewThread {
                    path: "a.rs".to_owned(),
                    line: Some(12),
                    original_line: Some(10),
                    is_outdated: false,
                    author: Some("octocat".to_owned()),
                    text: "Guard it.".to_owned(),
                    url: Some("https://github.com/octocat/app/pull/7#discussion_r1".to_owned()),
                },
                ReviewThread {
                    path: "d.rs".to_owned(),
                    line: None,
                    original_line: Some(10),
                    is_outdated: true,
                    author: None,
                    text: "Gone.".to_owned(),
                    url: None,
                },
            ]
        );
    }

    #[test]
    fn an_answer_without_the_pull_request_is_unreadable() {
        for json in [r#"{"data": {"repository": null}}"#, "Welcome"] {
            let read = page_in(json.as_bytes()).map(|it| it.nodes.len());
            assert_eq!(read, Err(ServiceReadFailure::UnreadableAnswer));
        }
    }
}
