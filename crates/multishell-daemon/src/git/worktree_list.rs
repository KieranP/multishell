//! A project's worktrees as `git worktree list --porcelain -z` gives them,
//! checked to be its own; see Docs/design/worktrees/sidebar.md.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use super::{GitRefusal, output_of};

/// A lock older than this is an add that died mid-checkout, git's own cleanup
/// running only on a signal it can catch; worktrees/creating-and-removing.md.
const ABANDONED_ADD_AGE: Duration = Duration::from_secs(10 * 60);
const LIST_ARGUMENTS: [&str; 4] = ["worktree", "list", "--porcelain", "-z"];

/// One worktree as git lists it, dated by its directory.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListedWorktree {
    #[serde(with = "crate::protocol::wire_path")]
    pub folder: PathBuf,
    pub head: String,
    /// Short, as `feat/tabs`; `None` when detached or bare.
    pub branch: Option<String>,
    pub is_primary: bool,
    pub is_locked: bool,
    pub is_initializing: bool,
    pub is_bare: bool,
    /// The directory's birth time, git recording none.
    pub created_at: Option<SystemTime>,
}

/// Every repository has at least its main worktree, so an empty list is git
/// failing quietly; and one naming another repository's would drop every tab.
pub(crate) async fn list_worktrees(
    git: &Path,
    project: &Path,
) -> Result<Vec<ListedWorktree>, GitRefusal> {
    let output = output_of(git, project, &LIST_ARGUMENTS).await?;
    let parsed = parse_listing(&output.standard_output);
    if parsed.is_empty() {
        return Err(GitRefusal(format!(
            "git listed no worktrees for {}",
            project.display()
        )));
    }
    let own = project.to_path_buf();
    let judged = tokio::task::spawn_blocking(move || {
        let listed = checkout_in_place_of_git_directory(parsed, &own);
        names_its_own_path(&listed, &own).then(|| {
            listed
                .into_iter()
                .map(dated_by_directory)
                .map(judged_initializing)
                .collect::<Vec<_>>()
        })
    })
    .await
    .map_err(|error| GitRefusal(error.to_string()))?;
    judged.ok_or_else(|| {
        GitRefusal(format!(
            "git listed another repository's worktrees for {}",
            project.display()
        ))
    })
}

/// Whether git lists `path`, on `branch` where one is given; `None` as `listed_where`.
pub(crate) async fn listed_on(
    git: &Path,
    project: &Path,
    path: &Path,
    branch: Option<&str>,
) -> Option<bool> {
    let wanted = branch.map(str::to_owned);
    let is_wanted = move |branch: Option<&str>| wanted.is_none() || branch == wanted.as_deref();
    listed_where(git, project, path, is_wanted).await
}

/// Whether git lists `path` on a branch, or detached, that `is_wanted`. `None` where
/// its answer proves nothing: unreadable, empty or another repository's.
pub(crate) async fn listed_where(
    git: &Path,
    project: &Path,
    path: &Path,
    is_wanted: impl Fn(Option<&str>) -> bool + Send + 'static,
) -> Option<bool> {
    let output = output_of(git, project, &LIST_ARGUMENTS).await.ok()?;
    let parsed = parse_listing(&output.standard_output);
    if parsed.is_empty() {
        return None;
    }
    let (project, path) = (project.to_path_buf(), path.to_path_buf());
    tokio::task::spawn_blocking(move || {
        let listed = checkout_in_place_of_git_directory(parsed, &project);
        if !names_its_own_path(&listed, &project) {
            return None;
        }
        let wanted = comparable(&path);
        Some(listed.iter().any(|worktree| {
            comparable(&worktree.folder) == wanted && is_wanted(worktree.branch.as_deref())
        }))
    })
    .await
    .ok()
    .flatten()
}

/// Records of NUL-ended fields, an empty field closing each; the first is the
/// main worktree. Free of the filesystem, so fixture text tests it.
pub(crate) fn parse_listing(porcelain: &[u8]) -> Vec<ListedWorktree> {
    let mut worktrees = Vec::new();
    let mut fields: Vec<(&[u8], &[u8])> = Vec::new();
    for field in porcelain.split(|byte| *byte == 0).chain([&[][..]]) {
        if !field.is_empty() {
            let space = field.iter().position(|byte| *byte == b' ');
            fields.push(space.map_or((field, &[][..]), |at| (&field[..at], &field[at + 1..])));
            continue;
        }
        let value = |key: &str| {
            fields
                .iter()
                .rev()
                .find(|(name, _)| *name == key.as_bytes())
                .map(|(_, value)| *value)
        };
        let text = |key: &str| value(key).map(String::from_utf8_lossy);
        if let Some(path) = value("worktree").filter(|path| !path.is_empty()) {
            worktrees.push(ListedWorktree {
                folder: PathBuf::from(OsStr::from_bytes(path)),
                head: text("HEAD").unwrap_or_default().into_owned(),
                branch: text("branch").map(|reference| short_local_branch(&reference)),
                is_primary: worktrees.is_empty(),
                is_locked: value("locked").is_some(),
                is_initializing: value("locked") == Some(b"initializing"),
                is_bare: value("bare").is_some(),
                created_at: None,
            });
        }
        fields.clear();
    }
    worktrees
}

