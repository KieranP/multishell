//! What the daemon asks git. Git is run, not linked, as the Swift app did;
//! Docs/design/architecture.md says why.

mod branch_name;
mod branch_scan;
mod branch_upstreams;
mod branches;
mod changes_past_head;
mod executable;
mod fetch;
mod file_listing;
mod folder_kind;
mod merge_base;
mod merges;
mod network_run;
mod push;
mod reflog;
mod remotes;
mod rename_material;
mod status;
mod stopped_operation;
#[cfg(test)]
pub(crate) mod test_repository;
mod text_search;
mod worktree_list;

use std::ffi::{OsStr, OsString};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use tokio::io::AsyncReadExt;
use tokio::sync::oneshot;

use crate::process::{
    CapturedProgram, Launch, ProgramOutput, StreamedProgram, run_to_end, stop_group, wait_for_exit,
};
use crate::protocol::SessionExit;

pub use branch_name::is_valid_branch_name;
pub use branch_scan::DefaultBranch;
pub(crate) use branch_scan::{
    BranchScan, LOCAL_PREFIX, REMOTE_PREFIX, branch_refs, scan_branches, scan_refs,
};
pub use branch_upstreams::BranchUpstream;
pub(crate) use branch_upstreams::PublishedBranches;
pub use branches::{BranchDeletion, NewWorktreeBranches};
pub(crate) use branches::{
    branch_blocking, branch_tip, current_branch_ref, default_branch_name, delete_branch,
    has_local_branch, new_worktree_branches, start_point_ref,
};
pub(crate) use changes_past_head::{ChangesPastHead, has_changes_past_head};
#[cfg(test)]
pub(crate) use executable::git_on_path;
use executable::login_variables;
pub(crate) use executable::{find_git_through_login_shell, git_executable};
pub(crate) use fetch::fetch;
pub use file_listing::{
    ChangeKind, ChangesSince, FileChange, FileListing, FileListingOrder, FolderEntry,
    ListedComparison, TRACKED_PATH_LIMIT,
};
pub(crate) use file_listing::{folder_entries, list_files};
pub use folder_kind::FolderKind;
pub(crate) use folder_kind::folder_kind;
pub use merges::{MergeEvidence, MergeState, MergeVerdict};
pub(crate) use merges::{merge_read_slots, read_merges};
pub(crate) use push::{commits_past, configured_push_remote, push_branch, remote_has_branch};
pub(crate) use reflog::{start_point, tips_held};
pub(crate) use remotes::{GitRemote, remotes};
pub(crate) use rename_material::{DIFF_BYTE_LIMIT, RenameMaterial, rename_material};
pub use status::{FileLines, FileMarks, StatusCounting, WorktreeStatus};
pub(crate) use status::{UntrackedLineMemo, read_status, uncommitted_changes, untracked_files};
pub use stopped_operation::{UnfinishedUpdate, UpdateMethod};
pub(crate) use stopped_operation::{
    held_index_lock, is_picking_commits, is_stop_from, unfinished_update, update_stop,
};
pub use text_search::{
    MATCH_LIMIT, TextSearchFailure, TextSearchFileHits, TextSearchHit, TextSearchQuery,
    TextSearchResults,
};
pub(crate) use text_search::{SearchOutcome, search_text};
pub use worktree_list::ListedWorktree;
pub(crate) use worktree_list::{
    list_worktrees, listed_on, listed_where, record_directory_from_git_file,
};

/// Variables that point git at another repository than the folder's own.
pub(crate) const REPOSITORY_LOCATING_VARIABLES: [&str; 15] = [
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_CONFIG",
    "GIT_CONFIG_COUNT",
    "GIT_CONFIG_PARAMETERS",
    "GIT_DIR",
    "GIT_GRAFT_FILE",
    "GIT_IMPLICIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_NO_REPLACE_OBJECTS",
    "GIT_OBJECT_DIRECTORY",
    "GIT_PREFIX",
    "GIT_REPLACE_REF_BASE",
    "GIT_SHALLOW_FILE",
    "GIT_WORK_TREE",
];

