//! One FSEvents stream on macOS, inotify on Linux, over every worktree
//! folder and git directory, and each project's parent for its presence.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use notify::{Config, Event, EventKindMask, PathOp, RecommendedWatcher, Watcher};
use tokio::sync::{mpsc, oneshot};

/// How long FSEvents gathers a burst before reporting it.
const EVENT_LATENCY: Duration = Duration::from_millis(150);

/// What the watcher saw: paths as the system names them, or a batch that was
/// dropped or coalesced and names nothing usable.
#[derive(Debug, PartialEq, Eq)]
pub enum WatcherBatch {
    Changed(Vec<PathBuf>),
    Everything,
}

/// Arms on a thread of its own: inotify walks every folder of a recursive
/// watch, and a stalled mount would hold up a runtime thread.
pub struct FolderWatcher {
    arming: std::sync::mpsc::Sender<WatchSet>,
}

struct WatchSet {
    recursive: Vec<PathBuf>,
    shallow: Vec<PathBuf>,
    armed: oneshot::Sender<()>,
}

impl FolderWatcher {
    pub fn start(batches: mpsc::UnboundedSender<WatcherBatch>) -> notify::Result<FolderWatcher> {
        let handler = move |event: notify::Result<Event>| {
            let batch = match event {
                Ok(event) if event.need_rescan() || event.paths.is_empty() => {
                    WatcherBatch::Everything
                }
                Ok(event) => WatcherBatch::Changed(event.paths),
                Err(_) => WatcherBatch::Everything,
            };
            let _watch_ended = batches.send(batch);
        };
        // inotify reports opens too unless told not to, so each read would ask for the next.
        let config = Config::default()
            .with_fsevent_latency(EVENT_LATENCY)
            .with_event_kinds(EventKindMask::CORE);
        let mut armed = ArmedWatcher {
            watcher: RecommendedWatcher::new(handler, config)?,
            watched: HashMap::new(),
        };
        let (arming, sets) = std::sync::mpsc::channel::<WatchSet>();
        std::thread::Builder::new()
            .name("multishell-folder-watch".to_owned())
            .spawn(move || {
                for set in sets {
                    armed.watch_only(&set.recursive, &set.shallow);
                    let _asker_gone = set.armed.send(());
                }
            })
            .map_err(notify::Error::io)?;
        Ok(FolderWatcher { arming })
    }

    /// Watches these and nothing else, after the sets asked for before.
    pub async fn watch_only(&self, recursive: &[PathBuf], shallow: &[PathBuf]) {
        let (armed, is_armed) = oneshot::channel();
        let set = WatchSet {
            recursive: recursive.to_vec(),
            shallow: shallow.to_vec(),
            armed,
        };
        if self.arming.send(set).is_ok() {
            let _thread_gone = is_armed.await;
        }
    }
}

struct ArmedWatcher {
    watcher: RecommendedWatcher,
    /// Each with whether its subfolders are watched too.
    watched: HashMap<PathBuf, bool>,
}

impl ArmedWatcher {
    /// A folder that cannot be watched, gone or unreadable, is left to the
    /// round and tried again at the next call.
    fn watch_only(&mut self, recursive: &[PathBuf], shallow: &[PathBuf]) {
        // A project's folder can be another's parent, and the watcher keeps only
        // its last call for a path, so the deep watch stands for both.
        let mut wanted: HashMap<&PathBuf, bool> = shallow.iter().map(|it| (it, false)).collect();
        wanted.extend(recursive.iter().map(|it| (it, true)));
        self.watched.retain(|path, _| {
            let is_wanted = wanted.contains_key(path);
            if !is_wanted {
                let _already_gone = self
                    .watcher
                    .update_paths(vec![PathOp::unwatch(path.clone())]);
            }
            is_wanted
        });
        for (path, is_recursive) in wanted {
            if self.watched.get(path) == Some(&is_recursive) {
                continue;
            }
            let operation = match is_recursive {
                true => PathOp::watch_recursive(path.clone()),
                false => PathOp::watch_non_recursive(path.clone()),
            };
            if self.watcher.update_paths(vec![operation]).is_ok() {
                self.watched.insert(path.clone(), is_recursive);
            }
        }
    }
}

/// Each change as routing reads it: whole under a git directory, where
/// `FETCH_HEAD` and `HEAD` share a folder, else as `reported_path` folds it.
pub(crate) fn reported_paths(
    changed: &[PathBuf],
    worktrees: &[PathBuf],
    git_directories: &[PathBuf],
) -> Vec<PathBuf> {
    let roots: Vec<PathBuf> = worktrees.iter().chain(git_directories).cloned().collect();
    changed
        .iter()
        .filter_map(|path| {
            if git_directories.iter().any(|git| path.starts_with(git)) {
                return Some(path.clone());
            }
            reported_path(path, &roots)
        })
        .collect()
}

