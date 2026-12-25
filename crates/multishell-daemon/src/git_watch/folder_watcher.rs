//! One FSEvents stream on macOS, inotify on Linux, over every worktree
//! folder and git directory, and each project's parent for its presence.

use std::collections::{HashMap, HashSet};
use std::iter;
use std::path::{Path, PathBuf};
use std::time::Duration;

use multishell_core::process_log::log_error;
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

impl WatcherBatch {
    pub(crate) fn merged(batches: impl IntoIterator<Item = WatcherBatch>) -> WatcherBatch {
        let mut changed = Vec::new();
        for batch in batches {
            match batch {
                WatcherBatch::Changed(paths) => changed.extend(paths),
                WatcherBatch::Everything => return WatcherBatch::Everything,
            }
        }
        WatcherBatch::Changed(changed)
    }
}

/// Arms on a thread of its own: inotify walks every folder of a recursive
/// watch, and a stalled mount would hold up a runtime thread.
pub struct FolderWatcher {
    arming: std::sync::mpsc::Sender<ArmingOrder>,
}

enum ArmingOrder {
    WatchOnly(WatchSet),
    LetGo(Vec<PathBuf>),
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
        // inotify reports opens too unless told not to, so each read would ask for the next,
        // and a folder that links lead to only under the last path found to it.
        let config = Config::default()
            .with_fsevent_latency(EVENT_LATENCY)
            .with_event_kinds(EventKindMask::CORE)
            .with_follow_symlinks(false);
        let mut armed = ArmedWatcher {
            watcher: RecommendedWatcher::new(handler, config)?,
            watched: HashMap::new(),
            refused: HashSet::new(),
        };
        let (arming, orders) = std::sync::mpsc::channel::<ArmingOrder>();
        std::thread::Builder::new()
            .name("multishell-folder-watch".to_owned())
            .spawn(move || {
                while let Ok(first) = orders.recv() {
                    armed.follow(iter::once(first).chain(orders.try_iter()).collect());
                }
            })
            .map_err(notify::Error::io)?;
        Ok(FolderWatcher { arming })
    }

    /// Watches these and nothing else, after the sets asked for before and
    /// whether or not the answer, that it does, is awaited.
    pub fn watch_only(
        &self,
        recursive: &[PathBuf],
        shallow: &[PathBuf],
    ) -> impl Future<Output = ()> + Send + use<> {
        let (armed, is_armed) = oneshot::channel();
        let set = WatchSet {
            recursive: recursive.to_vec(),
            shallow: shallow.to_vec(),
            armed,
        };
        let _thread_gone = self.arming.send(ArmingOrder::WatchOnly(set));
        async move {
            let _thread_gone = is_armed.await;
        }
    }

    /// Stops watching these, so the next set naming one watches it afresh.
    pub(crate) fn let_go(&self, paths: Vec<PathBuf>) {
        let _thread_gone = self.arming.send(ArmingOrder::LetGo(paths));
    }
}

struct ArmedWatcher<W> {
    watcher: W,
    /// Each with whether its subfolders are watched too.
    watched: HashMap<PathBuf, bool>,
    /// Folders refused, which inotify's limit can leave watched as far as it got.
    refused: HashSet<PathBuf>,
}

impl<W: Watcher> ArmedWatcher<W> {
    /// Of the sets asked for while another was being armed, only the newest is
    /// watched, which answers for them all.
    fn follow(&mut self, orders: Vec<ArmingOrder>) {
        let is_set = |order: &ArmingOrder| matches!(order, ArmingOrder::WatchOnly(_));
        let newest = orders.iter().rposition(is_set);
        let mut answered = Vec::new();
        for (index, order) in orders.into_iter().enumerate() {
            match order {
                ArmingOrder::WatchOnly(set) => {
                    if Some(index) == newest {
                        self.watch_only(&set.recursive, &set.shallow);
                    }
                    answered.push(set.armed);
                }
                ArmingOrder::LetGo(paths) => self.let_go(&paths),
            }
        }
        for armed in answered {
            let _asker_gone = armed.send(());
        }
    }

    fn let_go(&mut self, paths: &[PathBuf]) {
        let held = paths
            .iter()
            .filter(|path| self.watched.remove(*path).is_some() | self.refused.remove(*path));
        let operations = held.map(PathOp::unwatch).collect();
        self.update(operations);
    }

