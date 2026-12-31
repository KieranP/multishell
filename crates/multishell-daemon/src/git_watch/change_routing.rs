//! What a batch of file changes calls for: one in a git directory can move any of its project's
//! rows, one in a worktree's files that row alone.

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};

/// What under `.git` can move a row; the rest, and any `.lock`, is a command's scratch.
const GIT_ENTRIES_THAT_MOVE_ROWS: [&str; 10] = [
    "HEAD",
    "config",
    "config.worktree",
    "index",
    "info",
    "modules",
    "packed-refs",
    "reftable",
    "refs",
    "worktrees",
];

/// What a linked worktree's own git directory adds: its folder and its lock.
const LINKED_WORKTREE_RECORDS: [&str; 2] = ["gitdir", "locked"];

/// All that a merge or rebase ended with `--quit` takes away.
const STOPPED_OPERATION_RECORDS: [&str; 3] = ["MERGE_HEAD", "rebase-apply", "rebase-merge"];

const IGNORE_FILE: &str = ".gitignore";
/// git's file monitor's socket and cookies.
const FILE_MONITOR_PREFIX: &str = "fsmonitor--daemon";

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct ChangeTargets {
    pub(super) projects_with_git_changes: HashSet<PathBuf>,
    /// Any change under a project's git directory, scratch included, where its
    /// worktree records may have moved.
    pub(super) projects_with_git_directory_changes: HashSet<PathBuf>,
    /// Each worktree's changed paths within it; an empty path is the whole
    /// worktree, as a dropped batch reports it.
    pub(super) file_changes_by_worktree: HashMap<PathBuf, Vec<PathBuf>>,
    /// The folders, within each worktree, of repositories embedded in it whose
    /// own git moved, and with it what every file in them is diffed against.
    pub(super) embedded_repositories_with_git_changes: HashMap<PathBuf, HashSet<PathBuf>>,
    /// Worktrees one of whose `.gitignore` files changed.
    pub(super) worktrees_with_ignore_rule_changes: HashSet<PathBuf>,
}

impl ChangeTargets {
    /// `git_directories` maps each project's folder to its common git directory.
    pub(super) fn new(
        changed: &[PathBuf],
        git_directories: &HashMap<PathBuf, PathBuf>,
        worktrees: &[&Path],
    ) -> ChangeTargets {
        let mut targets = ChangeTargets::default();
        for path in changed {
            for (project, git_directory) in git_directories {
                if path.starts_with(git_directory) {
                    targets
                        .projects_with_git_directory_changes
                        .insert(project.clone());
                }
            }
            let git = deepest(
                path,
                git_directories
                    .iter()
                    .map(|(project, directory)| (project.as_path(), directory.as_path())),
            );
            let worktree = deepest(path, worktrees.iter().map(|folder| (*folder, *folder)));
            // The deeper of the two holds it: `.git` sits in the main worktree,
            // and a bare repository's worktrees can sit in its git directory.
            if let Some((project, inside)) = git
                && worktree.is_none_or(|(_, in_worktree)| depth(inside) <= depth(in_worktree))
            {
                // Empty where a batch was dropped and everything counts as changed.
                let moves_rows = git_entry(inside).is_none_or(|entry| {
                    GIT_ENTRIES_THAT_MOVE_ROWS.contains(&entry)
                        || LINKED_WORKTREE_RECORDS.contains(&entry)
                        || STOPPED_OPERATION_RECORDS.contains(&entry)
                });
                if moves_rows && !is_git_scratch(inside) {
                    targets
                        .projects_with_git_changes
                        .insert(project.to_path_buf());
                }
                continue;
            }
            let Some((folder, inside)) = worktree else {
                continue;
            };
            // An embedded repository keeps its `.git` in the worktree, and the
            // outer status writes its file monitor's cookie there.
            if let Some(dot_git) = inside.iter().position(|name| name == ".git") {
                let within: PathBuf = inside.iter().skip(dot_git + 1).collect();
                if is_git_scratch(&within) {
                    continue;
                }
                if git_entry(&within).is_none_or(|it| GIT_ENTRIES_THAT_MOVE_ROWS.contains(&it)) {
                    targets
                        .embedded_repositories_with_git_changes
                        .entry(folder.to_path_buf())
                        .or_default()
                        .insert(inside.iter().take(dot_git).collect());
                }
            }
            if inside.file_name() == Some(OsStr::new(IGNORE_FILE)) {
                targets
                    .worktrees_with_ignore_rule_changes
                    .insert(folder.to_path_buf());
            }
            targets
                .file_changes_by_worktree
                .entry(folder.to_path_buf())
                .or_default()
                .push(inside.to_path_buf());
        }
        targets
    }
}

