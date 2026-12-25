//! Auto Rename's read of a branch: commits and the index against the merge base, so unstaged and
//! untracked work is left out. See docs/design/agents/auto-rename.md.

use std::path::Path;

use super::head::{current_branch_ref, empty_tree, head_commit};
use super::merge_base::merge_base;
use super::ref_names::short_local_branch;
use super::{DefaultBranch, GitRefusal, lines, output_of};

const SUBJECT_LIMIT: usize = 50;
/// About 5,000 tokens of diff, a small part of any listed model's window.
pub const DIFF_BYTE_LIMIT: usize = 20_000;
const DIFFSTAT_FILE_LIMIT: usize = 60;

/// What Auto Rename tells the agent about a branch.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RenameMaterial {
    /// `HEAD`'s branch as this read found it, `None` when detached: the
    /// app's listing may not have seen a checkout yet.
    pub branch: Option<String>,
    /// Newest first.
    pub subjects: Vec<String>,
    pub diffstat: String,
    pub diff: String,
    /// The diff stops short of the whole, so a large branch fits a model.
    pub is_diff_cut: bool,
}

impl RenameMaterial {
    /// Nothing committed or staged: no name can come of it.
    pub fn is_empty(&self) -> bool {
        self.subjects.is_empty() && self.diffstat.is_empty()
    }
}

/// `None` where the branch shares no history with `base`, which leaves
/// nothing to compare; refused where git cannot say.
pub async fn rename_material(
    git: &Path,
    worktree: &Path,
    base: &DefaultBranch,
    diff_byte_limit: usize,
) -> Result<Option<RenameMaterial>, GitRefusal> {
    let Some((start, has_commits)) = rename_start(git, worktree, base).await? else {
        return Ok(None);
    };
    let range = format!("{start}..HEAD");
    let subject_count = format!("--max-count={SUBJECT_LIMIT}");
    let log_arguments = [
        "log",
        "--no-merges",
        "--format=%s",
        &subject_count,
        &range,
        "--",
    ];
    let stat_count = format!("--stat-count={DIFFSTAT_FILE_LIMIT}");
    // One diff for the stat and the patch; a repository's diff drivers run programs.
    let diff_arguments = [
        "--no-optional-locks",
        "diff",
        "--cached",
        "--no-color",
        "--no-ext-diff",
        "--no-textconv",
        "--stat=100",
        &stat_count,
        "--patch",
        &start,
        "--",
    ];
    let (subjects, diff, branch) = tokio::join!(
        async {
            if has_commits {
                output_of(git, worktree, &log_arguments)
                    .await
                    .map(|output| lines(&output.standard_output))
            } else {
                Ok(Vec::new())
            }
        },
        output_of(git, worktree, &diff_arguments),
        current_branch_ref(git, worktree),
    );
    let diff = diff?.standard_output;
    let (stat, patch) = split_stat_and_patch(&diff);
    let cut = cut_at_line(patch, diff_byte_limit);
    let branch = branch?.map(|reference| short_local_branch(&reference).to_owned());
    // A NUL would end the prompt's argument there, argv being C strings.
    let without_nul: Vec<u8> = cut.iter().copied().filter(|byte| *byte != 0).collect();
    Ok(Some(RenameMaterial {
        branch,
        subjects: subjects?,
        diffstat: String::from_utf8_lossy(stat).trim().to_owned(),
        diff: String::from_utf8_lossy(&without_nul).into_owned(),
        is_diff_cut: cut.len() < patch.len(),
    }))
}

/// The merge base, or the empty tree for a branch with no commit yet so its
/// staged files still name it; `None` where it shares no history with `base`.
async fn rename_start(
    git: &Path,
    worktree: &Path,
    base: &DefaultBranch,
) -> Result<Option<(String, bool)>, GitRefusal> {
    if let Some(merge_base) = merge_base(git, worktree, &base.full_name).await? {
        return Ok(Some((merge_base, true)));
    }
    if head_commit(git, worktree).await?.is_some() {
        return Ok(None);
    }
    Ok(Some((empty_tree(git, worktree).await?, false)))
}

/// The stat before the patch's first file header, which opens a line, so a
/// path spelling one in the stat is not taken for it.
fn split_stat_and_patch(output: &[u8]) -> (&[u8], &[u8]) {
    const HEADER: &[u8] = b"\ndiff --git ";
    match output.windows(HEADER.len()).position(|it| it == HEADER) {
        Some(found) => output.split_at(found + 1),
        None => (output, &[]),
    }
}

