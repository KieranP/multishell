//! Which pull request a web address is of. `gh api` fills in a repository of its
//! own apart from `gh pr`, which honours `gh repo set-default`, so both are told.

use multishell_daemon::RemoteRepository;

use super::page_address::page_as_written;
use super::readings::ServiceReadFailure;

/// Of `https://host/owner/name/pull/7`, or a page under it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PullRequestAddress {
    /// With no port, as `gh` knows its hosts.
    pub(super) host: String,
    pub(super) repository: RemoteRepository,
    pub(super) number: u64,
}

impl PullRequestAddress {
    pub(super) fn parse(url: &str) -> Result<PullRequestAddress, ServiceReadFailure> {
        address_of(url).ok_or_else(|| ServiceReadFailure::PageNamesNoRepository(url.to_owned()))
    }
}

fn address_of(url: &str) -> Option<PullRequestAddress> {
    let url = page_as_written(url)?;
    let mut parts = url.path_segments()?.filter(|it| !it.is_empty());
    let (owner, name) = (parts.next()?, parts.next()?);
    let number = parts.next().filter(|it| *it == "pull").and(parts.next())?;
    Some(PullRequestAddress {
        host: url.host_str()?.to_owned(),
        repository: RemoteRepository {
            owner: owner.to_owned(),
            name: name.to_owned(),
        },
        number: number.parse().ok()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pull_requests_page_names_its_host_repository_and_number_and_another_page_does_not() {
        let address = PullRequestAddress::parse(
            "https://someone@github.example.com:8443/octocat/app/pull/7/files",
        );
        let expected = PullRequestAddress {
            host: "github.example.com".to_owned(),
            repository: RemoteRepository {
                owner: "octocat".to_owned(),
                name: "app".to_owned(),
            },
            number: 7,
        };
        assert_eq!(address, Ok(expected));

        for url in [
            "https://github.com/octocat/app/issues/7",
            "https://github.com/octocat/app/pull/new",
            "https://github.com/octocat/app/pull",
            "https://github.com/octocat",
            "--admin",
        ] {
            let failure = ServiceReadFailure::PageNamesNoRepository(url.to_owned());
            assert_eq!(PullRequestAddress::parse(url), Err(failure));
        }
    }

    #[test]
    fn a_host_is_read_in_lower_case_without_its_login_or_port_and_an_ipv6_one_whole() {
        for (url, host) in [
            ("https://GitHub.com/octocat/app/pull/7", "github.com"),
            (
                "https://me:pw@github.com:443/octocat/app/pull/7",
                "github.com",
            ),
            (
                "https://[2001:db8::1]:8443/octocat/app/pull/7",
                "[2001:db8::1]",
            ),
            ("https://github.com//octocat/app/pull/7/", "github.com"),
            (
                "https://github.com/octocat/app/pull/7?a=b%20c#d/../e",
                "github.com",
            ),
        ] {
            let address = PullRequestAddress::parse(url).unwrap();
            assert_eq!((address.host.as_str(), address.number), (host, 7), "{url}");
        }
    }

    #[test]
    fn a_page_that_reads_as_another_only_once_repaired_names_no_pull_request() {
        for url in [
            "https://github.com/octocat/app/pull/7/../8",
            "https://github.com/octocat/app/pull/7/../../../../other/app/pull/9",
            "https://github.com/octocat/app/pull/7/%2E%2e/8",
            "https://github.com/./octocat/app/pull/7",
            "https://github.com/octocat/app/pull/\t7",
            "https://github.com/octocat/app/pull/7\n",
            "https://github.com\\octocat/app/pull/7",
            "https:\\\\github.com\\octocat\\app\\pull\\7",
            "https:github.com/octocat/app/pull/7",
            "https:/github.com/octocat/app/pull/7",
            "https://git%68ub.com/octocat/app/pull/7",
            "github.com/octocat/app/pull/7",
            "//github.com/octocat/app/pull/7",
        ] {
            assert_eq!(address_of(url), None, "{url:?}");
        }
    }
}
