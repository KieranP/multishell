//! Which of a scan's upstreams are a branch's own: not a stale remote branch
//! of its name, nor one it was cut from. See docs/design/services/branch-matching.md.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use multishell_git::{BranchUpstream, PublishedBranches, start_point, tips_held};

/// What the reflogs answered, kept while a worktree has the branch out.
#[derive(Clone, Debug, Default)]
pub(super) struct ReflogAnswers {
    published_checks: HashMap<String, PublishedCheck>,
    /// What a branch was made from does not change.
    start_points: HashMap<String, Option<String>>,
}

/// A reflog grows only as its branch does, so it stands until a tip moves.
#[derive(Clone, Debug)]
struct PublishedCheck {
    branch_tip: String,
    remote_tip: String,
    counts_as_published: bool,
}

/// `made_here` are the branches of worktrees in the folder the app makes them
/// in: one a user made elsewhere follows by choice.
pub(super) async fn own_upstreams(
    git: &Path,
    project: &Path,
    published: PublishedBranches,
    trunk: &str,
    made_here: &HashSet<String>,
    answers: &mut ReflogAnswers,
) -> HashMap<String, BranchUpstream> {
    answers
        .published_checks
        .retain(|branch, _| published.contains_key(branch));
    answers
        .start_points
        .retain(|branch, _| published.contains_key(branch));
    let mut upstreams = HashMap::new();
    for (branch, scanned) in published {
        let own_name = match scanned.untracked_own_name {
            // No branch reuses the trunk's name, so its remote one is its own.
            Some(own)
                if branch == trunk
                    || counts_as_published(git, project, &branch, &scanned.tip, &own, answers)
                        .await =>
            {
                Some(own)
            }
            _ => None,
        };
        if let Some(upstream) = own_name.or(scanned.followed) {
            upstreams.insert(branch, upstream);
        }
    }
    for branch in made_here {
        let Some(upstream) = upstreams.get(branch) else {
            continue;
        };
        if upstream.branch == *branch || upstream.branch == trunk {
            continue;
        }
        let followed = upstream.remote_tracking_name();
        if made_from(git, project, branch, answers).await == Some(followed) {
            upstreams.remove(branch);
        }
    }
    // A branch cut from the trunk tracks it until first pushed; the trunk's
    // pull requests and runs are not its own.
    upstreams.retain(|branch, upstream| upstream.branch != trunk || branch == trunk);
    upstreams
}

/// A failed read is not a verdict, and no reflog says nothing: the scan's stands.
async fn counts_as_published(
    git: &Path,
    project: &Path,
    branch: &str,
    branch_tip: &str,
    own_name: &BranchUpstream,
    answers: &mut ReflogAnswers,
) -> bool {
    let Some(remote_tip) = &own_name.tip else {
        return true;
    };
    if let Some(known) = answers.published_checks.get(branch)
        && known.remote_tip == *remote_tip
        && known.branch_tip == branch_tip
    {
        return known.counts_as_published;
    }
    let Ok(held) = tips_held(git, project, branch).await else {
        return true;
    };
    let counts_as_published = held.is_empty() || held.contains(remote_tip);
    answers.published_checks.insert(
        branch.to_owned(),
        PublishedCheck {
            branch_tip: branch_tip.to_owned(),
            remote_tip: remote_tip.clone(),
            counts_as_published,
        },
    );
    counts_as_published
}

/// A read git failed is not kept, so the next scan asks.
async fn made_from(
    git: &Path,
    project: &Path,
    branch: &str,
    answers: &mut ReflogAnswers,
) -> Option<String> {
    if let Some(known) = answers.start_points.get(branch) {
        return known.clone();
    }
    let made_from = start_point(git, project, branch).await.ok()?;
    answers
        .start_points
        .insert(branch.to_owned(), made_from.clone());
    made_from
}

#[cfg(test)]
mod tests {
    use multishell_git::test_repository::{git_in, logged_calls, logging_git, repository};
    use multishell_git::{branch_refs, published_branches};

    use super::*;

    struct Scanned {
        _scratch: tempfile::TempDir,
        top: std::path::PathBuf,
        answers: ReflogAnswers,
    }

