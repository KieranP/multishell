//! What a branch's reflog says of where it was made and what it has held.

use std::path::Path;

use super::{GitRefusal, REMOTE_PREFIX, lines, local_branch_ref, output_of};

/// What git writes as a branch is made: `branch: Created from origin/feat`.
const CREATED_FROM: &str = "branch: Created from ";

/// Every commit the branch has pointed at, as far back as its reflog goes.
pub(crate) async fn tips_held(
    git: &Path,
    project: &Path,
    branch: &str,
) -> Result<Vec<String>, GitRefusal> {
    entries(git, project, branch, "%H").await
}

/// What the branch was made from, as `git branch` was given it, `origin/feat`
/// say; `None` where its reflog does not go back to its making.
pub(crate) async fn start_point(
    git: &Path,
    project: &Path,
    branch: &str,
) -> Result<Option<String>, GitRefusal> {
    let subjects = entries(git, project, branch, "%gs").await?;
    Ok(subjects
        .last()
        .and_then(|oldest| oldest.strip_prefix(CREATED_FROM))
        .map(|made_from| {
            made_from
                .strip_prefix(REMOTE_PREFIX)
                .unwrap_or(made_from)
                .to_owned()
        }))
}

async fn entries(
    git: &Path,
    project: &Path,
    branch: &str,
    format: &str,
) -> Result<Vec<String>, GitRefusal> {
    let arguments = [
        "reflog".to_owned(),
        "show".to_owned(),
        format!("--format={format}"),
        local_branch_ref(branch),
        "--".to_owned(),
    ];
    let output = output_of(git, project, &arguments).await?;
    Ok(lines(&output.standard_output))
}

/// Whether any `log -g --format=%H %gs` entry records work of the branch's
/// own. A deny list of arrivals; anything unlisted reads as work.
pub(super) fn reflog_shows_work(output: &str) -> bool {
    output.split('\n').any(|line| {
        let entry = line.trim_matches(' ');
        let (tip, message) = entry.split_once(' ').unwrap_or((entry, ""));
        let message = message.trim();
        !message.is_empty() && !is_arrival(message, tip)
    })
}

/// Read as git writes them, `<action>: <detail>`. The detail is read only
/// for merge, pull and a rebase's finish, or a commit subject could pose as one.
fn is_arrival(message: &str, tip: &str) -> bool {
    let (action, detail) = message.split_once(':').unwrap_or((message, ""));
    let detail = detail.trim();
    // git writes a rename or copy as `Branch: renamed …`, capitalised.
    if matches!(action, "branch" | "Branch" | "reset" | "clone") || action.starts_with("fetch") {
        return true;
    }
    if action.ends_with("(finish)") && rebase_replayed_nothing(detail, tip) {
        return true;
    }
    (action.starts_with("merge") || action.starts_with("pull"))
        && detail.eq_ignore_ascii_case("Fast-forward")
}