/// Signature lines read as reflog work, hidden untracked files as a clean tree,
/// and columns put every merged branch on one line: each badged a branch wrongly.
const FORCED_CONFIGURATION: [(&str, &str); 3] = [
    ("column.ui", "never"),
    ("log.showSignature", "false"),
    ("status.showUntrackedFiles", "normal"),
];

/// git refused, in its own words: its errors, else its output, else the command.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub(crate) struct GitRefusal(pub(crate) String);

impl GitRefusal {
    pub(crate) fn of(output: &ProgramOutput, arguments: &[impl AsRef<OsStr>]) -> GitRefusal {
        let said = [&output.standard_error, &output.standard_output]
            .into_iter()
            .map(|stream| String::from_utf8_lossy(stream).trim().to_owned())
            .find(|text| !text.is_empty());
        GitRefusal(said.unwrap_or_else(|| {
            let words: Vec<_> = arguments
                .iter()
                .map(|it| it.as_ref().to_string_lossy())
                .collect();
            format!("git {} failed", words.join(" "))
        }))
    }

    pub(crate) fn unstarted(error: &io::Error) -> GitRefusal {
        GitRefusal(format!("git could not start: {error}"))
    }
}

/// git's output where it succeeded, else what it said.
pub(crate) async fn output_of(
    git: &Path,
    directory: &Path,
    arguments: &[impl AsRef<OsStr>],
) -> Result<ProgramOutput, GitRefusal> {
    let output = run(git, directory, arguments)
        .await
        .map_err(|error| GitRefusal::unstarted(&error))?;
    if output.succeeded() {
        Ok(output)
    } else {
        Err(GitRefusal::of(&output, arguments))
    }
}

pub(crate) fn lines(output: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(output)
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Paths git printed one to a line, each byte kept: Linux names need not be UTF-8.
pub(crate) fn path_lines(output: &[u8]) -> Vec<PathBuf> {
    output
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
        .map(|line| PathBuf::from(OsStr::from_bytes(line)))
        .collect()
}

/// A count git printed alone on its line, as `rev-list --count` does.
pub(crate) fn count_in(output: &[u8]) -> Option<usize> {
    std::str::from_utf8(output).ok()?.trim().parse().ok()
}

pub(crate) fn same_place(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// Git in `directory`, with no repository named by the environment and in
/// English, as alerts quote git's own words.
pub(crate) async fn run(
    git: &Path,
    directory: &Path,
    arguments: &[impl AsRef<OsStr>],
) -> io::Result<ProgramOutput> {
    run_with_variables(git, directory, arguments, &[]).await
}

/// `run`, with `variables` over the login shell's.
pub(crate) async fn run_with_variables(
    git: &Path,
    directory: &Path,
    arguments: &[impl AsRef<OsStr>],
    variables: &[(&str, &str)],
) -> io::Result<ProgramOutput> {
    let (arguments, removed) = git_arguments_and_removals(arguments);
    let removed: Vec<&str> = removed.iter().map(String::as_str).collect();
    let mut environment = git_environment(&login_variables());
    environment.extend(
        variables
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned())),
    );
    run_to_end(&git_launch(
        git,
        directory,
        &arguments,
        &environment,
        &removed,
    ))
    .await
}

/// `None` where `stop` came first, the group hung up on then killed.
pub(crate) async fn run_unless_stopped(
    git: &Path,
    directory: &Path,
    arguments: &[impl AsRef<OsStr>],
    stop: &mut oneshot::Receiver<()>,
) -> io::Result<Option<ProgramOutput>> {
    let (arguments, removed) = git_arguments_and_removals(arguments);
    let removed: Vec<&str> = removed.iter().map(String::as_str).collect();
    let environment = git_environment(&login_variables());
    let launch = git_launch(git, directory, &arguments, &environment, &removed);
    let (program, child) = CapturedProgram::start(&launch)?;
    let pid = child.pid;
    let exit = wait_for_exit(child);
    tokio::pin!(exit);
    tokio::select! {
        exit = &mut exit => Ok(Some(program.output(exit?).await)),
        _ = stop => {
            stop_group(pid, &mut exit).await?;
            Ok(None)
        }
    }
}