/// The deepest base holding `path`, and the path within it: a submodule
/// added as a project keeps its git directory inside the outer one's.
fn deepest<'a>(
    path: &'a Path,
    bases: impl Iterator<Item = (&'a Path, &'a Path)>,
) -> Option<(&'a Path, &'a Path)> {
    bases
        .filter_map(|(id, base)| Some((id, path.strip_prefix(base).ok()?)))
        .min_by_key(|(_, inside)| depth(inside))
}

fn depth(path: &Path) -> usize {
    path.components().count()
}

/// The entry a change under `.git` touched: a linked worktree's own git
/// directory, `worktrees/<name>/`, holds entries of the same names.
fn git_entry(path: &Path) -> Option<&str> {
    let mut names = path.components().map(|component| match component {
        Component::Normal(name) => name.to_str(),
        _ => None,
    });
    let first = names.next()??;
    if first != "worktrees" {
        return Some(first);
    }
    // The folder itself, made or removed with its worktree.
    let _name = names.next();
    Some(names.next().flatten().unwrap_or(first))
}

/// A lock that may come to nothing, or git's file monitor answering a read:
/// its cookies go under whichever git directory the read ran in.
fn is_git_scratch(inside_git_directory: &Path) -> bool {
    is_lock(inside_git_directory) || inside_git_directory.iter().any(is_file_monitors)
}

fn is_lock(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension == "lock")
}

fn is_file_monitors(name: &OsStr) -> bool {
    name.to_str()
        .is_some_and(|name| name.starts_with(FILE_MONITOR_PREFIX))
}

/// Each change as routing reads it: whole under a git directory, where
/// `FETCH_HEAD` and `HEAD` share a folder, else as `reported_path` folds it. Each once.
pub(super) fn reported_paths(
    changed: &[PathBuf],
    worktrees: &[PathBuf],
    git_directories: &[PathBuf],
) -> Vec<PathBuf> {
    // Looked up by each parent, as an install tells of many files where many folders are watched.
    let git_directories: HashSet<&Path> = git_directories.iter().map(PathBuf::as_path).collect();
    let worktrees = worktrees.iter().map(PathBuf::as_path);
    let roots: HashSet<&Path> = worktrees.chain(git_directories.iter().copied()).collect();
    let mut seen = HashSet::new();
    changed
        .iter()
        .filter_map(|path| {
            if path.ancestors().any(|it| git_directories.contains(it)) {
                return Some(path.clone());
            }
            reported_path(path, &roots)
        })
        .filter(|path| seen.insert(path.clone()))
        .collect()
}