/// The folder holding the change, or the entry itself at the top of a
/// watched folder; names a reader must tell apart keep their whole path.
fn reported_path(changed: &Path, roots: &[PathBuf]) -> Option<PathBuf> {
    let root = roots
        .iter()
        .filter(|root| changed.starts_with(root))
        .max_by_key(|root| root.components().count())?;
    let relative = changed.strip_prefix(root).ok()?;
    let Some(name) = relative.file_name() else {
        return Some(changed.to_path_buf());
    };
    let name = name.to_string_lossy();
    let keeps_whole_path =
        name.ends_with(".lock") || name == ".gitignore" || name.starts_with("fsmonitor--daemon");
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

    fn reported(changed: &str) -> Option<PathBuf> {
        let roots = [
            PathBuf::from("/repos/demo"),
            PathBuf::from("/repos/demo/.git"),
        ];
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
    fn a_change_outside_every_watched_folder_is_not_reported() {
        assert_eq!(reported("/elsewhere/file"), None);
    }

    #[tokio::test]
    async fn a_file_written_in_a_watched_folder_is_reported() {
        let scratch = multishell_test_support::scratch::scratch_dir("watch");
        let root = std::fs::canonicalize(scratch.path()).unwrap();
        let (sender, mut batches) = mpsc::unbounded_channel();
        let watcher = FolderWatcher::start(sender).unwrap();
        watcher.watch_only(std::slice::from_ref(&root), &[]).await;
        tokio::time::sleep(Duration::from_millis(300)).await;

        std::fs::create_dir(root.join("src")).unwrap();
        std::fs::write(root.join("src/a.txt"), "a").unwrap();

        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        let mut seen = false;
        while !seen {
            let batch = tokio::time::timeout_at(deadline, batches.recv())
                .await
                .unwrap()
                .unwrap();
            seen = match batch {
                WatcherBatch::Changed(paths) => {
                    paths.iter().any(|path| path.starts_with(root.join("src")))
                }
                WatcherBatch::Everything => true,
            };
        }
    }

    const WATCHERS_OF_ONE_FOLDER: usize = 8;

    #[tokio::test]
    async fn a_folder_watched_both_with_and_without_its_subfolders_reports_a_change_deep_in_it() {
        let scratch = multishell_test_support::scratch::scratch_dir("watch");
        let root = std::fs::canonicalize(scratch.path()).unwrap();
        std::fs::create_dir_all(root.join("src/deep")).unwrap();
        let mut armed = Vec::new();
        for _ in 0..WATCHERS_OF_ONE_FOLDER {
            let (sender, batches) = mpsc::unbounded_channel();
            let watcher = FolderWatcher::start(sender).unwrap();
            let both_ways = std::slice::from_ref(&root);
            watcher.watch_only(both_ways, both_ways).await;
            armed.push((watcher, batches));
        }
        tokio::time::sleep(Duration::from_millis(300)).await;

        std::fs::write(root.join("src/deep/a.txt"), "a").unwrap();

        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        for (_watcher, batches) in &mut armed {
            let mut seen = false;
            while !seen {
                let batch = tokio::time::timeout_at(deadline, batches.recv()).await;
                let batch = batch.expect("the deep change was reported").unwrap();
                seen = matches!(&batch, WatcherBatch::Changed(paths)
                    if paths.iter().any(|path| path.starts_with(root.join("src/deep"))));
            }
        }
    }

    #[tokio::test]
    async fn a_folder_missing_when_first_armed_is_watched_once_it_exists() {
        let scratch = multishell_test_support::scratch::scratch_dir("watch");
        let root = std::fs::canonicalize(scratch.path()).unwrap().join("later");
        let (sender, mut batches) = mpsc::unbounded_channel();
        let watcher = FolderWatcher::start(sender).unwrap();
        watcher.watch_only(std::slice::from_ref(&root), &[]).await;
        std::fs::create_dir(&root).unwrap();
        watcher.watch_only(std::slice::from_ref(&root), &[]).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        std::fs::write(root.join("a.txt"), "a").unwrap();
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        let mut seen = false;
        while let Ok(Some(batch)) = tokio::time::timeout_at(deadline, batches.recv()).await {
            if let WatcherBatch::Changed(paths) = batch {
                seen |= paths.iter().any(|path| path.starts_with(&root));
            }
        }
        assert!(seen);
    }
}
