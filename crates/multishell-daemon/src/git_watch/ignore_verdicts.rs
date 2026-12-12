//! What git said about which of a worktree's directories it ignores, so a
//! change only under ignored ones, `npm install` filling `node_modules`,
//! reads no status. See Docs/design/worktrees/watching-and-status-reads.md.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use crate::git::run;

/// One worktree's answers, by path within it.
#[derive(Debug, Default)]
pub(crate) struct IgnoreVerdicts {
    is_ignored_by_path: HashMap<PathBuf, bool>,
    /// Moved by every forgetting, so an answer asked across a rule change is
    /// not kept: it would put back what the change just forgot.
    rule_generation: u64,
}

/// `a`, `a/b`, `a/b/c` for `a/b/c`.
fn directories_leading_to(path: &Path) -> impl Iterator<Item = PathBuf> + '_ {
    let mut leading = PathBuf::new();
    path.components().map(move |component| {
        leading.push(component);
        leading.clone()
    })
}

impl IgnoreVerdicts {
    /// For each path git has no answer for yet, the shallowest directory on
    /// its way still unasked; a path under a known ignored one needs none.
    pub(crate) fn unasked(&self, paths: &[PathBuf]) -> Vec<PathBuf> {
        let mut unasked = Vec::new();
        let mut listed = HashSet::new();
        for path in paths {
            for prefix in directories_leading_to(path) {
                match self.is_ignored_by_path.get(&prefix) {
                    None => {
                        if listed.insert(prefix.clone()) {
                            unasked.push(prefix);
                        }
                        break;
                    }
                    Some(true) => break,
                    Some(false) => {}
                }
            }
        }
        unasked
    }

    /// `Some(true)` where a directory on the way to `path`, or `path` itself,
    /// is ignored; `None` where git has not been asked far enough to say.
    pub(crate) fn is_ignored(&self, path: &Path) -> Option<bool> {
        for prefix in directories_leading_to(path) {
            if *self.is_ignored_by_path.get(&prefix)? {
                return Some(true);
            }
        }
        Some(false)
    }

    /// Drops every answer for a path under any of `paths`, keeping their own.
    pub(crate) fn forget_below(&mut self, paths: &HashSet<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        self.is_ignored_by_path.retain(|path, _| {
            !path
                .ancestors()
                .skip(1)
                .any(|ancestor| paths.contains(ancestor))
        });
    }

    /// A `.gitignore` changed, or the project's git state did.
    pub(crate) fn forget_all(&mut self) {
        self.is_ignored_by_path.clear();
        self.rule_generation += 1;
    }

    pub(crate) fn record(&mut self, asked: &[PathBuf], ignored: &HashSet<PathBuf>) {
        for path in asked {
            self.is_ignored_by_path
                .insert(path.clone(), ignored.contains(path));
        }
    }
}

/// Shared between the watch, which forgets, and the read deciding whether a
/// change calls for git.
#[derive(Clone, Debug, Default)]
pub(crate) struct SharedIgnoreVerdicts(Arc<Mutex<IgnoreVerdicts>>);

