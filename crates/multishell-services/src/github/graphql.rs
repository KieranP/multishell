//! GitHub's GraphQL API asked of a pull request through `gh api`, for what no
//! `gh pr` command prints.

use std::path::Path;

use multishell_subprocess::program_output::OutputTo;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::pull_request_address::PullRequestAddress;
use crate::readings::ServiceReadFailure;
use crate::tool_runner::InstalledTool;

/// A page of a hundred threads holds every comment whole.
const ANSWER_KEPT: usize = 16 << 20;

/// The repository `query` asks of. The query takes `$owner`, `$name` and `$number`, and `$after`
/// where a cursor is given.
pub(super) async fn ask_of_pull_request<Repository: DeserializeOwned>(
    gh: &InstalledTool,
    runs_in: &Path,
    address: &PullRequestAddress,
    query: &str,
    after: Option<&str>,
) -> Result<Repository, ServiceReadFailure> {
    let PullRequestAddress {
        host,
        repository,
        number,
    } = address;
    // `-f`, not `-F`, so an owner named all in digits stays a string.
    let owner = format!("owner={}", repository.owner);
    let name = format!("name={}", repository.name);
    let number = format!("number={number}");
    let query = format!("query={query}");
    let after = after.map(|cursor| format!("after={cursor}"));
    let mut arguments = vec![
        "api",
        "graphql",
        "--hostname",
        host,
        "-f",
        &owner,
        "-f",
        &name,
        "-F",
        &number,
        "-f",
        &query,
    ];
    arguments.extend(after.iter().flat_map(|it| ["-f", it.as_str()]));
    let output = OutputTo::Memory(ANSWER_KEPT);
    repository_in(&gh.read_to(&arguments, runs_in, output).await?)
}

#[derive(Deserialize)]
struct Envelope<Repository> {
    data: Option<Answer<Repository>>,
}

#[derive(Deserialize)]
struct Answer<Repository> {
    repository: Option<Repository>,
}

pub(super) fn repository_in<Repository: DeserializeOwned>(
    json: &[u8],
) -> Result<Repository, ServiceReadFailure> {
    serde_json::from_slice::<Envelope<Repository>>(json)
        .ok()
        .and_then(|it| it.data?.repository)
        .ok_or(ServiceReadFailure::UnreadableAnswer)
}
