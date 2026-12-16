//! The remotes a repository names, whose URLs say which hosted repository a
//! branch is in.

use std::path::Path;

use super::{lines, output_of};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GitRemote {
    pub(crate) name: String,
    pub(crate) url: String,
    /// Where it differs from `url`, which git lists twice otherwise.
    pub(crate) push_url: Option<String>,
}

impl GitRemote {
    pub(crate) fn effective_push_url(&self) -> &str {
        self.push_url.as_deref().unwrap_or(&self.url)
    }
}

/// `None` is a failed read, not a repository without remotes.
pub(crate) async fn remotes(git: &Path, project: &Path) -> Option<Vec<GitRemote>> {
    let output = output_of(git, project, &["remote", "-v"]).await.ok()?;
    Some(parse_remotes(&output.standard_output))
}

/// A name, a tab, the URL, then `(fetch)` or `(push)`, and a partial clone's
/// ` [blob:none]` after it. Each remote once, in order.
fn parse_remotes(output: &[u8]) -> Vec<GitRemote> {
    let mut remotes: Vec<GitRemote> = Vec::new();
    for line in lines(output) {
        let Some((name, rest)) = line.split_once('\t').filter(|(name, _)| !name.is_empty()) else {
            continue;
        };
        let known = remotes.iter_mut().find(|it| it.name == name);
        if let Some(url) = url_for(" (fetch)", rest) {
            match known {
                Some(remote) => remote.url = url.to_owned(),
                None => remotes.push(GitRemote {
                    name: name.to_owned(),
                    url: url.to_owned(),
                    push_url: None,
                }),
            }
        } else if let (Some(url), Some(remote)) = (url_for(" (push)", rest), known) {
            remote.push_url = (url != remote.url).then(|| url.to_owned());
        }
    }
    remotes
}

fn url_for<'a>(direction: &str, written: &'a str) -> Option<&'a str> {
    let end = written.rfind(direction)?;
    let after = &written[end + direction.len()..];
    let is_end = after.is_empty() || after.starts_with(" [");
    (is_end && end > 0).then(|| &written[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_remote_is_read_once_with_the_push_url_only_where_it_differs() {
        let remotes = parse_remotes(
            b"origin\tgit@github.com:me/app.git (fetch) [blob:none]\n\
              origin\tgit@github.com:me/app.git (push)\n\
              fork\thttps://github.com/you/app (fetch)\n\
              fork\tgit@github.com:you/app.git (push)\nnonsense\n",
        );

        assert_eq!(remotes.len(), 2);
        assert_eq!(remotes[0].effective_push_url(), "git@github.com:me/app.git");
        assert_eq!(remotes[0].push_url, None);
        assert_eq!(remotes[1].url, "https://github.com/you/app");
        assert_eq!(
            remotes[1].effective_push_url(),
            "git@github.com:you/app.git"
        );
    }
}
