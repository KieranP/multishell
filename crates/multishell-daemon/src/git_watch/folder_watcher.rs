//! One FSEvents stream on macOS, inotify on Linux, over every worktree
//! folder and git directory, and what tells of each project's presence.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;

use std::collections::HashMap;
use std::path::PathBuf;
use std::{io, iter};

use tokio::sync::{mpsc, oneshot};

#[cfg(target_os = "linux")]
use linux::watching_nothing;
#[cfg(target_os = "macos")]
use macos::watching_nothing;

/// What the watcher saw: paths as the system names them, or a batch that was
/// dropped or coalesced and names nothing usable.
#[derive(Debug, PartialEq, Eq)]
pub enum WatcherBatch {
    Changed(Vec<PathBuf>),
    Everything,
}

impl WatcherBatch {
    pub(super) fn merged(batches: impl IntoIterator<Item = WatcherBatch>) -> WatcherBatch {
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
    pub fn start(batches: mpsc::UnboundedSender<WatcherBatch>) -> io::Result<FolderWatcher> {
        let mut folders = watching_nothing(batches)?;
        let (arming, orders) = std::sync::mpsc::channel::<ArmingOrder>();
        std::thread::Builder::new()
            .name("multishell-folder-watch".to_owned())
            .spawn(move || {
                while let Ok(first) = orders.recv() {
                    follow(
                        &mut folders,
                        iter::once(first).chain(orders.try_iter()).collect(),
                    );
                }
            })?;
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
    pub(super) fn let_go(&self, paths: Vec<PathBuf>) {
        let _thread_gone = self.arming.send(ArmingOrder::LetGo(paths));
    }
}

/// What each system watches with.
trait ArmedFolders {
    /// One it cannot watch is left to the round and tried again at the next call,
    /// though macOS hears a missing shallow one come back.
    fn watch_only(&mut self, recursive: &[PathBuf], shallow: &[PathBuf]);

    fn let_go(&mut self, paths: &[PathBuf]);
}

/// Of the sets asked for while another was being armed, only the newest is
/// watched, which answers for them all.
fn follow(folders: &mut impl ArmedFolders, orders: Vec<ArmingOrder>) {
    let is_set = |order: &ArmingOrder| matches!(order, ArmingOrder::WatchOnly(_));
    let newest = orders.iter().rposition(is_set);
    let mut answered = Vec::new();
    for (index, order) in orders.into_iter().enumerate() {
        match order {
            ArmingOrder::WatchOnly(set) => {
                if Some(index) == newest {
                    folders.watch_only(&set.recursive, &set.shallow);
                }
                answered.push(set.armed);
            }
            ArmingOrder::LetGo(paths) => folders.let_go(&paths),
        }
    }
    for armed in answered {
        let _asker_gone = armed.send(());
    }
}

/// Each folder with whether its subfolders are watched too. A project's folder
/// can be another's parent, so the deep watch stands for both.
fn deepest_wanted<'a>(
    recursive: &'a [PathBuf],
    shallow: &'a [PathBuf],
) -> HashMap<&'a PathBuf, bool> {
    let mut wanted: HashMap<&PathBuf, bool> = shallow.iter().map(|it| (it, false)).collect();
    wanted.extend(recursive.iter().map(|it| (it, true)));
    wanted
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use std::path::Path;

    use super::*;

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

    fn watch_only_order(names: &[&str]) -> (ArmingOrder, oneshot::Receiver<()>) {
        let (armed, is_armed) = oneshot::channel();
        let set = WatchSet {
            recursive: names.iter().map(PathBuf::from).collect(),
            shallow: Vec::new(),
            armed,
        };
        (ArmingOrder::WatchOnly(set), is_armed)
    }

    #[derive(Debug, PartialEq, Eq)]
    enum Asked {
        WatchOnly(Vec<PathBuf>),
        LetGo(Vec<PathBuf>),
    }

    #[derive(Default)]
    struct RecordedFolders(Vec<Asked>);

    impl ArmedFolders for RecordedFolders {
        fn watch_only(&mut self, recursive: &[PathBuf], _: &[PathBuf]) {
            self.0.push(Asked::WatchOnly(recursive.to_vec()));
        }

        fn let_go(&mut self, paths: &[PathBuf]) {
            self.0.push(Asked::LetGo(paths.to_vec()));
        }
    }

    #[test]
    fn sets_asked_for_together_are_watched_as_the_newest_alone_and_all_answered() {
        let mut folders = RecordedFolders::default();
        let (orders, answers): (Vec<_>, Vec<_>) = [&["a"][..], &["a", "b"], &["b", "c"]]
            .map(watch_only_order)
            .into_iter()
            .unzip();

        follow(&mut folders, orders);

        assert_eq!(folders.0, [Asked::WatchOnly(vec!["b".into(), "c".into()])]);
        for mut answer in answers {
            assert_eq!(answer.try_recv(), Ok(()));
        }
    }