/// `<ref> onto <id>`: a branch that came to rest on the commit it was rebased
/// onto had nothing to replay.
fn rebase_replayed_nothing(detail: &str, tip: &str) -> bool {
    let words: Vec<&str> = detail.split(' ').filter(|it| !it.is_empty()).collect();
    let [.., onto, target] = words.as_slice() else {
        return false;
    };
    *onto == "onto" && target.chars().all(|it| it.is_ascii_hexdigit()) && tip == *target
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_repository::{git_for_tests, git_in, repository};

    const FIRST: &str = "a621d32e17f5d6e0834f751f59a909aa98abe902";
    const SECOND: &str = "7a5b0c2c63a767f840f4fdac70999f0400b9a3c6";
    const THIRD: &str = "e4edd1eb5a49409362ada68b85768f06f348920b";

    fn work(text: &str) -> bool {
        reflog_shows_work(
            &text
                .replace("{1}", FIRST)
                .replace("{2}", SECOND)
                .replace("{3}", THIRD),
        )
    }

    #[test]
    fn a_reflog_says_whether_work_was_ever_made_on_the_branch() {
        assert!(!work("{1} branch: Created from main\n"));
        assert!(!work(
            "{2} merge origin/main: Fast-forward\n{1} branch: Created from main"
        ));
        assert!(!work(
            "{2} pull -q --rebase origin main: Fast-forward\n{1} branch: Created from main"
        ));
        assert!(!work(
            "{2} reset: moving to origin/main\n{1} branch: Created from main"
        ));
        assert!(!work(""));
        assert!(work("{2} commit: my work\n{1} branch: Created from main"));
        assert!(work("{2} commit (amend): my work, amended\n"));
        assert!(work(
            "{3} pull --rebase origin main (finish): refs/heads/feat onto {2}\n"
        ));
        assert!(work(
            "{2} merge origin/main: Merge made by the 'ort' strategy.\n"
        ));
        assert!(work("{2} something a later git writes: whatever it says\n"));
        assert!(work("{2} commit: Fast-forward\n"));
        assert!(!work("{2} fetch -q origin main:feat: storing head\n"));
        assert!(!work("{2} fetch origin main:feat: fast-forward\n"));
        assert!(!work("{1} clone: from /tmp/origin.git\n"));
    }

    #[test]
    fn a_line_separator_inside_a_ref_name_is_not_a_line_break() {
        assert!(!work(
            "{2} merge origin/fe\u{2028}at: Fast-forward\n{1} branch: Created from main\n"
        ));
    }

    #[test]
    fn a_renamed_or_copied_branch_with_no_commits_of_its_own_has_no_work() {
        assert!(!work(
            "{1} Branch: renamed refs/heads/feat-a to refs/heads/feat-b\n\
             {1} branch: Created from main"
        ));
        assert!(!work(
            "{1} Branch: copied refs/heads/feat-a to refs/heads/feat-b\n\
             {1} branch: Created from main"
        ));
        assert!(work(
            "{2} Branch: renamed refs/heads/feat-a to refs/heads/feat-b\n{2} commit: own\n\
             {1} branch: Created from main"
        ));
    }

    #[test]
    fn a_rebase_that_replayed_nothing_is_an_arrival() {
        assert!(!work(
            "{2} rebase (finish): refs/heads/feat onto {2}\n{1} branch: Created from main"
        ));
        assert!(work(
            "{3} rebase (finish): refs/heads/feat onto {2}\n{2} commit: own\n\
             {1} branch: Created from main"
        ));
        assert!(!work("{2} rebase -i (finish): refs/heads/feat onto {2}\n"));
        assert!(work("{2} rebase (finish): refs/heads/feat onto\n"));
        assert!(work(&format!(
            "{SECOND} rebase (finish): refs/heads/feat onto {}\n",
            &SECOND[..7]
        )));
        assert!(work("{2} rebase (start): checkout main\n"));
        assert!(!work("{2} merge finished: Fast-forward\n"));
    }

    #[tokio::test]
    async fn a_branch_names_what_it_was_made_from_and_each_commit_it_held() {
        let (_scratch, top) = repository();
        let first = git_in(&top, &["rev-parse", "HEAD"]);
        git_in(&top, &["update-ref", "refs/remotes/origin/theirs", "HEAD"]);
        git_in(
            &top,
            &[
                "branch",
                "-q",
                "--no-track",
                "mine",
                "refs/remotes/origin/theirs",
            ],
        );
        git_in(&top, &["checkout", "-q", "mine"]);
        git_in(&top, &["commit", "-q", "--allow-empty", "-m", "second"]);
        let second = git_in(&top, &["rev-parse", "HEAD"]);
        let git = git_for_tests();

        assert_eq!(
            start_point(&git, &top, "mine").await.unwrap().as_deref(),
            Some("origin/theirs")
        );
        assert_eq!(
            tips_held(&git, &top, "mine").await.unwrap(),
            [second, first]
        );
    }

    #[tokio::test]
    async fn a_reflog_is_read_beside_a_file_named_like_the_ref_and_past_what_was_reset_away() {
        let (_scratch, top) = repository();
        let start = git_in(&top, &["rev-parse", "HEAD"]);
        git_in(&top, &["checkout", "-q", "-b", "feat"]);
        git_in(&top, &["commit", "-q", "--allow-empty", "-m", "left"]);
        let left = git_in(&top, &["rev-parse", "HEAD"]);
        git_in(&top, &["reset", "-q", "--hard", &start]);
        std::fs::create_dir_all(top.join("refs/heads")).unwrap();
        std::fs::write(top.join("refs/heads/feat"), "").unwrap();

        let held = tips_held(&git_for_tests(), &top, "feat").await.unwrap();

        assert_eq!(held.first(), Some(&start));
        assert!(held.contains(&left), "{held:?}");
    }

    #[tokio::test]
    async fn a_branch_with_no_reflog_held_nothing_and_one_not_there_fails_the_read() {
        let (_scratch, top) = repository();
        git_in(&top, &["branch", "feat"]);
        std::fs::remove_file(top.join(".git/logs/refs/heads/feat")).unwrap();
        let git = git_for_tests();

        let unlogged = tips_held(&git, &top, "feat").await;
        let missing = tips_held(&git, &top, "missing").await;

        assert_eq!(unlogged, Ok(Vec::new()));
        assert!(missing.is_err(), "{missing:?}");
    }
}