/// How a streamed run ended: on its own, cut short by its reader, or stopped.
pub(crate) enum StreamEnd {
    Exited {
        exit: SessionExit,
        standard_error: Vec<u8>,
    },
    CutShort,
    Stopped,
}

/// Git with `locale` set, its standard output handed to `read` as it comes;
/// `read` returning `false` stops the group, as `stop` does.
pub(crate) async fn stream_unless_stopped(
    git: &Path,
    directory: &Path,
    arguments: &[impl AsRef<OsStr>],
    locale: &str,
    stop: &mut oneshot::Receiver<()>,
    mut read: impl FnMut(&[u8]) -> bool,
) -> io::Result<StreamEnd> {
    let (arguments, removed) = git_arguments_and_removals(arguments);
    let removed: Vec<&str> = removed.iter().map(String::as_str).collect();
    let mut environment = git_environment(&login_variables());
    environment.push(("LC_ALL".to_owned(), locale.to_owned()));
    let launch = git_launch(git, directory, &arguments, &environment, &removed);
    let (mut program, child) = StreamedProgram::start(&launch)?;
    let pid = child.pid;
    let exit = wait_for_exit(child);
    tokio::pin!(exit);
    if let Some(mut output) = program.standard_output.take() {
        let mut chunk = vec![0; 64 * 1024];
        loop {
            tokio::select! {
                _ = &mut *stop => {
                    stop_group(pid, &mut exit).await?;
                    return Ok(StreamEnd::Stopped);
                }
                count = output.read(&mut chunk) => match count {
                    Ok(0) => break,
                    Ok(count) if !read(&chunk[..count]) => {
                        stop_group(pid, &mut exit).await?;
                        return Ok(StreamEnd::CutShort);
                    }
                    Ok(_) => {}
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                    Err(_) => break,
                },
            }
        }
    }
    tokio::select! {
        exit = &mut exit => Ok(StreamEnd::Exited {
            exit: exit?,
            standard_error: program.standard_error().await,
        }),
        _ = stop => {
            stop_group(pid, &mut exit).await?;
            Ok(StreamEnd::Stopped)
        }
    }
}

fn is_repository_or_locale_variable(name: &str) -> bool {
    REPOSITORY_LOCATING_VARIABLES.contains(&name)
        || name == "LANG"
        || name == "LANGUAGE"
        || name.starts_with("LC_")
}

fn git_arguments_and_removals(arguments: &[impl AsRef<OsStr>]) -> (Vec<OsString>, Vec<String>) {
    let arguments = arguments
        .iter()
        .map(|argument| argument.as_ref().to_owned())
        .collect();
    let locale_variables = std::env::vars_os()
        .filter_map(|(name, _)| name.into_string().ok())
        .filter(|name| name == "LANG" || name == "LANGUAGE" || name.starts_with("LC_"));
    let removed = REPOSITORY_LOCATING_VARIABLES
        .into_iter()
        .map(str::to_owned)
        .chain(locale_variables)
        .collect();
    (arguments, removed)
}

/// The login shell's variables less any naming a repository or a locale, then
/// the forced configuration as `GIT_CONFIG_*`; architecture.md and merged-branch.md say why.
fn git_environment(login: &[(String, String)]) -> Vec<(String, String)> {
    let mut environment: Vec<(String, String)> = login
        .iter()
        .filter(|(name, _)| {
            !is_repository_or_locale_variable(name) && !name.starts_with("GIT_CONFIG_")
        })
        .cloned()
        .collect();
    environment.push((
        "GIT_CONFIG_COUNT".to_owned(),
        FORCED_CONFIGURATION.len().to_string(),
    ));
    for (index, (key, value)) in FORCED_CONFIGURATION.into_iter().enumerate() {
        environment.push((format!("GIT_CONFIG_KEY_{index}"), key.to_owned()));
        environment.push((format!("GIT_CONFIG_VALUE_{index}"), value.to_owned()));
    }
    environment
}

