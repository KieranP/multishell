//! A remote's URL: its host, its path, whether ssh reaches it, and any login in it.

/// A remote's URL taken apart.
pub(super) struct RemoteUrl<'a> {
    pub(super) host: &'a str,
    pub(super) is_over_ssh: bool,
    pub(super) path: &'a str,
}

impl<'a> RemoteUrl<'a> {
    /// `None` for a path of the machine's own.
    pub(super) fn parse(url: &'a str) -> Option<RemoteUrl<'a>> {
        if url.to_lowercase().starts_with("file://") {
            return None;
        }
        let (scheme, authority, path) = match url.split_once("://") {
            Some((scheme, after_scheme)) => {
                let (authority, path) = after_scheme.split_once('/')?;
                (scheme, authority, path)
            }
            None => {
                let (authority, path) = url.split_once(':')?;
                // A colon after the first slash is a local path's.
                (!authority.contains('/')).then_some(("ssh", authority, path))?
            }
        };
        Some(RemoteUrl {
            host: host_in(authority),
            is_over_ssh: is_ssh(scheme),
            path,
        })
    }
}

/// `url` without a login a token may be in. The user ssh connects as stays, being
/// no secret, and `user@host:path` has no place for one.
pub(super) fn without_login(url: &str) -> String {
    let Some((scheme, after_scheme)) = url.split_once("://") else {
        return url.to_owned();
    };
    let path_at = after_scheme.find('/').unwrap_or(after_scheme.len());
    let (authority, path) = after_scheme.split_at(path_at);
    let Some((login, host)) = authority.rsplit_once('@') else {
        return url.to_owned();
    };
    let kept = match is_ssh(scheme) {
        true => format!("{}@", login.split(':').next().unwrap_or_default()),
        false => String::new(),
    };
    format!("{scheme}://{kept}{host}{path}")
}

fn is_ssh(scheme: &str) -> bool {
    ["ssh", "git+ssh"]
        .iter()
        .any(|it| scheme.eq_ignore_ascii_case(it))
}

/// Without the user before it, the port after it or an IPv6 address's brackets.
fn host_in(authority: &str) -> &str {
    let host = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    match host.strip_prefix('[').and_then(|it| it.split_once(']')) {
        Some((address, _)) => address,
        None => host.split_once(':').map_or(host, |(name, _)| name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_urls_host_is_without_its_user_and_port_and_says_whether_ssh_reaches_it() {
        for (url, host, is_over_ssh) in [
            ("git@github.com:octocat/app.git", "github.com", true),
            ("work:octocat/app.git", "work", true),
            ("ssh://git@ghe.corp:2222/octocat/app.git", "ghe.corp", true),
            ("ssh://git@[::1]:22/octocat/app.git", "::1", true),
            (
                "https://me:token@github.com/octocat/app",
                "github.com",
                false,
            ),
            ("https://ghe.corp:8443/octocat/app", "ghe.corp", false),
        ] {
            let parsed = RemoteUrl::parse(url).unwrap();
            assert_eq!(
                (parsed.host, parsed.is_over_ssh),
                (host, is_over_ssh),
                "{url}"
            );
        }
    }

    #[test]
    fn a_url_loses_its_login_and_keeps_the_user_ssh_connects_as() {
        for (url, without) in [
            ("https://me:s3cret@host/a/b", "https://host/a/b"),
            ("HTTPS://s3cret@host:8443/a/b", "HTTPS://host:8443/a/b"),
            ("https://me:s3@cret@host", "https://host"),
            ("https://host/@a/b", "https://host/@a/b"),
            ("ssh://git@host:22/a/b", "ssh://git@host:22/a/b"),
            ("ssh://git:s3cret@host/a/b", "ssh://git@host/a/b"),
            ("git@host:a/b.git", "git@host:a/b.git"),
            ("/srv/a@b", "/srv/a@b"),
        ] {
            assert_eq!(without_login(url), without, "{url}");
        }
    }
}
