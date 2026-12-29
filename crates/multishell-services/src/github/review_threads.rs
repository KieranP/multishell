//! A pull request's unresolved review threads. No `gh pr` command says whether
//! one is resolved, so GitHub's GraphQL API is asked through `gh api`.

use std::path::Path;

use serde::Deserialize;

use super::graphql::ask_of_pull_request;
use crate::pull_request::PullRequest;
use crate::pull_request_address::PullRequestAddress;
use crate::readings::ServiceReadFailure;
use crate::review_threads::{ReviewThread, ThreadComment};
use crate::tool_runner::InstalledTool;

/// A hundred threads each, the most GitHub gives, and a thread's first hundred
/// comments.
const PAGE_LIMIT: usize = 10;
const QUERY: &str = "\
query($owner: String!, $name: String!, $number: Int!, $after: String) {
  repository(owner: $owner, name: $name) {
    pullRequest(number: $number) {
      reviewThreads(first: 100, after: $after) {
        pageInfo { hasNextPage endCursor }
        nodes {
          id isResolved isOutdated path line originalLine
          firstComment: comments(first: 1) { nodes { bodyText diffHunk } }
          comments(first: 100) { nodes { id author { login } body url } }
        }
      }
    }
  }
}";

pub(crate) async fn unresolved_threads(
    gh: &InstalledTool,
    runs_in: &Path,
    pull_request: &PullRequest,
) -> Result<Vec<ReviewThread>, ServiceReadFailure> {
    if let Some(stand_in) = gh.stand_in() {
        return Ok(stand_in.threads_of(pull_request));
    }
    let address = PullRequestAddress::parse(&pull_request.url)?;
    let mut threads = Vec::new();
    let mut next: Option<String> = None;
    for _ in 0..PAGE_LIMIT {
        let asking = ask_of_pull_request(gh, runs_in, &address, QUERY, next.as_deref());
        let page = page_in(asking.await?)?;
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
    id: String,
    is_resolved: bool,
    is_outdated: bool,
    path: String,
    line: Option<u64>,
    original_line: Option<u64>,
    first_comment: Nodes<Opening>,
    comments: Nodes<Comment>,
}

#[derive(Deserialize)]
struct Nodes<Node> {
    nodes: Vec<Node>,
}

/// What only a thread's first comment is asked for.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Opening {
    body_text: String,
    diff_hunk: String,
}

#[derive(Deserialize)]
struct Comment {
    id: String,
    author: Option<Author>,
    body: String,
    url: Option<String>,
}

#[derive(Deserialize)]
struct Author {
    login: String,
}

fn page_in(repository: Repository) -> Result<Page, ServiceReadFailure> {
    repository
        .pull_request
        .map(|it| it.review_threads)
        .ok_or(ServiceReadFailure::UnreadableAnswer)
}

impl Record {
    fn into_thread(self) -> Option<ReviewThread> {
        if self.is_resolved {
            return None;
        }
        let opening = self.first_comment.nodes.into_iter().next()?;
        let mut comments = self.comments.nodes.into_iter().map(Comment::into_comment);
        Some(ReviewThread {
            id: self.id,
            path: self.path,
            line: self.line,
            original_line: self.original_line,
            is_outdated: self.is_outdated,
            diff_hunk: opening.diff_hunk,
            text: opening.body_text,
            first: comments.next()?,
            replies: comments.collect(),
        })
    }
}

impl Comment {
    fn into_comment(self) -> ThreadComment {
        ThreadComment {
            id: self.id,
            author: self.author.map(|it| it.login),
            body: self.body,
            url: self.url,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use serde_json::{Value, json};

    use super::super::graphql::repository_in;
    use super::*;

    /// One page of GitHub's answer.
    pub(crate) fn page(threads: &Value, next: Option<&str>) -> Value {
        json!({"data": {"repository": {"pullRequest": {"reviewThreads": {
            "pageInfo": {"hasNextPage": next.is_some(), "endCursor": next.unwrap_or("last")},
            "nodes": threads,
        }}}}})
    }

    pub(crate) fn thread(path: &str, fields: &Value) -> Value {
        let mut thread = json!({
            "id": format!("thread on {path}"),
            "isResolved": false,
            "isOutdated": false,
            "path": path,
            "line": 12,
            "originalLine": 10,
            "firstComment": {"nodes": [{
                "bodyText": "Guard it.",
                "diffHunk": "@@ -1 +1 @@\n-let a\n+let b",
            }]},
            "comments": {"nodes": [{
                "id": "c1",
                "author": {"login": "octocat"},
                "body": "**Guard** it.",
                "url": "https://github.com/octocat/app/pull/7#discussion_r1",
            }]},
        });
        for (name, value) in fields.as_object().unwrap() {
            thread[name] = value.clone();
        }
        thread
    }

    #[test]
    fn a_resolved_thread_and_one_with_no_comment_are_left_out_and_another_keeps_every_comment() {
        let nodes = json!([
            thread("a.rs", &json!({})),
            thread("b.rs", &json!({"isResolved": true})),
            thread("c.rs", &json!({"comments": {"nodes": []}})),
            thread(
                "d.rs",
                &json!({
                    "isOutdated": true,
                    "line": null,
                    "firstComment": {"nodes": [{"bodyText": "Gone.", "diffHunk": ""}]},
                    "comments": {"nodes": [
                        {"id": "c2", "author": null, "body": "Gone.", "url": null},
                        {"id": "c3", "author": {"login": "hubot"}, "body": "Done.", "url": null},
                        {"id": "c4", "author": null, "body": "`Thanks`", "url": null},
                    ]},
                })
            ),
        ]);
        let answer = page(&nodes, None).to_string();
        let read = page_in(repository_in(answer.as_bytes()).unwrap()).unwrap();
        let threads: Vec<_> = read
            .nodes
            .into_iter()
            .filter_map(Record::into_thread)
            .collect();

        let comment =
            |id: &str, author: Option<&str>, body: &str, url: Option<&str>| ThreadComment {
                id: id.to_owned(),
                author: author.map(str::to_owned),
                body: body.to_owned(),
                url: url.map(str::to_owned),
            };
        let page = "https://github.com/octocat/app/pull/7#discussion_r1";
        assert_eq!(
            threads,
            [
                ReviewThread {
                    id: "thread on a.rs".to_owned(),
                    path: "a.rs".to_owned(),
                    line: Some(12),
                    original_line: Some(10),
                    is_outdated: false,
                    diff_hunk: "@@ -1 +1 @@\n-let a\n+let b".to_owned(),
                    text: "Guard it.".to_owned(),
                    first: comment("c1", Some("octocat"), "**Guard** it.", Some(page)),
                    replies: Vec::new(),
                },
                ReviewThread {
                    id: "thread on d.rs".to_owned(),
                    path: "d.rs".to_owned(),
                    line: None,
                    original_line: Some(10),
                    is_outdated: true,
                    diff_hunk: String::new(),
                    text: "Gone.".to_owned(),
                    first: comment("c2", None, "Gone.", None),
                    replies: vec![
                        comment("c3", Some("hubot"), "Done.", None),
                        comment("c4", None, "`Thanks`", None),
                    ],
                },
            ]
        );
    }

    #[test]
    fn an_answer_without_the_pull_request_is_unreadable() {
        for json in [
            r#"{"data": {"repository": null}}"#,
            r#"{"data": {"repository": {"pullRequest": null}}}"#,
            "Welcome",
        ] {
            let read = repository_in(json.as_bytes())
                .and_then(page_in)
                .map(|it| it.nodes.len());
            assert_eq!(read, Err(ServiceReadFailure::UnreadableAnswer));
        }
    }
}