fn git_launch<'a>(
    git: &'a Path,
    directory: &'a Path,
    arguments: &'a [OsString],
    environment: &'a [(String, String)],
    removed: &'a [&'a str],
) -> Launch<'a, OsString> {
    Launch {
        program: git,
        argument_zero: OsStr::new("git").to_owned(),
        arguments,
        directory,
        environment,
        removed,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::time::SystemTime;

    use multishell_core::model::settings::DiffAlgorithm;

    use super::*;
    use crate::file_reading::{FileReadOrder, read_file};
    use crate::git::test_repository::{git_for_tests, git_in, repository};

    fn files_under(folder: &Path, found: &mut BTreeMap<PathBuf, (u64, SystemTime)>) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let facts = std::fs::symlink_metadata(&path).unwrap();
            if facts.is_dir() {
                files_under(&path, found);
            }
            found.insert(path, (facts.len(), facts.modified().unwrap()));
        }
    }

    #[tokio::test]
    async fn listing_searching_and_reading_files_write_nothing_under_dot_git() {
        let (_scratch, top) = repository();
        for name in ["a.txt", "touched.txt"] {
            std::fs::write(top.join(name), "one\n").unwrap();
        }
        git_in(&top, &["add", "."]);
        git_in(&top, &["commit", "-q", "-m", "files"]);
        std::fs::write(top.join("a.txt"), "two\n").unwrap();
        std::fs::write(top.join("touched.txt"), "one\n").unwrap();
        let contents = || {
            let mut found = BTreeMap::new();
            files_under(&top.join(".git"), &mut found);
            found
        };
        let before = contents();
        let git = git_for_tests();

        for since in [
            ChangesSince::Head,
            ChangesSince::BranchedFrom("refs/heads/main".to_owned()),
        ] {
            let listing = FileListingOrder {
                since: since.clone(),
                counting: StatusCounting::default(),
                lists_ignored: true,
            };
            assert_eq!(
                list_files(&git, &top, &listing)
                    .await
                    .unwrap()
                    .tracked
                    .len(),
                2
            );
            let algorithm = DiffAlgorithm::default();
            for path in ["a.txt", "touched.txt"] {
                let order = FileReadOrder {
                    since: since.clone(),
                    algorithm,
                };
                read_file(&git, &top, path, &order).await;
            }
        }
        let query = TextSearchQuery {
            text: "two".to_owned(),
            ..TextSearchQuery::default()
        };
        let (_keep, mut stop) = oneshot::channel();
        search_text(&git, &top, &query, &mut stop).await.unwrap();

        assert_eq!(contents(), before);
    }

    #[test]
    fn git_runs_with_the_login_shells_variables_but_not_its_repository_locale_or_config() {
        let login = [
            ("PATH", "/opt/homebrew/bin:/usr/bin"),
            ("SSH_AUTH_SOCK", "/tmp/agent.sock"),
            ("GIT_DIR", "/elsewhere/.git"),
            ("LC_ALL", "de_DE.UTF-8"),
            ("GIT_CONFIG_KEY_0", "core.pager"),
        ]
        .map(|(name, value)| (name.to_owned(), value.to_owned()));

        let environment = git_environment(&login);

        let names: Vec<&str> = environment.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names[..2], ["PATH", "SSH_AUTH_SOCK"]);
        assert!(!names.contains(&"GIT_DIR") && !names.contains(&"LC_ALL"));
        let key = environment
            .iter()
            .find(|(name, _)| name == "GIT_CONFIG_KEY_0");
        assert_eq!(key.map(|(_, value)| value.as_str()), Some("column.ui"));
    }

    #[test]
    fn a_path_git_printed_keeps_bytes_that_are_not_utf8() {
        let paths = path_lines(b"/srv/caf\xe9/.git\n/srv/caf\xe9\n");
        let bytes: Vec<&[u8]> = paths.iter().map(|it| it.as_os_str().as_bytes()).collect();
        assert_eq!(bytes, [&b"/srv/caf\xe9/.git"[..], b"/srv/caf\xe9"]);
    }
}
