//! Which of a worktree's directories git said it ignores, so a change only under those, as from
//! `npm install`, reads no status.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use multishell_git::ignored_paths;

/// One worktree's answers, by path within it.
#[derive(Clone, Debug, Default)]
pub(super) struct IgnoreVerdicts {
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
    fn unasked(&self, paths: &[PathBuf]) -> Vec<PathBuf> {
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
    pub(super) fn is_ignored(&self, path: &Path) -> Option<bool> {
        for prefix in directories_leading_to(path) {
            if *self.is_ignored_by_path.get(&prefix)? {
                return Some(true);
            }
        }
        Some(false)
    }

    /// Drops every answer for a path under any of `paths`, keeping their own.
    fn forget_below(&mut self, paths: &HashSet<PathBuf>) {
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
    pub(super) fn forget_all(&mut self) {
        self.is_ignored_by_path.clear();
        self.rule_generation += 1;
    }

    pub(super) fn record(&mut self, asked: &[PathBuf], ignored: &HashSet<PathBuf>) {
        for path in asked {
            self.is_ignored_by_path
                .insert(path.clone(), ignored.contains(path));
        }
    }
}

/// Shared between the watch, which forgets, and the read deciding whether a
/// change calls for git.
#[derive(Clone, Debug, Default)]
pub(super) struct SharedIgnoreVerdicts(Arc<Mutex<IgnoreVerdicts>>);

impl SharedIgnoreVerdicts {
    pub(super) fn with<T>(&self, change: impl FnOnce(&mut IgnoreVerdicts) -> T) -> T {
        change(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Whether any of `paths` lies outside what git ignores. git is asked once
    /// per directory, and a failed ask counts as a change.
    pub(super) async fn has_changes_git_does_not_ignore(
        &self,
        git: &Path,
        worktree: &Path,
        paths: &[PathBuf],
    ) -> bool {
        if paths.iter().any(|path| path.as_os_str().is_empty()) {
            return true;
        }
        // With the answers for paths already gone, which hold for this change alone.
        let mut with_gone: Option<IgnoreVerdicts> = None;
        loop {
            let judge = |verdicts: &IgnoreVerdicts| {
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
            };
            let (not_ignored, unasked, generation) = match &with_gone {
                Some(verdicts) => judge(verdicts),
                None => self.with(|verdicts| judge(verdicts)),
            };
            if !not_ignored.is_empty() {
                // A directory swapped in arrives as its parent alone, with no
                // word of the `.gitignore` it brought.
                self.with(|verdicts| verdicts.forget_below(&not_ignored));
                return true;
            }
            if unasked.is_empty() {
                return false;
            }
            let Ok(ignored) = ignored_paths(git, worktree, &unasked).await else {
                return true;
            };
            // `node_modules/` matches nothing while the directory is gone, as
            // between `npm ci` removing it and the install.
            let present: Vec<PathBuf> = unasked
                .iter()
                .filter(|path| worktree.join(path).exists())
                .cloned()
                .collect();
            let is_current = self.with(|verdicts| {
                let is_current = verdicts.rule_generation == generation;
                if is_current {
                    verdicts.record(&present, &ignored);
                }
                is_current
            });
            if !is_current {
                return true;
            }
            if with_gone.is_some() || present.len() < unasked.len() {
                with_gone
                    .get_or_insert_with(|| self.with(|verdicts| verdicts.clone()))
                    .record(&unasked, &ignored);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use multishell_git::test_repository::{git_for_tests, git_in, repository, scripted_git};
    use multishell_test_support::scratch::shell_wait_for;
    use multishell_test_support::wait::poll_until_async;

    use super::*;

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
    async fn an_answer_git_gave_before_the_rules_changed_is_not_kept() {
        let (_scratch, top) = repository();
        std::fs::write(top.join(".gitignore"), "node_modules/\n").unwrap();
        std::fs::create_dir_all(top.join("node_modules")).unwrap();
        let (answered, rules_changed) = (
            top.with_file_name("answered"),
            top.with_file_name("rules-changed"),
        );
        let answer_late = format!(
            "answer=$(\"$GIT\" \"$@\"); touch '{}'\n{}\necho \"$answer\"",
            answered.display(),
            shell_wait_for(&rules_changed)
        );
        let git = scripted_git(top.parent().unwrap(), &answer_late);
        let verdicts = SharedIgnoreVerdicts::default();
        let changed = paths(&["node_modules"]);
        let changing_the_rules = async {
            let has_answered =
                poll_until_async(Duration::from_secs(20), || answered.exists()).await;
            assert!(has_answered, "git was never asked");
            verdicts.with(IgnoreVerdicts::forget_all);
            std::fs::write(&rules_changed, "").unwrap();
        };

        let (is_read, ()) = tokio::join!(
            verdicts.has_changes_git_does_not_ignore(&git, &top, &changed),
            changing_the_rules
        );

        assert!(is_read);
        assert_eq!(
            verdicts.with(|it| it.is_ignored(Path::new("node_modules"))),
            None
        );
    }

    #[tokio::test]
    async fn a_folder_swapped_in_with_other_rules_is_not_judged_by_the_one_it_replaced() {
        let (_scratch, top) = repository();
        for folder in ["a/pkg/out", "a/staging/out"] {
            std::fs::create_dir_all(top.join(folder)).unwrap();
        }
        std::fs::write(top.join("a/pkg/.gitignore"), "out\n").unwrap();
        let verdicts = SharedIgnoreVerdicts::default();
        let git = git_for_tests();
        let is_read = async |path: &str| {
            verdicts
                .has_changes_git_does_not_ignore(&git, &top, &paths(&[path]))
                .await
        };
        assert!(!is_read("a/pkg/out").await);

        std::fs::rename(top.join("a/pkg"), top.join("a/replaced")).unwrap();
        std::fs::rename(top.join("a/staging"), top.join("a/pkg")).unwrap();

        assert!(is_read("a").await);
        assert!(is_read("a/pkg/out").await);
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

    #[tokio::test]
    async fn an_ignored_file_written_and_deleted_at_the_top_calls_for_no_read() {
        let (_scratch, top) = repository();
        std::fs::write(top.join(".gitignore"), "*.log\n").unwrap();
        let verdicts = SharedIgnoreVerdicts::default();
        let git = git_for_tests();
        let is_changed = async |path: &str| {
            verdicts
                .has_changes_git_does_not_ignore(&git, &top, &paths(&[path]))
                .await
        };

        assert!(!is_changed("debug.log").await);
        assert!(is_changed("notes.txt").await);
    }
}
