//! What a file tab diffs its file against, and the git runs that read it:
//! see docs/design/files/modified-and-branch.md.

use crate::diff_algorithm::algorithm_option;
use std::path::Path;

use multishell_core::model::settings::DiffAlgorithm;

use super::head::{empty_tree, head_commit, object_id};
use super::merge_base::merge_base;
use super::{ChangesSince, GitRefusal, output_of, run};

/// Every line in context: git takes larger values, but 4294967296 wraps to none.
const WHOLE_FILE_CONTEXT: &str = "--unified=2147483647";

/// The commit the file on disk is diffed against, `HEAD` where `None`, the
/// file's size there, and whether a changed line says staged or not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommittedSide {
    pub commit: Option<String>,
    pub size: Option<u64>,
    /// Not against an older commit than `HEAD`, whose changes the index holds too.
    pub marks_staging: bool,
}

/// One file's changes as git printed them, in the file's own bytes.
pub struct FilePatches {
    /// The commit against the file on disk: what a tab draws.
    pub on_disk: Vec<u8>,
    /// The commit against the index; `None` against an older commit.
    pub staged: Option<Vec<u8>>,
}

/// The merge base with the base branch for the worktree's own file, else
/// `HEAD`; `Err` where git cannot say which.
pub async fn resolved_side(
    git: &Path,
    folder: &Path,
    path: &str,
    since: &ChangesSince,
    is_own_repository: bool,
    is_gone: bool,
) -> Result<CommittedSide, GitRefusal> {
    let commit = match since {
        ChangesSince::BranchedFrom(base) if is_own_repository => {
            branch_commit(git, folder, base).await?
        }
        _ => None,
    };
    let size = committed_size(git, folder, path, commit.as_deref()).await?;
    if commit.is_none() || size.is_some() || !is_gone {
        return Ok(CommittedSide {
            marks_staging: commit.is_none(),
            commit,
            size,
        });
    }
    // Added by the branch and deleted, `HEAD`'s copy is shown removed, staging unmarked.
    let size = committed_size(git, folder, path, None).await?;
    Ok(CommittedSide {
        commit: None,
        size,
        marks_staging: false,
    })
}

/// The merge base with `base`; `None` where that is `HEAD`, whose staging the index
/// tells exactly, or where no history is shared.
async fn branch_commit(
    git: &Path,
    folder: &Path,
    base: &str,
) -> Result<Option<String>, GitRefusal> {
    let (found, head) = tokio::try_join!(merge_base(git, folder, base), head_commit(git, folder))?;
    Ok(found.filter(|found| Some(found) != head.as_ref()))
}

/// The file's size in `commit`, else `HEAD`; `None` where it is not there or
/// there is no commit yet.
async fn committed_size(
    git: &Path,
    folder: &Path,
    path: &str,
    commit: Option<&str>,
) -> Result<Option<u64>, GitRefusal> {
    object_size(git, folder, &committed_object(path, commit)).await
}

fn committed_object(path: &str, commit: Option<&str>) -> String {
    format!("{}:{path}", commit.unwrap_or("HEAD"))
}

/// `None` where git has no object of that name.
async fn object_size(git: &Path, folder: &Path, object: &str) -> Result<Option<u64>, GitRefusal> {
    let arguments = ["--literal-pathspecs", "cat-file", "-s", object];
    let output = run(git, folder, &arguments).await?;
    if output.succeeded() {
        let size = String::from_utf8_lossy(&output.standard_output)
            .trim()
            .parse()
            .map_err(|_| GitRefusal::of(&output, &arguments))?;
        return Ok(Some(size));
    }
    // A missing path or an unborn `HEAD` both say the object is not valid, and a submodule's
    // commit is in its own repository, so git has no info on it here.
    let said = String::from_utf8_lossy(&output.standard_error);
    let is_missing = said.contains("does not exist")
        || said.contains("exists on disk, but not in")
        || said.contains("Not a valid object name")
        || said.contains("invalid object name")
        || said.contains("could not get object info");
    match is_missing {
        true => Ok(None),
        false => Err(GitRefusal::of(&output, &arguments)),
    }
}

