//! The remotes a repository names, whose URLs say which hosted repository a
//! branch is in.

use std::collections::HashMap;
use std::path::Path;

use multishell_subprocess::program_exit::ProgramExit;
use serde::{Deserialize, Serialize};

use super::output_text::nul_records;
use super::ref_names::REMOTE_PREFIX;
use super::{GitRefusal, lines, output_of, run};

/// Where git pushes when nothing names a remote, and what a clone names its own.
pub const USUAL_REMOTE: &str = "origin";
/// `git config`'s answer where nothing sets what it was asked for.
pub(super) const NOTHING_SET_EXIT: ProgramExit = ProgramExit::Code(1);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitRemote {
    pub name: String,
    pub url: String,
    /// Where it differs from `url`, which git lists twice otherwise.
    pub push_url: Option<String>,
}

impl GitRemote {
    pub fn effective_push_url(&self) -> &str {
        self.push_url.as_deref().unwrap_or(&self.url)
    }
}

/// What git's settings say of a remote that `remotes` does not.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RemoteSettings {
    /// The first as written, before any `insteadOf` rewrites it.
    pub written_url: Option<String>,
    /// `gh repo set-default`'s choice: `base`, or another repository's name.
    pub gh_resolved: Option<String>,
}

/// `None` is a failed read, not a repository without remotes.
pub async fn remotes(git: &Path, project: &Path) -> Option<Vec<GitRemote>> {
    let output = output_of(git, project, &["remote", "-v"]).await.ok()?;
    Some(parse_remotes(&output.standard_output))
}

pub(crate) async fn remote_names(git: &Path, folder: &Path) -> Result<Vec<String>, GitRefusal> {
    let output = output_of(git, folder, &["remote"]).await?;
    Ok(lines(&output.standard_output))
}

/// The longest, as a remote's name may hold a slash: `team/fork` beside `team`.
pub(crate) fn remote_holding<'a>(
    short_name: &str,
    remotes: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    remotes
        .into_iter()
        .filter(|remote| {
            short_name
                .strip_prefix(remote)
                .is_some_and(|rest| rest.starts_with('/'))
        })
        .max_by_key(|remote| remote.len())
}

/// The remote `short_name`, such as `origin/main`, is a branch of; `None`
/// where the repository lists none.
pub async fn remote_of(
    git: &Path,
    folder: &Path,
    short_name: &str,
) -> Result<Option<String>, GitRefusal> {
    let names = remote_names(git, folder).await?;
    let holding = remote_holding(short_name, names.iter().map(String::as_str));
    Ok(holding.map(str::to_owned))
}

/// Whether a remote, a fork included, held a branch named `branch` when last fetched.
pub async fn is_on_a_remote(git: &Path, folder: &Path, branch: &str) -> Result<bool, GitRefusal> {
    // Named in full per remote: a remote's name may hold a slash, which no `*` crosses.
    let candidates: Vec<String> = remote_names(git, folder)
        .await?
        .iter()
        .map(|remote| format!("{REMOTE_PREFIX}{remote}/{branch}"))
        .collect();
    if candidates.is_empty() {
        return Ok(false);
    }
    let mut arguments = vec!["for-each-ref", "--format=%(refname)"];
    arguments.extend(candidates.iter().map(String::as_str));
    let listed = output_of(git, folder, &arguments).await?;
    // git lists what is below each candidate too.
    Ok(lines(&listed.standard_output)
        .iter()
        .any(|reference| candidates.contains(reference)))
}

/// Each remote's by its name; `None` is a failed read.
pub async fn remote_settings(
    git: &Path,
    project: &Path,
) -> Option<HashMap<String, RemoteSettings>> {
    let arguments = [
        "config",
        "--null",
        "--get-regexp",
        r"^remote\..*\.(url|gh-resolved)$",
    ];
    let output = run(git, project, &arguments).await.ok()?;
    let has_answered = output.succeeded() || output.exit == NOTHING_SET_EXIT;
    has_answered.then(|| parse_remote_settings(&output.standard_output))
}

/// `remote.<name>.<key>`, a newline and the value, each ended by a NUL. The
/// name may hold dots of its own.
fn parse_remote_settings(output: &[u8]) -> HashMap<String, RemoteSettings> {
    let mut settings: HashMap<String, RemoteSettings> = HashMap::new();
    for entry in nul_records(output).map(String::from_utf8_lossy) {
        let Some((variable, value)) = entry.split_once('\n') else {
            continue;
        };
        let named = variable.strip_prefix("remote.");
        let Some((name, key)) = named.and_then(|it| it.rsplit_once('.')) else {
            continue;
        };
        let remote = settings.entry(name.to_owned()).or_default();
        match key {
            "url" if remote.written_url.is_none() => remote.written_url = Some(value.to_owned()),
            "gh-resolved" => remote.gh_resolved = Some(value.to_owned()),
            _ => {}
        }
    }
    settings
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
    use crate::test_repository::{git_for_tests, git_in, repository};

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

    #[test]
    fn the_longest_remote_a_base_starts_with_holds_it() {
        let holding = |short_name| remote_holding(short_name, ["team", "team/fork"]);

        assert_eq!(holding("team/fork/main"), Some("team/fork"));
        assert_eq!(holding("team/main"), Some("team"));
        assert_eq!(holding("teamwork/main"), None);
    }

    #[tokio::test]
    async fn a_remotes_settings_are_its_first_url_as_written_and_the_choice_of_gh() {
        let (_scratch, top) = repository();
        let set = |key: &str, value: &str| {
            git_in(&top, &["config", "--add", key, value]);
        };
        set("url.git@github.com:.insteadOf", "work:");
        set("remote.origin.url", "work:me/app.git");
        set("remote.origin.url", "work:me/mirror.git");
        set("remote.team.fork.url", "https://github.com/team/app");
        set("remote.team.fork.gh-resolved", "base");

        let settings = remote_settings(&git_for_tests(), &top).await.unwrap();

        assert_eq!(
            settings,
            HashMap::from([
                (
                    "origin".to_owned(),
                    RemoteSettings {
                        written_url: Some("work:me/app.git".to_owned()),
                        gh_resolved: None,
                    }
                ),
                (
                    "team.fork".to_owned(),
                    RemoteSettings {
                        written_url: Some("https://github.com/team/app".to_owned()),
                        gh_resolved: Some("base".to_owned()),
                    }
                ),
            ])
        );
    }

    #[tokio::test]
    async fn a_repository_with_no_remotes_has_no_settings_and_a_folder_gone_gives_no_answer() {
        let (_scratch, top) = repository();
        let git = git_for_tests();

        assert_eq!(remote_settings(&git, &top).await, Some(HashMap::new()));
        assert_eq!(remote_settings(&git, &top.join("gone")).await, None);
    }
}
