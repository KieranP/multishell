//! A pull request's unresolved review threads. No `gh pr` command says whether
//! one is resolved, so GitHub's GraphQL API is asked through `gh api`.

use std::path::Path;

use serde::Deserialize;

use crate::services::pull_request::PullRequest;
use crate::services::readings::ServiceReadFailure;
use crate::services::remote_repository::RemoteRepository;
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
    let (host, repository) = address_of(&pull_request.url)
        .ok_or_else(|| ServiceReadFailure::PageNamesNoRepository(pull_request.url.clone()))?;
    // `-f`, not `-F`, so an owner named all in digits stays a string.
    let owner = format!("owner={}", repository.owner);
    let name = format!("name={}", repository.name);
    let number = format!("number={}", pull_request.number);
    let query = format!("query={QUERY}");
    let asked = [
        "api",
        "graphql",
        "--hostname",
        &host,
        "-f",
        &owner,
        "-f",
        &name,
        "-F",
        &number,
        "-f",
        &query,
    ];
    let mut threads = Vec::new();
    let mut next: Option<String> = None;
    for _ in 0..PAGE_LIMIT {
        let after = next.map(|cursor| format!("after={cursor}"));
        let from_there = after.iter().flat_map(|it| ["-f", it.as_str()]);
        let arguments: Vec<&str> = asked.into_iter().chain(from_there).collect();
        let page = page_in(&gh.read(&arguments, worktree).await?)?;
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

/// The host and repository of `https://host/owner/name/pull/7`: `gh api` fills
/// its own apart from `gh pr`, which honours `gh repo set-default`.
fn address_of(page: &str) -> Option<(String, RemoteRepository)> {
    let (_, address) = page.split_once("://")?;
    let mut parts = address.split('/').filter(|it| !it.is_empty());
    let authority = parts.next()?;
    let host = authority.rsplit('@').next()?.split(':').next()?;
    let (owner, name) = (parts.next()?, parts.next()?);
    let is_pull_request = parts.next() == Some("pull") && parts.next().is_some();
    let repository = RemoteRepository {
        owner: owner.to_owned(),
        name: name.to_owned(),
    };
    is_pull_request.then(|| (host.to_owned(), repository))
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
    fn a_pull_requests_page_names_its_host_and_repository_and_another_page_does_not() {
        let (host, repository) =
            address_of("https://github.example.com:8443/octocat/app/pull/7/files").unwrap();

        assert_eq!(host, "github.example.com");
        assert_eq!(
            (repository.owner.as_str(), repository.name.as_str()),
            ("octocat", "app")
        );
        assert_eq!(address_of("https://github.com/octocat/app/issues/7"), None);
        assert_eq!(address_of("https://github.com/octocat"), None);
    }

    #[test]
    fn an_answer_without_the_pull_request_is_unreadable() {
        for json in [r#"{"data": {"repository": null}}"#, "Welcome"] {
            let read = page_in(json.as_bytes()).map(|it| it.nodes.len());
            assert_eq!(read, Err(ServiceReadFailure::UnreadableAnswer));
        }
    }
}