/// The id of the copy in `commit` or `HEAD`, the same for as long as its bytes are; `None` where
/// there is none.
pub async fn committed_object_id(
    git: &Path,
    folder: &Path,
    path: &str,
    commit: Option<&str>,
) -> Result<Option<String>, GitRefusal> {
    object_id(git, folder, &committed_object(path, commit)).await
}

pub async fn object_bytes(git: &Path, folder: &Path, object: &str) -> Result<Vec<u8>, GitRefusal> {
    let arguments = ["cat-file", "blob", object];
    Ok(output_of(git, folder, &arguments).await?.standard_output)
}

/// git's copy of a file gone from disk, by the name git knows it by.
pub struct StoredCopy {
    pub object: String,
    pub size: u64,
}

/// The index's copy, else `HEAD`'s; `None` too where git could not say.
pub async fn stored_copy(git: &Path, folder: &Path, path: &str) -> Option<StoredCopy> {
    // `:0:`, as `:1:notes.txt` alone names stage one of `notes.txt`.
    for object in [format!(":0:{path}"), committed_object(path, None)] {
        if let Ok(Some(size)) = object_size(git, folder, &object).await {
            return Some(StoredCopy { object, size });
        }
    }
    None
}

/// The two states of one file that a git run compares.
enum Compared<'a> {
    CommitToIndex(&'a str),
    IndexToDisk,
    CommitToDisk(&'a str),
}

impl<'a> Compared<'a> {
    /// The words that name both to git.
    fn sides(&self) -> Vec<&'a str> {
        match self {
            Compared::CommitToIndex(base) => vec!["--cached", base],
            Compared::IndexToDisk => vec![],
            Compared::CommitToDisk(base) => vec![base],
        }
    }
}

/// What git printed of one file's changes since a commit.
struct SinceCommit {
    on_disk: Vec<u8>,
    in_index: Vec<u8>,
}

/// Asks from the commit to the disk only where the index differs from both: Apple's git 2.54 takes
/// 1.4 s for that in a checkout of 60,000 files. See docs/design/files/modified-and-branch.md.
async fn since_commit(
    git: &Path,
    folder: &Path,
    base: &str,
    arguments_for: impl Fn(Compared) -> Vec<String>,
) -> Result<SinceCommit, GitRefusal> {
    let printed = |compared| {
        let arguments = arguments_for(compared);
        async move {
            let output = output_of(git, folder, &arguments).await?;
            Ok(output.standard_output)
        }
    };
    let (in_index, past_index) = tokio::try_join!(
        printed(Compared::CommitToIndex(base)),
        printed(Compared::IndexToDisk)
    )?;
    let on_disk = if in_index.is_empty() {
        past_index
    } else if past_index.is_empty() {
        in_index.clone()
    } else {
        printed(Compared::CommitToDisk(base)).await?
    };
    Ok(SinceCommit { on_disk, in_index })
}

/// The fixed settings keep a user's config out of the parser, and the algorithm
/// is the badge's, so the tab counts alike.
fn patch_arguments(compared: Compared, path: &str, algorithm: DiffAlgorithm) -> Vec<String> {
    let algorithm = algorithm_option(algorithm);
    let command = match compared {
        Compared::CommitToIndex(_) | Compared::CommitToDisk(_) => "diff-index",
        Compared::IndexToDisk => "diff-files",
    };
    let mut arguments = vec![
        "-c",
        "diff.suppressBlankEmpty=false",
        "--no-optional-locks",
        "--literal-pathspecs",
        command,
        "-p",
        "--no-ext-diff",
        "--no-textconv",
        "--no-color",
        "--no-renames",
        &algorithm,
        "--src-prefix=a/",
        "--dst-prefix=b/",
        WHOLE_FILE_CONTEXT,
    ];
    arguments.extend(compared.sides());
    arguments.extend(["--", path]);
    arguments.into_iter().map(str::to_owned).collect()
}