    impl Scanned {
        /// `origin` with `main`, and a merged branch `theirs` one commit past it.
        fn new() -> Scanned {
            let (scratch, top) = repository();
            let origin = top.with_file_name("origin");
            git_in(&top, &["init", "-q", "--bare", origin.to_str().unwrap()]);
            git_in(&top, &["remote", "add", "origin", origin.to_str().unwrap()]);
            git_in(&top, &["push", "-q", "-u", "origin", "main"]);
            git_in(&top, &["checkout", "-q", "-b", "old"]);
            git_in(&top, &["commit", "-q", "--allow-empty", "-m", "old work"]);
            git_in(&top, &["push", "-q", "origin", "old:theirs"]);
            git_in(&top, &["checkout", "-q", "main"]);
            Scanned {
                _scratch: scratch,
                top,
                answers: ReflogAnswers::default(),
            }
        }

        async fn own(&mut self, branch: &str, is_made_here: bool) -> Option<BranchUpstream> {
            let git = logging_git(
                self.top.parent().unwrap(),
                r#"case "$1" in reflog) [ -e ../reflog-fails ] && exit 1 ;; esac
                exec "$GIT" "$@""#,
            );
            let branches = HashSet::from([branch.to_owned()]);
            let refs = branch_refs(&git, &self.top).await.unwrap();
            let published = published_branches(&refs, &branches);
            let made_here = if is_made_here {
                branches
            } else {
                HashSet::new()
            };
            own_upstreams(
                &git,
                &self.top,
                published,
                "main",
                &made_here,
                &mut self.answers,
            )
            .await
            .remove(branch)
        }

        fn reflog_reads(&self) -> usize {
            logged_calls(self.top.parent().unwrap())
                .iter()
                .filter(|it| it.contains("reflog"))
                .count()
        }
    }

    #[tokio::test]
    async fn a_new_branch_reusing_a_remote_branchs_name_is_its_own_once_it_is_pushed_there() {
        let mut scanned = Scanned::new();
        git_in(
            &scanned.top,
            &["branch", "-q", "--no-track", "theirs", "main"],
        );

        let before = scanned.own("theirs", false).await;
        let again = scanned.own("theirs", false).await;
        let reads = scanned.reflog_reads();
        git_in(&scanned.top, &["push", "-q", "-f", "origin", "theirs"]);
        let after = scanned.own("theirs", false).await;

        assert_eq!((before, again), (None, None));
        assert_eq!(reads, 1, "the second scan read the reflog again");
        assert_eq!(after.unwrap().remote_tracking_name(), "origin/theirs");
    }

    #[tokio::test]
    async fn a_reused_name_with_no_reflog_keeps_the_remote_branch_of_its_name() {
        let mut scanned = Scanned::new();
        git_in(
            &scanned.top,
            &["branch", "-q", "--no-track", "theirs", "main"],
        );
        std::fs::remove_file(scanned.top.join(".git/logs/refs/heads/theirs")).unwrap();

        assert_eq!(scanned.own("theirs", false).await.unwrap().branch, "theirs");
    }

    #[tokio::test]
    async fn a_branch_the_app_cut_from_anothers_remote_branch_does_not_take_its_services() {
        let mut scanned = Scanned::new();
        git_in(
            &scanned.top,
            &["branch", "-q", "--track", "mine", "origin/theirs"],
        );

        assert_eq!(scanned.own("mine", true).await, None);
        assert_eq!(scanned.own("mine", false).await.unwrap().branch, "theirs");
        assert_eq!(scanned.reflog_reads(), 1);
    }

    #[tokio::test]
    async fn a_start_point_git_failed_to_read_is_asked_for_again_at_the_next_scan() {
        let mut scanned = Scanned::new();
        git_in(
            &scanned.top,
            &["branch", "-q", "--track", "mine", "origin/theirs"],
        );
        let failing = scanned.top.with_file_name("reflog-fails");
        std::fs::write(&failing, "").unwrap();

        assert_eq!(scanned.own("mine", true).await.unwrap().branch, "theirs");
        std::fs::remove_file(failing).unwrap();

        assert_eq!(scanned.own("mine", true).await, None);
    }

    #[tokio::test]
    async fn a_branch_still_tracking_the_trunk_it_was_cut_from_has_no_upstream_of_its_own() {
        let mut scanned = Scanned::new();
        git_in(
            &scanned.top,
            &["branch", "-q", "--track", "feat", "origin/main"],
        );

        assert_eq!(scanned.own("feat", true).await, None);
        assert_eq!(scanned.own("main", false).await.unwrap().branch, "main");
    }
}