    /// A folder that cannot be watched, gone or unreadable, is left to the
    /// round and tried again at the next call.
    fn watch_only(&mut self, recursive: &[PathBuf], shallow: &[PathBuf]) {
        // A project's folder can be another's parent, and the watcher keeps only
        // its last call for a path, so the deep watch stands for both.
        let mut wanted: HashMap<&PathBuf, bool> = shallow.iter().map(|it| (it, false)).collect();
        wanted.extend(recursive.iter().map(|it| (it, true)));
        let mut operations: Vec<PathOp> = self
            .watched
            .extract_if(|path, _| !wanted.contains_key(path))
            .map(|(path, _)| path)
            .chain(self.refused.extract_if(|path| !wanted.contains_key(path)))
            .map(PathOp::unwatch)
            .collect();
        let mut replaced = HashMap::new();
        for (path, is_recursive) in wanted {
            if self.watched.get(path) == Some(&is_recursive) {
                continue;
            }
            self.refused.remove(path);
            operations.push(match is_recursive {
                true => PathOp::watch_recursive(path),
                false => PathOp::watch_non_recursive(path),
            });
            if let Some(before) = self.watched.insert(path.clone(), is_recursive) {
                replaced.insert(path.clone(), before);
            }
        }
        for refused in self.update(operations) {
            // One it knew may still be watched as before, and any other in part.
            if let Some(before) = replaced.remove(&refused) {
                self.watched.insert(refused, before);
            } else if self.watched.remove(&refused).is_some() {
                self.refused.insert(refused);
            }
        }
    }

    /// In one call, as FSEvents rebuilds its stream over every folder at each,
    /// and again without the one refused where there is one. Answers those.
    fn update(&mut self, mut operations: Vec<PathOp>) -> Vec<PathBuf> {
        let mut refused = Vec::new();
        while !operations.is_empty() {
            let Err(error) = self.watcher.update_paths(operations) else {
                break;
            };
            let Some(origin) = error.origin else {
                // The watcher itself failed, so it reports no folder at all.
                log_error("watching folders for changes", &error.source);
                self.watched.clear();
                self.refused.clear();
                return Vec::new();
            };
            refused.push(origin.into_path());
            operations = error.remaining;
        }
        refused
    }
}