/// Against `commit`, else `HEAD` or the empty tree with the index's diff
/// beside it; neither command writes to the index.
pub async fn patches(
    git: &Path,
    folder: &Path,
    path: &str,
    commit: Option<&str>,
    algorithm: DiffAlgorithm,
) -> Result<FilePatches, GitRefusal> {
    let base = diff_base(git, folder, commit).await?;
    let printed = since_commit(git, folder, &base, |compared| {
        patch_arguments(compared, path, algorithm)
    })
    .await?;
    Ok(FilePatches {
        on_disk: printed.on_disk,
        staged: commit.is_none().then_some(printed.in_index),
    })
}

/// `git diff`, as `diff-index` lists a file only touched.
fn letter_arguments(compared: Compared, path: &str) -> Vec<String> {
    let mut arguments = vec![
        "--no-optional-locks",
        "--literal-pathspecs",
        "diff",
        "--name-status",
        "--no-ext-diff",
        "--no-renames",
    ];
    arguments.extend(compared.sides());
    arguments.extend(["--", path]);
    arguments.into_iter().map(str::to_owned).collect()
}

/// git's letter for the file since `commit`, else `HEAD`; `None` where it is as committed or git
/// has none.
pub async fn change_letter(
    git: &Path,
    folder: &Path,
    path: &str,
    commit: Option<&str>,
) -> Result<Option<char>, GitRefusal> {
    let base = diff_base(git, folder, commit).await?;
    let printed = since_commit(git, folder, &base, |compared| {
        letter_arguments(compared, path)
    })
    .await?;
    Ok(printed.on_disk.first().map(|letter| char::from(*letter)))
}

