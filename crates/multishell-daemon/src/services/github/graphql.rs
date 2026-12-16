//! GitHub's GraphQL API asked of a pull request through `gh api`, for what no
//! `gh pr` command prints.

use std::path::Path;

use crate::process::OutputTo;
use crate::services::readings::ServiceReadFailure;
use crate::services::remote_repository::RemoteRepository;
use crate::services::tool_runner::InstalledTool;

/// A page of a hundred threads holds every comment whole.
const ANSWER_KEPT: usize = 16 << 20;

/// `query` takes `$owner`, `$name` and `$number`, and `$after` where a cursor
/// is given.
pub(super) async fn ask_of_pull_request(
    gh: &InstalledTool,
    directory: &Path,
    page: &str,
    number: u64,
    query: &str,
    after: Option<&str>,
) -> Result<Vec<u8>, ServiceReadFailure> {
    let (host, repository) = address_of(page)
        .ok_or_else(|| ServiceReadFailure::PageNamesNoRepository(page.to_owned()))?;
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
    arguments.extend(after.iter().flat_map(|it| ["-f", it.as_str()]));
    let output = OutputTo::Memory(ANSWER_KEPT);
    gh.read_to(&arguments, directory, output).await
}

/// The host and repository of `https://host/owner/name/pull/7`: `gh api` fills
/// its own apart from `gh pr`, which honours `gh repo set-default`.
pub(in crate::services) fn address_of(page: &str) -> Option<(String, RemoteRepository)> {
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