    #[test]
    fn a_folder_let_go_of_between_two_sets_is_let_go_of_before_the_newest_is_watched() {
        let mut folders = RecordedFolders::default();
        let (before, _before) = watch_only_order(&["a"]);
        let (after, _after) = watch_only_order(&["a"]);
        let let_go = ArmingOrder::LetGo(vec!["a".into()]);

        follow(&mut folders, vec![before, let_go, after]);

        assert_eq!(
            folders.0,
            [
                Asked::LetGo(vec!["a".into()]),
                Asked::WatchOnly(vec!["a".into()])
            ]
        );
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

    struct Watched {
        watcher: FolderWatcher,
        batches: mpsc::UnboundedReceiver<WatcherBatch>,
        seen: Vec<PathBuf>,
    }

    impl Watched {
        async fn over(recursive: &[PathBuf], shallow: &[PathBuf]) -> Watched {
            let (sender, batches) = mpsc::unbounded_channel();
            let watched = Watched {
                watcher: FolderWatcher::start(sender).unwrap(),
                batches,
                seen: Vec::new(),
            };
            watched.watch_only(recursive, shallow).await;
            watched
        }

        async fn watch_only(&self, recursive: &[PathBuf], shallow: &[PathBuf]) {
            self.watcher.watch_only(recursive, shallow).await;
            tokio::time::sleep(Duration::from_millis(300)).await;
        }

        async fn sees(&mut self, path: &Path) -> bool {
            let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
            while !self.seen.iter().any(|seen| seen == path) {
                match tokio::time::timeout_at(deadline, self.batches.recv()).await {
                    Ok(Some(WatcherBatch::Changed(paths))) => self.seen.extend(paths),
                    Ok(Some(WatcherBatch::Everything)) => {}
                    Ok(None) | Err(_) => return false,
                }
            }
            true
        }
    }

    #[tokio::test]
    async fn a_file_written_in_a_watched_folder_is_reported() {
        let scratch = multishell_test_support::scratch::scratch_dir("watch");
        let root = scratch.path().to_path_buf();
        std::fs::create_dir(root.join("src")).unwrap();
        let mut watched = Watched::over(std::slice::from_ref(&root), &[]).await;

        std::fs::write(root.join("src/a.txt"), "a").unwrap();

        assert!(watched.sees(&root.join("src/a.txt")).await);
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
        let mut watched = Watched::over(std::slice::from_ref(&root), &[]).await;

        std::fs::write(outside.join("b.txt"), "b").unwrap();
        std::fs::write(folder.join("a.txt"), "a").unwrap();

        assert!(watched.sees(&folder.join("a.txt")).await);
        let is_elsewhere = |path: &PathBuf| {
            let is_past_a_link = ["a", "z", "out"].iter().any(|link| {
                let link = root.join(link);
                *path != link && path.starts_with(link)
            });
            is_past_a_link || path.starts_with(&outside)
        };
        let seen = &watched.seen;
        assert!(!seen.iter().any(is_elsewhere), "{seen:?}");
    }

    #[tokio::test]
    async fn a_folder_missing_when_first_armed_is_watched_once_it_exists() {
        let scratch = multishell_test_support::scratch::scratch_dir("watch");
        let root = scratch.path().join("later");
        let mut watched = Watched::over(std::slice::from_ref(&root), &[]).await;
        std::fs::create_dir(&root).unwrap();
        watched.watch_only(std::slice::from_ref(&root), &[]).await;

        std::fs::write(root.join("a.txt"), "a").unwrap();

        assert!(watched.sees(&root.join("a.txt")).await);
    }

    #[tokio::test]
    async fn a_watched_folder_moved_away_back_and_removed_is_reported_each_time() {
        let scratch = multishell_test_support::scratch::scratch_dir("watch");
        let (root, moved) = (scratch.path().join("root"), scratch.path().join("moved"));
        std::fs::create_dir(&root).unwrap();
        let mut watched = Watched::over(std::slice::from_ref(&root), &[]).await;

        for (step, change) in [
            (
                "moved away",
                &(|| std::fs::rename(&root, &moved)) as &dyn Fn() -> _,
            ),
            ("moved back", &|| std::fs::rename(&moved, &root)),
            ("removed", &|| std::fs::remove_dir(&root)),
        ] {
            watched.seen.clear();
            change().unwrap();
            assert!(watched.sees(&root).await, "{step}");
        }
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn a_watched_folder_removed_and_made_again_is_reported_and_watched_on() {
        let scratch = multishell_test_support::scratch::scratch_dir("watch");
        let root = scratch.path().join("root");
        std::fs::create_dir(&root).unwrap();
        let mut watched = Watched::over(std::slice::from_ref(&root), &[]).await;
        std::fs::remove_dir(&root).unwrap();
        assert!(watched.sees(&root).await);

        watched.seen.clear();
        std::fs::create_dir(&root).unwrap();
        assert!(watched.sees(&root).await);
        std::fs::write(root.join("a.txt"), "a").unwrap();
        assert!(watched.sees(&root.join("a.txt")).await);
    }

    #[tokio::test]
    async fn a_folder_watched_without_its_subfolders_reports_only_what_is_directly_in_it() {
        let scratch = multishell_test_support::scratch::scratch_dir("watch");
        let root = scratch.path().to_path_buf();
        std::fs::create_dir(root.join("child")).unwrap();
        let mut watched = Watched::over(&[], std::slice::from_ref(&root)).await;

        std::fs::write(root.join("child/deep.txt"), "a").unwrap();
        std::fs::write(root.join("direct.txt"), "a").unwrap();

        assert!(watched.sees(&root.join("direct.txt")).await);
        assert!(!watched.seen.contains(&root.join("child/deep.txt")));
    }

    const GATHERED_BUT_NOT_YET_REPORTED: Duration = Duration::from_millis(50);

    #[tokio::test]
    async fn no_change_is_lost_while_the_folders_watched_are_changed() {
        let scratch = multishell_test_support::scratch::scratch_dir("watch");
        let (root, other) = (scratch.path().join("root"), scratch.path().join("other"));
        for folder in [&root, &other] {
            std::fs::create_dir(folder).unwrap();
        }
        let mut watched = Watched::over(std::slice::from_ref(&root), &[]).await;

        for round in 0..5 {
            let [reported, held] =
                ["reported", "held"].map(|it| root.join(format!("{it} {round}")));
            std::fs::write(&reported, "a").unwrap();
            assert!(watched.sees(&reported).await, "{round}");
            std::fs::write(&held, "a").unwrap();
            tokio::time::sleep(GATHERED_BUT_NOT_YET_REPORTED).await;

            let both = [root.clone(), other.clone()];
            watched
                .watcher
                .watch_only(&both[..1 + (round + 1) % 2], &[])
                .await;

            assert!(watched.sees(&held).await, "{round}");
        }
    }

    #[tokio::test]
    async fn a_change_is_reported_in_the_spelling_the_folder_was_asked_for_in() {
        let scratch = multishell_test_support::scratch::scratch_dir("watch");
        let link = scratch.path().join("link");
        std::fs::create_dir(scratch.path().join("real")).unwrap();
        std::os::unix::fs::symlink("real", &link).unwrap();
        let accented = ["caf\u{e9}", "cafe\u{301}s"].map(|name| scratch.path().join(name));
        for folder in &accented {
            std::fs::create_dir(folder).unwrap();
        }
        let asked_for = [&[link], &accented[..]].concat();
        let mut watched = Watched::over(&asked_for, &[]).await;

        for folder in asked_for {
            std::fs::write(folder.join("a.txt"), "a").unwrap();
            assert!(watched.sees(&folder.join("a.txt")).await, "{folder:?}");
        }
    }

    const DEEP_FOLDERS: usize = 40;

    fn open_descriptors() -> usize {
        std::fs::read_dir("/dev/fd").unwrap().count()
    }

    #[tokio::test]
    async fn watching_many_deep_folders_holds_no_descriptor_for_each() {
        let test = "git_watch::folder_watcher::tests::\
                    watching_many_deep_folders_holds_no_descriptor_for_each";
        if !multishell_test_support::rerun::is_rerun() {
            return multishell_test_support::rerun::rerun_holding(&[], test);
        }
        multishell_subprocess::open_file_limit::raise_open_file_limit();
        let scratch = multishell_test_support::scratch::scratch_dir("watch");
        let folders: Vec<PathBuf> = (0..DEEP_FOLDERS)
            .map(|it| scratch.path().join(format!("a/b/c/{it}")))
            .collect();
        for folder in &folders {
            std::fs::create_dir_all(folder).unwrap();
        }
        let before = open_descriptors();
        let mut watched = Watched::over(&folders, &[]).await;

        let file = folders[DEEP_FOLDERS - 1].join("a.txt");
        std::fs::write(&file, "a").unwrap();
        assert!(watched.sees(&file).await);
        let opened = open_descriptors().saturating_sub(before);
        assert!(opened < DEEP_FOLDERS / 4, "{opened} opened");
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn a_missing_folder_watched_without_its_subfolders_is_reported_as_it_comes_and_goes() {
        let scratch = multishell_test_support::scratch::scratch_dir("watch");
        let link = scratch.path().join("link");
        std::os::unix::fs::symlink(".", &link).unwrap();
        let root = link.join("later");
        let mut watched = Watched::over(&[], std::slice::from_ref(&root)).await;

        std::fs::write(scratch.path().join("beside.txt"), "a").unwrap();
        std::fs::create_dir(&root).unwrap();
        assert!(watched.sees(&root).await);
        assert_eq!(watched.seen, std::slice::from_ref(&root));

        watched.seen.clear();
        std::fs::remove_dir(&root).unwrap();
        assert!(watched.sees(&root).await);
    }
}