/// `commit`, else `HEAD`, or the empty tree's id where `HEAD` is unborn.
async fn diff_base(git: &Path, folder: &Path, commit: Option<&str>) -> Result<String, GitRefusal> {
    if let Some(commit) = commit {
        return Ok(commit.to_owned());
    }
    if head_commit(git, folder).await?.is_some() {
        return Ok("HEAD".to_owned());
    }
    empty_tree(git, folder).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_repository::{commit_file, git_for_tests, git_in, repository, scripted_git};

    #[tokio::test]
    async fn a_worktrees_own_file_counts_from_the_merge_base_and_a_submodules_from_head() {
        let (_scratch, top) = repository();
        commit_file(&top, "a.txt", "one\n");
        let forked_at = git_in(&top, &["rev-parse", "HEAD"]);
        git_in(&top, &["checkout", "-q", "-b", "feat"]);
        commit_file(&top, "a.txt", "one\ntwo\n");
        let since = ChangesSince::BranchedFrom("refs/heads/main".to_owned());
        let git = git_for_tests();

        let own = resolved_side(&git, &top, "a.txt", &since, true, false).await;
        let submodules = resolved_side(&git, &top, "a.txt", &since, false, false).await;

        assert_eq!(
            own,
            Ok(CommittedSide {
                commit: Some(forked_at),
                size: Some(4),
                marks_staging: false,
            })
        );
        assert_eq!(
            submodules,
            Ok(CommittedSide {
                commit: None,
                size: Some(8),
                marks_staging: true,
            })
        );
    }

    #[tokio::test]
    async fn a_new_file_has_no_committed_size_where_git_takes_the_systems_language() {
        let (scratch, top) = repository();
        let git = scripted_git(
            scratch.path(),
            "if [ -z \"${LC_ALL-}${LC_MESSAGES-}${LANG-}\" ]; then
                echo \"Schwerwiegend: Pfad 'new.txt' existiert nicht in 'HEAD'\" >&2
                exit 128
            fi
            exec \"$GIT\" \"$@\"",
        );

        let size = committed_size(&git, &top, "new.txt", None).await;

        assert_eq!(size, Ok(None));
    }

    #[tokio::test]
    async fn a_file_named_like_an_index_stage_is_read_by_its_own_name() {
        let (_scratch, top) = repository();
        commit_file(&top, "1:notes.txt", "mine\n");
        let git = git_for_tests();

        let copy = stored_copy(&git, &top, "1:notes.txt").await.unwrap();

        assert_eq!(copy.size, 5);
        assert_eq!(
            object_bytes(&git, &top, &copy.object).await.unwrap(),
            b"mine\n"
        );
    }

    #[tokio::test]
    async fn a_new_file_before_the_first_commit_is_diffed_against_an_empty_tree() {
        let (_scratch, top) = repository();
        git_in(&top, &["checkout", "-q", "--orphan", "unborn"]);
        std::fs::write(top.join("a.txt"), "one\n").unwrap();
        git_in(&top, &["add", "a.txt"]);
        let git = git_for_tests();

        let letter = change_letter(&git, &top, "a.txt", None).await;
        let patches = patches(&git, &top, "a.txt", None, DiffAlgorithm::default())
            .await
            .unwrap();

        assert_eq!(letter, Ok(Some('A')));
        assert!(patches.on_disk.ends_with(b"+one\n"));
        assert_eq!(patches.staged, Some(patches.on_disk));
    }

    /// One that fails on a diff from a commit to the file on disk.
    fn git_without_commit_to_disk(scratch: &Path) -> std::path::PathBuf {
        scripted_git(
            scratch,
            "case \" $* \" in
                *' --cached '*|*' diff-files '*) ;;
                *' diff-index '*|*' diff '*' HEAD '*) echo 'compared with the disk' >&2; exit 1 ;;
            esac
            exec \"$GIT\" \"$@\"",
        )
    }

    #[tokio::test]
    async fn a_file_changed_only_on_disk_or_only_in_the_index_is_read_without_the_slow_diff() {
        let (scratch, top) = repository();
        for path in ["clean.txt", "edited.txt", "staged.txt"] {
            commit_file(&top, path, "one\n");
        }
        std::fs::write(top.join("staged.txt"), "two\n").unwrap();
        git_in(&top, &["add", "staged.txt"]);
        std::fs::write(top.join("edited.txt"), "two\n").unwrap();
        let git = git_without_commit_to_disk(scratch.path());

        for (path, is_changed, is_staged) in [
            ("clean.txt", false, false),
            ("edited.txt", true, false),
            ("staged.txt", true, true),
        ] {
            let patches = patches(&git, &top, path, None, DiffAlgorithm::default())
                .await
                .unwrap();
            let letter = change_letter(&git, &top, path, None).await;

            assert_eq!(
                patches.on_disk.ends_with(b"-one\n+two\n"),
                is_changed,
                "{path}"
            );
            assert_eq!(
                patches.staged.is_some_and(|it| !it.is_empty()),
                is_staged,
                "{path}"
            );
            assert_eq!(letter, Ok(is_changed.then_some('M')), "{path}");
        }
    }

    #[tokio::test]
    async fn a_file_staged_and_then_edited_is_diffed_from_the_commit_to_the_disk() {
        let (_scratch, top) = repository();
        commit_file(&top, "a.txt", "one\n");
        std::fs::write(top.join("a.txt"), "two\n").unwrap();
        git_in(&top, &["add", "a.txt"]);
        std::fs::write(top.join("a.txt"), "three\n").unwrap();
        let git = git_for_tests();

        let edited = patches(&git, &top, "a.txt", None, DiffAlgorithm::default())
            .await
            .unwrap();
        std::fs::write(top.join("a.txt"), "one\n").unwrap();
        let put_back = patches(&git, &top, "a.txt", None, DiffAlgorithm::default())
            .await
            .unwrap();

        assert!(edited.on_disk.ends_with(b"-one\n+three\n"));
        assert!(edited.staged.unwrap().ends_with(b"-one\n+two\n"));
        assert!(put_back.on_disk.is_empty());
        assert_eq!(change_letter(&git, &top, "a.txt", None).await, Ok(None));
    }
}