fn short_local_branch(reference: &str) -> String {
    reference
        .strip_prefix("refs/heads/")
        .unwrap_or(reference)
        .to_owned()
}

/// A path as the filesystem resolves it, case folded where macOS's disk is;
/// its names are UTF-8 there, and any bytes elsewhere.
fn comparable(path: &Path) -> OsString {
    let resolved = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    if cfg!(target_os = "macos") {
        resolved.to_string_lossy().to_lowercase().into()
    } else {
        resolved.into_os_string()
    }
}

/// With its `.git` gone git walks up to an enclosing repository and lists
/// that one's worktrees; see worktrees/sidebar.md.
fn names_its_own_path(worktrees: &[ListedWorktree], project: &Path) -> bool {
    let own = comparable(project);
    worktrees
        .iter()
        .any(|worktree| comparable(&worktree.folder) == own)
}

/// git lists a submodule's checkout, or one made with `--separate-git-dir`,
/// by its git directory: the project whose `.git` file names it is that checkout.
fn checkout_in_place_of_git_directory(
    mut worktrees: Vec<ListedWorktree>,
    project: &Path,
) -> Vec<ListedWorktree> {
    let Some(main) = worktrees.first_mut() else {
        return worktrees;
    };
    if !main.is_primary || main.is_bare {
        return worktrees;
    }
    if let Some(named) = record_directory_from_git_file(project)
        && comparable(&named) == comparable(&main.folder)
    {
        main.folder = project.to_path_buf();
    }
    worktrees
}

/// Where a linked checkout's `.git` file says its record is.
pub(crate) fn record_directory_from_git_file(checkout: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(checkout.join(".git")).ok()?;
    let written = text.lines().next()?.strip_prefix("gitdir: ")?;
    Some(checkout.join(written))
}

fn dated_by_directory(mut worktree: ListedWorktree) -> ListedWorktree {
    worktree.created_at = std::fs::metadata(&worktree.folder)
        .and_then(|it| it.created())
        .ok();
    worktree
}

/// git's `initializing` is in the user's language, so a lock from before
/// `gitdir` over files with no index yet counts too.
fn judged_initializing(mut worktree: ListedWorktree) -> ListedWorktree {
    if !worktree.is_locked {
        return worktree;
    }
    let record = record_directory_from_git_file(&worktree.folder);
    let modified = |name: &str| {
        record
            .as_ref()
            .and_then(|record| std::fs::metadata(record.join(name)).ok())
            .and_then(|it| it.modified().ok())
    };
    let locked_at = modified("locked").or(worktree.created_at);
    if !worktree.is_initializing {
        let Some(record) = &record else {
            return worktree;
        };
        let (Some(locked), Some(linked)) = (locked_at, modified("gitdir")) else {
            return worktree;
        };
        if record.join("index").exists()
            || locked > linked
            || !has_checked_out_files(&worktree.folder)
        {
            return worktree;
        }
    }
    worktree.is_initializing = locked_at
        .and_then(|it| it.elapsed().ok())
        .is_some_and(|age| age < ABANDONED_ADD_AGE);
    worktree
}