/// The whole lines that fit in `limit` bytes, so no character is split.
fn cut_at_line(bytes: &[u8], limit: usize) -> &[u8] {
    if bytes.len() <= limit {
        return bytes;
    }
    let head = &bytes[..limit];
    match head.iter().rposition(|byte| *byte == b'\n') {
        Some(last_break) => &head[..=last_break],
        None => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan_branches;
    use crate::test_repository::{git_for_tests, git_in, logging_git, repository, write_file};

    async fn base_of(top: &Path) -> DefaultBranch {
        scan_branches(&git_for_tests(), top, None)
            .await
            .and_then(|scan| scan.default_branch)
            .expect("main as the base")
    }

    async fn material(top: &Path, limit: usize) -> Option<RenameMaterial> {
        let base = base_of(top).await;
        rename_material(&git_for_tests(), top, &base, limit)
            .await
            .unwrap()
    }

    fn commit(top: &Path, message: &str, file: &str, text: &str) {
        write_file(top, file, text);
        git_in(top, &["add", file]);
        git_in(top, &["commit", "-q", "-m", message]);
    }

    #[tokio::test]
    async fn the_branch_is_named_plain_beside_a_tag_of_the_same_name() {
        let (_scratch, top) = repository();
        git_in(&top, &["checkout", "-q", "-b", "work"]);
        commit(&top, "Add export", "export.txt", "csv\n");
        git_in(&top, &["tag", "work"]);

        let read = material(&top, DIFF_BYTE_LIMIT).await.unwrap();

        assert_eq!(read.branch.as_deref(), Some("work"));
    }

    #[tokio::test]
    async fn commits_and_staged_changes_are_read_but_unstaged_and_new_files_are_not() {
        let (_scratch, top) = repository();
        commit(&top, "seed", "a.txt", "one\n");
        git_in(&top, &["checkout", "-q", "-b", "work"]);
        commit(&top, "Add billing export", "export.txt", "csv\n");
        write_file(&top, "staged.txt", "staged\n");
        git_in(&top, &["add", "staged.txt"]);
        write_file(&top, "a.txt", "one\nunstaged\n");
        write_file(&top, "new.txt", "untracked\n");

        let read = material(&top, DIFF_BYTE_LIMIT).await.unwrap();

        assert_eq!(read.subjects, ["Add billing export"]);
        assert!(read.diffstat.contains("export.txt") && read.diffstat.contains("staged.txt"));
        assert!(read.diff.contains("+csv") && read.diff.contains("+staged"));
        assert!(!read.diffstat.contains("a.txt") && !read.diff.contains("unstaged"));
        assert!(!read.diffstat.contains("new.txt"));
        assert!(!read.is_empty());
    }

    #[tokio::test]
    async fn a_branch_with_nothing_committed_or_staged_has_nothing_to_name_from() {
        let (_scratch, top) = repository();
        git_in(&top, &["checkout", "-q", "-b", "work"]);
        write_file(&top, "a.txt", "unstaged\n");

        let read = material(&top, DIFF_BYTE_LIMIT).await.unwrap();

        assert!(read.is_empty());
        assert!(read.diff.is_empty());
    }

    #[tokio::test]
    async fn a_long_diff_is_cut_at_a_line_within_its_limit_and_says_so() {
        let (_scratch, top) = repository();
        git_in(&top, &["checkout", "-q", "-b", "work"]);
        let text: String = (1..=400).map(|index| format!("line {index}\n")).collect();
        commit(&top, "Big", "big.txt", &text);

        let read = material(&top, 500).await.unwrap();

        assert!(read.is_diff_cut);
        assert!(read.diff.len() <= 500);
        assert!(read.diff.ends_with('\n'));
        assert!(!read.diff.contains("line 400"));
    }

    #[tokio::test]
    async fn a_path_spelling_a_file_header_leaves_the_stat_whole() {
        let (_scratch, top) = repository();
        git_in(&top, &["checkout", "-q", "-b", "work"]);
        write_file(&top, "diff --git x.txt", "x\n");
        write_file(&top, "b.txt", "b\n");
        git_in(&top, &["add", "."]);

        let read = material(&top, DIFF_BYTE_LIMIT).await.unwrap();

        assert!(read.diffstat.contains("2 files changed"), "{read:?}");
        assert!(read.diff.starts_with("diff --git a/"));
    }

    #[tokio::test]
    async fn a_diff_within_its_limit_is_whole() {
        let (_scratch, top) = repository();
        git_in(&top, &["checkout", "-q", "-b", "work"]);
        commit(&top, "Small", "small.txt", "one\n");

        let read = material(&top, DIFF_BYTE_LIMIT).await.unwrap();

        assert!(!read.is_diff_cut);
        assert!(read.diff.contains("+one"));
    }

    #[tokio::test]
    async fn a_branch_sharing_no_history_with_its_base_has_no_material_at_all() {
        let (_scratch, top) = repository();
        git_in(&top, &["checkout", "-q", "--orphan", "fresh"]);
        commit(&top, "Start over", "new.txt", "new\n");

        assert_eq!(material(&top, DIFF_BYTE_LIMIT).await, None);
    }

    #[tokio::test]
    async fn a_head_git_cannot_read_is_a_refusal_and_not_a_branch_with_no_commit() {
        let (scratch, top) = repository();
        git_in(&top, &["checkout", "-q", "--orphan", "fresh"]);
        commit(&top, "Start over", "new.txt", "new\n");
        let base = base_of(&top).await;
        let git = logging_git(
            scratch.path(),
            "case \"$*\" in *'--quiet HEAD') exit 128;; esac\nexec \"$GIT\" \"$@\"",
        );

        let read = rename_material(&git, &top, &base, DIFF_BYTE_LIMIT).await;

        assert!(read.is_err(), "{read:?}");
    }

    #[tokio::test]
    async fn a_branch_git_cannot_name_is_a_refusal_and_not_a_detached_head() {
        let (scratch, top) = repository();
        git_in(&top, &["checkout", "-q", "-b", "work"]);
        commit(&top, "Add export", "export.txt", "csv\n");
        let base = base_of(&top).await;
        let git = logging_git(
            scratch.path(),
            "case \"$1\" in symbolic-ref) exit 128;; esac\nexec \"$GIT\" \"$@\"",
        );

        let read = rename_material(&git, &top, &base, DIFF_BYTE_LIMIT).await;

        assert!(read.is_err(), "{read:?}");
    }

    #[tokio::test]
    async fn merge_commits_are_not_subjects() {
        let (_scratch, top) = repository();
        git_in(&top, &["checkout", "-q", "-b", "work"]);
        commit(&top, "Add export", "export.txt", "csv\n");
        git_in(&top, &["checkout", "-q", "main"]);
        commit(&top, "Main moves", "main.txt", "m\n");
        git_in(&top, &["checkout", "-q", "work"]);
        git_in(
            &top,
            &[
                "merge",
                "-q",
                "--no-edit",
                "-m",
                "Merge main into work",
                "main",
            ],
        );

        let read = material(&top, DIFF_BYTE_LIMIT).await.unwrap();

        assert_eq!(read.subjects, ["Add export"]);
    }

    #[tokio::test]
    async fn a_branch_with_no_commit_yet_is_read_from_its_staged_files() {
        let (_scratch, top) = repository();
        git_in(&top, &["checkout", "-q", "--orphan", "fresh"]);
        write_file(&top, "first.txt", "staged\n");
        git_in(&top, &["add", "first.txt"]);

        let read = material(&top, DIFF_BYTE_LIMIT).await.unwrap();

        assert!(read.subjects.is_empty());
        assert!(read.diffstat.contains("first.txt"));
        assert!(read.diff.contains("+staged"));
    }

    #[tokio::test]
    async fn a_nul_in_a_text_diff_is_taken_out_so_the_prompt_is_not_cut_at_it() {
        let (_scratch, top) = repository();
        git_in(&top, &["checkout", "-q", "-b", "work"]);
        write_file(
            &top,
            "late-nul.txt",
            format!("{}\0tail\n", "a".repeat(9_000)),
        );
        git_in(&top, &["add", "late-nul.txt"]);

        let read = material(&top, DIFF_BYTE_LIMIT).await.unwrap();

        assert!(read.diff.contains("tail"));
        assert!(!read.diff.contains('\0'));
    }
}