/// Each change as routing reads it: whole under a git directory, where
/// `FETCH_HEAD` and `HEAD` share a folder, else as `reported_path` folds it. Each once.
pub(crate) fn reported_paths(
    changed: &[PathBuf],
    worktrees: &[PathBuf],
    git_directories: &[PathBuf],
) -> Vec<PathBuf> {
    let roots: Vec<PathBuf> = worktrees.iter().chain(git_directories).cloned().collect();
    let mut seen = HashSet::new();
    changed
        .iter()
        .filter_map(|path| {
            if git_directories.iter().any(|git| path.starts_with(git)) {
                return Some(path.clone());
            }
            reported_path(path, &roots)
        })
        .filter(|path| seen.insert(path.clone()))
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
    use notify::{RecursiveMode, UpdatePathsError, WatcherKind};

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
    fn batches_merge_to_every_change_in_them_and_a_dropped_one_to_everything() {
        let changed = |path: &str| WatcherBatch::Changed(vec![path.into()]);

        assert_eq!(
            WatcherBatch::merged([changed("/a"), changed("/b")]),
            WatcherBatch::Changed(vec!["/a".into(), "/b".into()])
        );
        assert_eq!(
            WatcherBatch::merged([changed("/a"), WatcherBatch::Everything, changed("/b")]),
            WatcherBatch::Everything
        );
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

    #[tokio::test]
    async fn a_file_written_in_a_watched_folder_is_reported() {
        let scratch = multishell_test_support::scratch::scratch_dir("watch");
        let root = scratch.path().to_path_buf();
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

    #[tokio::test]
    async fn a_file_in_a_folder_links_lead_to_is_reported_where_it_is_and_none_outside() {
        let scratch = multishell_test_support::scratch::scratch_dir("watch");
        let (root, outside) = (scratch.path().join("root"), scratch.path().join("outside"));
        let folder = root.join("packages/ui");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::create_dir(&outside).unwrap();
        for (link, target) in [("a", &folder), ("z", &folder), ("out", &outside)] {
            std::os::unix::fs::symlink(target, root.join(link)).unwrap();
        }
        let (sender, mut batches) = mpsc::unbounded_channel();
        let watcher = FolderWatcher::start(sender).unwrap();
        watcher.watch_only(std::slice::from_ref(&root), &[]).await;
        tokio::time::sleep(Duration::from_millis(300)).await;

        std::fs::write(outside.join("b.txt"), "b").unwrap();
        std::fs::write(folder.join("a.txt"), "a").unwrap();

        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        let is_a_link = |path: &PathBuf| {
            ["a", "z", "out"].iter().any(|link| {
                let link = root.join(link);
                *path != link && path.starts_with(link)
            })
        };
        loop {
            let next = tokio::time::timeout_at(deadline, batches.recv());
            let WatcherBatch::Changed(paths) = next.await.unwrap().unwrap() else {
                break;
            };
            assert!(!paths.iter().any(is_a_link), "{paths:?}");
            if paths.iter().any(|path| path.starts_with(&folder)) {
                break;
            }
        }
    }

    /// Refuses a folder named `gone`.
    struct RefusingWatcher;

    impl Watcher for RefusingWatcher {
        fn new<F: notify::EventHandler>(_: F, _: Config) -> notify::Result<Self> {
            Ok(RefusingWatcher)
        }

        fn watch(&mut self, path: &Path, _: RecursiveMode) -> notify::Result<()> {
            match path.ends_with("gone") {
                true => Err(notify::Error::path_not_found()),
                false => Ok(()),
            }
        }

        fn unwatch(&mut self, _: &Path) -> notify::Result<()> {
            Ok(())
        }

        fn kind() -> WatcherKind {
            WatcherKind::NullWatcher
        }
    }

    struct CountingWatcher {
        inner: RefusingWatcher,
        /// How many folders each call named.
        calls: Vec<usize>,
        unwatched: Vec<PathBuf>,
        /// As notify answers once its inotify thread has ended.
        has_ended: bool,
    }

    impl Watcher for CountingWatcher {
        fn new<F: notify::EventHandler>(handler: F, config: Config) -> notify::Result<Self> {
            Ok(CountingWatcher {
                inner: RefusingWatcher::new(handler, config)?,
                calls: Vec::new(),
                unwatched: Vec::new(),
                has_ended: false,
            })
        }

        fn watch(&mut self, path: &Path, mode: RecursiveMode) -> notify::Result<()> {
            self.inner.watch(path, mode)
        }

        fn unwatch(&mut self, path: &Path) -> notify::Result<()> {
            self.inner.unwatch(path)
        }

        fn update_paths(&mut self, operations: Vec<PathOp>) -> Result<(), UpdatePathsError> {
            self.calls.push(operations.len());
            let unwatched = operations.iter().filter_map(|it| match it {
                PathOp::Unwatch(path) => Some(path.clone()),
                _ => None,
            });
            self.unwatched.extend(unwatched);
            assert!(self.calls.len() < 10, "asked again and again");
            if self.has_ended {
                let error = notify::Error::generic("ended");
                return Err(UpdatePathsError::new(error, None, operations));
            }
            self.inner.update_paths(operations)
        }

        fn kind() -> WatcherKind {
            WatcherKind::NullWatcher
        }
    }

    fn counting_watcher() -> ArmedWatcher<CountingWatcher> {
        ArmedWatcher {
            watcher: CountingWatcher::new(|_| {}, Config::default()).unwrap(),
            watched: HashMap::new(),
            refused: HashSet::new(),
        }
    }

    fn folders(names: &[&str]) -> Vec<PathBuf> {
        names
            .iter()
            .map(|name| Path::new("/w").join(name))
            .collect()
    }

    #[test]
    fn a_set_of_folders_is_watched_changed_and_let_go_of_in_one_call_each() {
        let mut armed = counting_watcher();

        armed.watch_only(&folders(&["a", "b", "c"]), &folders(&["parent"]));
        assert_eq!(armed.watcher.calls, [4]);
        armed.watch_only(&folders(&["a", "b", "c"]), &folders(&["parent"]));
        assert_eq!(armed.watcher.calls, [4]);
        armed.watch_only(&folders(&["a", "d"]), &folders(&["b"]));
        assert_eq!(armed.watcher.calls, [4, 4]);
        armed.let_go(&folders(&["a", "b", "never watched"]));
        assert_eq!(armed.watcher.calls, [4, 4, 2]);
        assert_eq!(armed.watched, HashMap::from([("/w/d".into(), true)]));
    }

    #[test]
    fn a_folder_refused_costs_no_other_its_watch_and_is_asked_for_again() {
        let mut armed = counting_watcher();

        for _ in 0..2 {
            armed.watch_only(&folders(&["a", "gone", "b", "c"]), &[]);
            let watched: HashSet<_> = armed.watched.keys().cloned().collect();
            assert_eq!(watched, folders(&["a", "b", "c"]).into_iter().collect());
        }
        assert_eq!(armed.watcher.calls.last(), Some(&1));
    }

    #[test]
    fn a_folder_refused_part_way_gives_up_the_watches_it_got_once_no_longer_wanted() {
        for lets_go in [false, true] {
            let mut armed = counting_watcher();
            armed.watch_only(&folders(&["a", "gone"]), &[]);
            assert!(armed.watcher.unwatched.is_empty());

            match lets_go {
                true => armed.let_go(&folders(&["gone"])),
                false => armed.watch_only(&folders(&["a"]), &[]),
            }
            assert_eq!(armed.watcher.unwatched, folders(&["gone"]), "{lets_go}");

            armed.watch_only(&folders(&["a"]), &[]);
            assert_eq!(armed.watcher.unwatched, folders(&["gone"]), "{lets_go}");
        }
    }

    #[test]
    fn a_watcher_that_has_ended_is_asked_once_for_each_set() {
        let mut armed = counting_watcher();
        armed.watcher.has_ended = true;

        armed.watch_only(&folders(&["a", "b"]), &[]);

        assert_eq!(armed.watcher.calls, [2]);
        assert!(armed.watched.is_empty());
    }

    #[test]
    fn a_folder_refused_its_subfolders_keeps_the_watch_it_had_until_let_go_of() {
        let mut armed = counting_watcher();
        let gone = PathBuf::from("/w/gone");
        armed.watched.insert(gone.clone(), false);

        armed.watch_only(std::slice::from_ref(&gone), &[]);
        assert_eq!(armed.watched, HashMap::from([(gone, false)]));

        armed.watch_only(&[], &[]);
        assert_eq!(armed.watcher.calls, [1, 1]);
    }

    fn watch_only_order(names: &[&str]) -> (ArmingOrder, oneshot::Receiver<()>) {
        let (armed, is_armed) = oneshot::channel();
        let set = WatchSet {
            recursive: folders(names),
            shallow: Vec::new(),
            armed,
        };
        (ArmingOrder::WatchOnly(set), is_armed)
    }

    #[test]
    fn sets_asked_for_together_are_watched_as_the_newest_alone_and_all_answered() {
        let mut armed = counting_watcher();
        let (orders, answers): (Vec<_>, Vec<_>) = [&["a"][..], &["a", "b"], &["b", "c"]]
            .map(watch_only_order)
            .into_iter()
            .unzip();

        armed.follow(orders);

        assert_eq!(armed.watcher.calls, [2]);
        for mut answer in answers {
            assert_eq!(answer.try_recv(), Ok(()));
        }
    }

    #[test]
    fn a_folder_let_go_of_between_two_sets_is_watched_afresh() {
        let mut armed = counting_watcher();
        armed.watch_only(&folders(&["a", "b"]), &[]);

        let (before, _before) = watch_only_order(&["a", "b"]);
        let (after, _after) = watch_only_order(&["a", "b"]);
        let let_go = ArmingOrder::LetGo(folders(&["a"]));
        armed.follow(vec![before, let_go, after]);

        assert_eq!(armed.watcher.calls, [2, 1, 1]);
        assert_eq!(armed.watched.len(), 2);
    }

    const WATCHERS_OF_ONE_FOLDER: usize = 8;

    #[tokio::test]
    async fn a_folder_watched_both_with_and_without_its_subfolders_reports_a_change_deep_in_it() {
        let scratch = multishell_test_support::scratch::scratch_dir("watch");
        let root = scratch.path().to_path_buf();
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
        let root = scratch.path().join("later");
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