/// The folder holding the change, or the entry itself at the top of a
/// watched folder; names a reader must tell apart keep their whole path.
fn reported_path(changed: &Path, roots: &HashSet<&Path>) -> Option<PathBuf> {
    let root = changed.ancestors().find(|it| roots.contains(it))?;
    let relative = changed.strip_prefix(root).ok()?;
    let Some(name) = relative.file_name() else {
        return Some(changed.to_path_buf());
    };
    let keeps_whole_path = name == IGNORE_FILE || is_lock(changed) || is_file_monitors(name);
    match relative.parent() {
        Some(parent) if !keeps_whole_path && !parent.as_os_str().is_empty() => {
            Some(root.join(parent))
        }
        _ => Some(changed.to_path_buf()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROJECT: &str = "/repos/demo";
    const NESTED: &str = "/repos/demo/.worktrees/side";

    fn targets(changed: &[&str]) -> ChangeTargets {
        let changed: Vec<PathBuf> = changed.iter().map(PathBuf::from).collect();
        let git = HashMap::from([(PathBuf::from(PROJECT), PathBuf::from("/repos/demo/.git"))]);
        let worktrees = [Path::new(PROJECT), Path::new(NESTED)];
        ChangeTargets::new(&changed, &git, &worktrees)
    }

    fn worktrees_of(targets: &ChangeTargets) -> HashSet<PathBuf> {
        targets.file_changes_by_worktree.keys().cloned().collect()
    }

    fn only(path: &str) -> HashSet<PathBuf> {
        HashSet::from([PathBuf::from(path)])
    }

    #[test]
    fn a_change_in_the_git_directory_is_the_whole_projects() {
        let found = targets(&["/repos/demo/.git/refs"]);

        assert_eq!(found.projects_with_git_changes, only(PROJECT));
        assert!(found.file_changes_by_worktree.is_empty());
    }

    #[test]
    fn gits_scratch_files_call_for_nothing() {
        let scratch = [
            "objects",
            "logs",
            "FETCH_HEAD",
            "COMMIT_EDITMSG",
            "index.lock",
            "fsmonitor--daemon",
            "worktrees/side/fsmonitor--daemon/cookies",
            "modules/libs/sub/fsmonitor--daemon/cookies",
            "worktrees/side/fsmonitor--daemon.ipc",
        ]
        .map(|entry| format!("/repos/demo/.git/{entry}"));
        let found = targets(&scratch.each_ref().map(String::as_str));

        assert!(found.projects_with_git_changes.is_empty());
        assert!(found.file_changes_by_worktree.is_empty());
    }

    #[test]
    fn a_lock_taken_under_the_git_directory_calls_for_nothing_but_a_lock_file_in_a_worktree_does() {
        let found = targets(&[
            "/repos/demo/.git/refs/remotes/origin/main.lock",
            "/repos/demo/Cargo.lock",
        ]);

        assert!(found.projects_with_git_changes.is_empty());
        assert_eq!(worktrees_of(&found), only(PROJECT));
    }

    #[test]
    fn a_dropped_batch_naming_the_git_directory_itself_is_the_whole_projects() {
        assert_eq!(
            targets(&["/repos/demo/.git"]).projects_with_git_changes,
            only(PROJECT)
        );
    }

    #[test]
    fn a_change_in_a_worktree_is_the_deepest_worktree_holding_it() {
        assert_eq!(
            worktrees_of(&targets(&["/repos/demo/.worktrees/side/src"])),
            only(NESTED)
        );
        assert_eq!(worktrees_of(&targets(&["/repos/demo/src"])), only(PROJECT));
    }

    #[test]
    fn a_change_outside_every_project_calls_for_nothing() {
        assert_eq!(targets(&["/elsewhere/src"]), ChangeTargets::default());
    }

    #[test]
    fn a_change_in_a_git_directory_inside_another_is_the_inner_projects() {
        let inner = PathBuf::from("/repos/outer/.git/modules/sub");
        let git = HashMap::from([
            (
                PathBuf::from("/repos/outer"),
                PathBuf::from("/repos/outer/.git"),
            ),
            (inner.clone(), inner.clone()),
        ]);

        let found = ChangeTargets::new(&[inner.join("refs")], &git, &[]);

        assert_eq!(found.projects_with_git_changes, HashSet::from([inner]));
    }

    #[test]
    fn an_edit_in_a_worktree_inside_a_bare_repository_is_that_worktrees() {
        let bare = Path::new("/repos/repo.git");
        let inside = Path::new("/repos/repo.git/main");
        let git = HashMap::from([(bare.to_path_buf(), bare.to_path_buf())]);
        let worktrees = [bare, inside];

        let found = ChangeTargets::new(&[inside.join("src")], &git, &worktrees);

        assert_eq!(worktrees_of(&found), only("/repos/repo.git/main"));
        assert!(found.projects_with_git_changes.is_empty());
    }

    #[test]
    fn any_change_in_the_git_directory_scratch_included_may_move_its_records() {
        let found = targets(&["/repos/demo/.git/objects/ab", "/repos/demo/.git/index.lock"]);

        assert!(found.projects_with_git_changes.is_empty());
        assert_eq!(found.projects_with_git_directory_changes, only(PROJECT));
        assert!(
            targets(&["/repos/demo/README.md"])
                .projects_with_git_directory_changes
                .is_empty()
        );
    }

    #[test]
    fn the_main_worktrees_own_config_is_the_whole_projects() {
        assert_eq!(
            targets(&["/repos/demo/.git/config.worktree"]).projects_with_git_changes,
            only(PROJECT)
        );
    }

    #[test]
    fn a_merge_or_rebase_let_go_of_with_its_commits_left_alone_is_the_whole_projects() {
        for record in ["MERGE_HEAD", "rebase-merge", "rebase-apply"] {
            for folder in ["", "worktrees/side/"] {
                let changed = format!("/repos/demo/.git/{folder}{record}");
                let found = targets(&[&changed]);
                assert_eq!(found.projects_with_git_changes, only(PROJECT), "{changed}");
            }
        }
    }

    #[test]
    fn a_nested_gitignore_changing_is_its_worktrees_ignore_rule_change() {
        let found = targets(&["/repos/demo/packages/p/.gitignore", "/repos/demo/src"]);

        assert_eq!(found.worktrees_with_ignore_rule_changes, only(PROJECT));
        assert_eq!(worktrees_of(&found), only(PROJECT));
    }

    #[test]
    fn gits_scratch_in_a_git_directory_inside_a_worktree_calls_for_nothing_but_the_git_entry_itself_does()
     {
        let scratch = targets(&[
            "/repos/demo/sub/.git/fsmonitor--daemon/cookies",
            "/repos/demo/sub/.git/index.lock",
            "/repos/demo/sub/.git/fsmonitor--daemon.ipc",
        ]);

        assert!(scratch.file_changes_by_worktree.is_empty());
        assert_eq!(
            worktrees_of(&targets(&["/repos/demo/sub/.git"])),
            only(PROJECT)
        );
    }

    #[test]
    fn git_moving_in_an_embedded_repository_is_that_repositorys_folder_and_its_objects_are_not() {
        let embedded = |changed: &str| {
            let mut found = targets(&[changed]);
            found
                .embedded_repositories_with_git_changes
                .remove(Path::new(PROJECT))
        };

        for moved in ["", "/index", "/refs/heads"] {
            let changed = format!("/repos/demo/libs/sub/.git{moved}");
            assert_eq!(embedded(&changed), Some(only("libs/sub")), "{changed}");
        }
        for still in ["sub/.git/objects/ab", "sub/.git/index.lock", "sub/a.txt"] {
            assert_eq!(embedded(&format!("/repos/demo/{still}")), None, "{still}");
        }
    }

    #[test]
    fn a_dropped_batch_naming_a_worktree_is_all_of_it() {
        let found = targets(&[NESTED]);

        assert_eq!(
            found.file_changes_by_worktree[Path::new(NESTED)],
            [PathBuf::new()]
        );
    }

    fn projects_read_with_a_linked_worktree(changed: &[&str]) -> HashSet<PathBuf> {
        let project = PathBuf::from(PROJECT);
        let git_directory = project.join(".git");
        let linked = PathBuf::from("/repos/side");
        let changed: Vec<PathBuf> = changed.iter().map(PathBuf::from).collect();
        let reported = reported_paths(
            &changed,
            &[project.clone(), linked.clone()],
            std::slice::from_ref(&git_directory),
        );
        let git = HashMap::from([(project.clone(), git_directory)]);
        ChangeTargets::new(&reported, &git, &[&project, &linked]).projects_with_git_changes
    }

    #[test]
    fn a_checkout_in_a_linked_worktree_reads_its_project() {
        let read = projects_read_with_a_linked_worktree(&["/repos/demo/.git/worktrees/side/HEAD"]);
        assert_eq!(read, only(PROJECT));
    }

    #[test]
    fn a_fetch_that_brings_nothing_in_a_linked_worktree_reads_nothing() {
        let read = projects_read_with_a_linked_worktree(&[
            "/repos/demo/.git/worktrees/side/FETCH_HEAD",
            "/repos/demo/.git/FETCH_HEAD",
        ]);
        assert_eq!(read, HashSet::new());
    }

    fn reported(changed: &str) -> Option<PathBuf> {
        let roots = HashSet::from(["/repos/demo", "/repos/demo/.git"].map(Path::new));
        reported_path(Path::new(changed), &roots)
    }

    #[test]
    fn a_change_is_reported_as_the_folder_holding_it_within_the_deepest_watched_folder() {
        assert_eq!(
            reported("/repos/demo/src/a/main.rs"),
            Some("/repos/demo/src/a".into())
        );
        assert_eq!(
            reported("/repos/demo/.git/refs/heads/main"),
            Some("/repos/demo/.git/refs/heads".into())
        );
    }

    #[test]
    fn an_entry_at_the_top_of_a_watched_folder_keeps_its_name() {
        assert_eq!(
            reported("/repos/demo/.git/HEAD"),
            Some("/repos/demo/.git/HEAD".into())
        );
        assert_eq!(
            reported("/repos/demo/.git/FETCH_HEAD"),
            Some("/repos/demo/.git/FETCH_HEAD".into())
        );
        assert_eq!(reported("/repos/demo"), Some("/repos/demo".into()));
    }

    #[test]
    fn a_lock_a_gitignore_and_a_file_monitors_cookie_keep_their_whole_path() {
        for path in [
            "/repos/demo/.git/refs/remotes/origin/main.lock",
            "/repos/demo/packages/p/.gitignore",
            "/repos/demo/.git/worktrees/side/fsmonitor--daemon.ipc",
        ] {
            assert_eq!(reported(path), Some(path.into()));
        }
    }

    #[test]
    fn many_changes_in_one_folder_are_reported_once() {
        let changed = ["src/a.rs", "src/b.rs", "docs/a.md", "src/a.rs"]
            .map(|name| Path::new("/repos/demo").join(name));

        let reported = reported_paths(&changed, &["/repos/demo".into()], &[]);

        assert_eq!(
            reported,
            [
                PathBuf::from("/repos/demo/src"),
                PathBuf::from("/repos/demo/docs")
            ]
        );
    }

    #[test]
    fn a_change_outside_every_watched_folder_is_not_reported() {
        assert_eq!(reported("/elsewhere/file"), None);
    }
}