/// `add --no-checkout` writes nothing beside `.git`.
fn has_checked_out_files(checkout: &Path) -> bool {
    std::fs::read_dir(checkout).is_ok_and(|entries| {
        entries
            .filter_map(Result::ok)
            .any(|entry| entry.file_name() != ".git")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_repository::{git_for_tests, git_in, repository};

    const PORCELAIN: &[u8] = b"worktree /Users/dev/demo\0HEAD a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0\0branch refs/heads/main\0\0\
worktree /Users/dev/demo-feat\0HEAD 9f8e7d6c5b4a39281706f5e4d3c2b1a098765432\0branch refs/heads/feat/tabs\0\0\
worktree /Users/dev/demo-detached\0HEAD 1a2e5c9b7d3f4e6a8c0b2d4f6e8a0c2e4f6a8b0c\0detached\0locked\0\0";

    #[cfg(target_os = "linux")]
    #[test]
    fn on_linux_folders_differing_only_in_case_are_different_worktrees() {
        let scratch = multishell_test_support::scratch::scratch_dir("case");
        std::fs::create_dir(scratch.path().join("Feat")).unwrap();
        std::fs::create_dir(scratch.path().join("feat")).unwrap();

        assert_ne!(
            comparable(&scratch.path().join("Feat")),
            comparable(&scratch.path().join("feat"))
        );
    }

    #[test]
    fn every_record_becomes_a_worktree_and_the_first_is_the_primary() {
        let worktrees = parse_listing(PORCELAIN);
        assert_eq!(worktrees.len(), 3);
        assert_eq!(
            worktrees.iter().map(|it| it.is_primary).collect::<Vec<_>>(),
            [true, false, false]
        );
    }

    #[test]
    fn branch_refs_are_shortened_and_a_detached_worktree_has_none() {
        let worktrees = parse_listing(PORCELAIN);
        assert_eq!(worktrees[0].branch.as_deref(), Some("main"));
        assert_eq!(worktrees[1].branch.as_deref(), Some("feat/tabs"));
        assert_eq!(worktrees[2].branch, None);
        assert!(worktrees[2].is_locked);
        assert!(!worktrees[2].is_initializing);
    }

    #[test]
    fn a_newline_or_a_space_inside_a_path_is_part_of_it() {
        let worktrees = parse_listing(
            b"worktree /Users/dev/my\nrepo\0HEAD 77\0branch refs/heads/odd\0\0\
worktree /Users/dev/My Projects/demo app\0HEAD 78\0branch refs/heads/main\0\0",
        );
        assert_eq!(worktrees[0].folder, Path::new("/Users/dev/my\nrepo"));
        assert_eq!(
            worktrees[1].folder,
            Path::new("/Users/dev/My Projects/demo app")
        );
    }

    #[test]
    fn a_folder_whose_name_is_not_utf8_is_listed_byte_for_byte() {
        let worktrees = parse_listing(b"worktree /srv/caf\xe9\0HEAD 1\0branch refs/heads/main\0\0");
        assert_eq!(worktrees[0].folder.as_os_str().as_bytes(), b"/srv/caf\xe9");
    }

    #[test]
    fn a_lock_saying_initializing_marks_a_worktree_git_is_still_making() {
        let worktrees = parse_listing(
            b"worktree /r\0HEAD 1\0branch refs/heads/main\0\0\
worktree /r-new\0HEAD 2\0branch refs/heads/new\0locked initializing\0\0\
worktree /r-held\0HEAD 3\0branch refs/heads/held\0locked kept for a demo\0prunable gone\0\0",
        );
        assert_eq!(
            worktrees
                .iter()
                .map(|it| it.is_initializing)
                .collect::<Vec<_>>(),
            [false, true, false]
        );
        assert!(worktrees[2].is_locked);
    }

    #[test]
    fn a_bare_repository_is_listed_with_no_branch() {
        let worktrees = parse_listing(
            b"worktree /r/repo.git\0bare\0\0worktree /r/main\0HEAD 4\0branch refs/heads/main\0\0",
        );
        assert!(worktrees[0].is_primary && worktrees[0].is_bare);
        assert_eq!(worktrees[0].branch, None);
        assert_eq!(worktrees[1].branch.as_deref(), Some("main"));
    }

    #[test]
    fn empty_or_odd_output_lists_nothing_and_never_panics() {
        assert!(parse_listing(b"").is_empty());
        assert!(parse_listing(b"\0\0\0").is_empty());
        assert!(parse_listing(b"worktree \0HEAD x\0\0").is_empty());
        assert_eq!(parse_listing(b"worktree /a").len(), 1);
    }

    #[tokio::test]
    async fn a_project_lists_its_own_checkout_first_then_its_linked_worktrees() {
        let (scratch, top) = repository();
        let linked = scratch.path().canonicalize().unwrap().join("widgets-feat");
        git_in(
            &top,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "feat",
                linked.to_str().unwrap(),
            ],
        );

        let worktrees = list_worktrees(&git_for_tests(), &top).await.unwrap();

        assert_eq!(worktrees.len(), 2);
        assert_eq!(worktrees[0].folder, top);
        assert_eq!(worktrees[1].branch.as_deref(), Some("feat"));
        assert!(worktrees[1].created_at.is_some() || cfg!(target_os = "linux"));
    }

    #[tokio::test]
    async fn a_folder_whose_git_is_gone_inside_another_repository_is_refused() {
        let (_scratch, top) = repository();
        let inner = top.join("inner");
        std::fs::create_dir(&inner).unwrap();

        let refusal = list_worktrees(&git_for_tests(), &inner).await.unwrap_err();

        assert!(refusal.0.contains("another repository"), "{refusal}");
    }

    #[tokio::test]
    async fn whether_a_path_is_listed_on_a_branch_is_read_from_git() {
        let (scratch, top) = repository();
        let linked = scratch.path().canonicalize().unwrap().join("widgets-x");
        git_in(
            &top,
            &["worktree", "add", "-q", "-b", "x", linked.to_str().unwrap()],
        );
        let git = git_for_tests();

        assert_eq!(listed_on(&git, &top, &linked, Some("x")).await, Some(true));
        assert_eq!(listed_on(&git, &top, &linked, Some("y")).await, Some(false));
        assert_eq!(
            listed_on(&git, &top, &top.join("nope"), None).await,
            Some(false)
        );
    }
}