impl SharedIgnoreVerdicts {
    pub(crate) fn with<T>(&self, change: impl FnOnce(&mut IgnoreVerdicts) -> T) -> T {
        change(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Whether any of `paths` lies outside what git ignores. git is asked once
    /// per directory, and a failed ask counts as a change.
    pub(crate) async fn has_changes_git_does_not_ignore(
        &self,
        git: &Path,
        worktree: &Path,
        paths: &[PathBuf],
    ) -> bool {
        if paths.iter().any(|path| path.as_os_str().is_empty()) {
            return true;
        }
        loop {
            let (not_ignored, unasked, generation) = self.with(|verdicts| {
                let not_ignored: HashSet<PathBuf> = paths
                    .iter()
                    .filter(|path| verdicts.is_ignored(path) == Some(false))
                    .cloned()
                    .collect();
                (
                    not_ignored,
                    verdicts.unasked(paths),
                    verdicts.rule_generation,
                )
            });
            if !not_ignored.is_empty() {
                // A directory swapped in arrives as its parent alone, with no
                // word of the `.gitignore` it brought.
                self.with(|verdicts| verdicts.forget_below(&not_ignored));
                return true;
            }
            if unasked.is_empty() {
                return false;
            }
            let Some(ignored) = ignored_paths(git, worktree, &unasked).await else {
                return true;
            };
            // `node_modules/` matches nothing while the directory is gone, as
            // between `npm ci` removing it and the install.
            let present: Vec<PathBuf> = unasked
                .iter()
                .filter(|path| worktree.join(path).exists())
                .cloned()
                .collect();
            let kept = self.with(|verdicts| {
                let is_current = verdicts.rule_generation == generation;
                if is_current {
                    verdicts.record(&present, &ignored);
                }
                is_current && present.len() == unasked.len()
            });
            if !kept {
                return true;
            }
        }
    }
}

/// Which of `paths` git ignores; a directory holding a tracked file is not
/// one. `None` where git could not answer.
async fn ignored_paths(
    git: &Path,
    directory: &Path,
    paths: &[PathBuf],
) -> Option<HashSet<PathBuf>> {
    // check-ignore reads pathspec magic after `--` and refuses
    // `--literal-pathspecs`; `./` makes each a plain path, echoed back.
    let asked: Vec<String> = paths
        .iter()
        .map(|path| format!("./{}", path.display()))
        .collect();
    let mut arguments = vec!["-c", "core.quotePath=false", "check-ignore", "--"];
    arguments.extend(asked.iter().map(String::as_str));
    let output = run(git, directory, &arguments).await.ok()?;
    // Exit 1 is "none ignored", an answer like any other.
    if !matches!(output.exit, crate::protocol::SessionExit::Code(0 | 1)) {
        return None;
    }
    let answered = String::from_utf8_lossy(&output.standard_output).into_owned();
    let by_answer: HashMap<&str, &PathBuf> = asked.iter().map(String::as_str).zip(paths).collect();
    Some(
        answered
            .lines()
            .filter_map(|line| by_answer.get(line).map(|path| (*path).clone()))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_repository::{git_for_tests, git_in, repository};

    fn paths(list: &[&str]) -> Vec<PathBuf> {
        list.iter().map(PathBuf::from).collect()
    }

    fn set(list: &[&str]) -> HashSet<PathBuf> {
        list.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn git_is_asked_about_the_shallowest_directory_it_has_not_answered() {
        let mut verdicts = IgnoreVerdicts::default();
        let changed = paths(&["node_modules/a/b", "src/deep"]);
        assert_eq!(verdicts.unasked(&changed), paths(&["node_modules", "src"]));

        verdicts.record(&paths(&["node_modules", "src"]), &set(&["node_modules"]));

        assert_eq!(verdicts.unasked(&changed), paths(&["src/deep"]));
    }

    #[test]
    fn a_directory_name_starting_with_a_combining_mark_is_asked_after_the_one_above_it() {
        let verdicts = IgnoreVerdicts::default();
        assert_eq!(verdicts.unasked(&paths(&["a/\u{301}b/c"])), paths(&["a"]));
    }

    #[test]
    fn a_path_is_ignored_where_any_directory_on_its_way_is() {
        let mut verdicts = IgnoreVerdicts::default();
        verdicts.record(&paths(&["node_modules", "src"]), &set(&["node_modules"]));
        verdicts.record(&paths(&["src/deep"]), &HashSet::new());

        assert_eq!(
            verdicts.is_ignored(Path::new("node_modules/a/b")),
            Some(true)
        );
        assert_eq!(verdicts.is_ignored(Path::new("src/deep")), Some(false));
        assert_eq!(verdicts.is_ignored(Path::new("src/other")), None);
    }

    #[test]
    fn forgetting_below_some_paths_keeps_their_own_answers_and_their_siblings() {
        let mut verdicts = IgnoreVerdicts::default();
        let none = HashSet::new();
        verdicts.record(&paths(&["a", "b", "c", "ab"]), &none);
        verdicts.record(&paths(&["a/x", "b/y", "c/z", "ab/w"]), &none);
        verdicts.record(&paths(&["a/x/deep"]), &none);

        verdicts.forget_below(&set(&["a", "b/y"]));

        let verdict = |path: &str| verdicts.is_ignored(Path::new(path));
        assert_eq!(verdict("a"), Some(false));
        assert_eq!(verdict("a/x"), None);
        assert_eq!(verdict("a/x/deep"), None);
        assert_eq!(verdict("b/y"), Some(false));
        assert_eq!(verdict("c/z"), Some(false));
        assert_eq!(verdict("ab/w"), Some(false));
    }

    #[test]
    fn each_unasked_directory_is_listed_once_in_the_order_first_met() {
        let verdicts = IgnoreVerdicts::default();
        assert_eq!(
            verdicts.unasked(&paths(&["b/1", "a/2", "b/3", "a/4"])),
            paths(&["b", "a"])
        );
    }

    #[tokio::test]
    async fn a_change_only_under_an_ignored_directory_calls_for_no_read() {
        let (_scratch, top) = repository();
        std::fs::write(top.join(".gitignore"), "node_modules/\n").unwrap();
        std::fs::create_dir_all(top.join("node_modules/a")).unwrap();
        std::fs::create_dir_all(top.join("src")).unwrap();
        let verdicts = SharedIgnoreVerdicts::default();
        let git = git_for_tests();

        let ignored = paths(&["node_modules/a", "node_modules"]);
        assert!(
            !verdicts
                .has_changes_git_does_not_ignore(&git, &top, &ignored)
                .await
        );
        assert!(
            verdicts
                .has_changes_git_does_not_ignore(&git, &top, &paths(&["src"]))
                .await
        );
        assert!(
            verdicts
                .has_changes_git_does_not_ignore(&git, &top, &paths(&[""]))
                .await
        );
    }

    #[tokio::test]
    async fn a_directory_holding_a_tracked_file_is_not_ignored() {
        let (_scratch, top) = repository();
        std::fs::write(top.join(".gitignore"), "vendor\n").unwrap();
        std::fs::create_dir_all(top.join("vendor")).unwrap();
        std::fs::write(top.join("vendor/kept.txt"), "kept\n").unwrap();
        git_in(&top, &["add", "-f", "vendor/kept.txt"]);
        let verdicts = SharedIgnoreVerdicts::default();

        let changed = paths(&["vendor"]);
        assert!(
            verdicts
                .has_changes_git_does_not_ignore(&git_for_tests(), &top, &changed)
                .await
        );
    }

    #[tokio::test]
    async fn a_path_that_looks_like_pathspec_magic_is_asked_as_a_plain_path() {
        let (_scratch, top) = repository();
        std::fs::write(top.join(".gitignore"), "build/\n").unwrap();
        std::fs::create_dir_all(top.join(":!notes")).unwrap();
        std::fs::create_dir_all(top.join("build")).unwrap();

        let asked = paths(&[":!notes", "build"]);
        let ignored = ignored_paths(&git_for_tests(), &top, &asked).await;

        assert_eq!(ignored, Some(set(&["build"])));
    }

    #[tokio::test]
    async fn an_answer_for_a_directory_not_there_is_not_kept() {
        let (_scratch, top) = repository();
        std::fs::write(top.join(".gitignore"), "node_modules/\n").unwrap();
        let verdicts = SharedIgnoreVerdicts::default();

        let changed = paths(&["node_modules"]);
        verdicts
            .has_changes_git_does_not_ignore(&git_for_tests(), &top, &changed)
            .await;

        assert_eq!(
            verdicts.with(|it| it.is_ignored(Path::new("node_modules"))),
            None
        );
    }
}
