//! inotify, through the `notify` crate: one watch for every folder of a tree.

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::PathBuf;

use multishell_core::process_log::log_error;
use notify::{Config, Event, EventKindMask, PathOp, RecommendedWatcher, Watcher};
use tokio::sync::mpsc;

use super::{ArmedFolders, WatcherBatch, deepest_wanted};

pub(super) fn watching_nothing(
    batches: mpsc::UnboundedSender<WatcherBatch>,
) -> io::Result<ArmedWatcher<RecommendedWatcher>> {
    let handler = move |event: notify::Result<Event>| {
        let batch = match event {
            Ok(event) if event.need_rescan() || event.paths.is_empty() => WatcherBatch::Everything,
            Ok(event) => WatcherBatch::Changed(event.paths),
            Err(_) => WatcherBatch::Everything,
        };
        let _watch_ended = batches.send(batch);
    };
    // inotify reports opens too unless told not to, so each read would ask for the next,
    // and a folder that links lead to only under the last path found to it.
    let config = Config::default()
        .with_event_kinds(EventKindMask::CORE)
        .with_follow_symlinks(false);
    Ok(ArmedWatcher {
        watcher: RecommendedWatcher::new(handler, config).map_err(io::Error::other)?,
        watched: HashMap::new(),
        refused: HashSet::new(),
    })
}

pub(super) struct ArmedWatcher<W> {
    watcher: W,
    /// Each with whether its subfolders are watched too.
    watched: HashMap<PathBuf, bool>,
    /// Folders refused, which inotify's limit can leave watched as far as it got.
    refused: HashSet<PathBuf>,
}

impl<W: Watcher> ArmedFolders for ArmedWatcher<W> {
    fn let_go(&mut self, paths: &[PathBuf]) {
        let held = paths
            .iter()
            .filter(|path| self.watched.remove(*path).is_some() | self.refused.remove(*path));
        let operations = held.map(PathOp::unwatch).collect();
        self.update(operations);
    }

    fn watch_only(&mut self, recursive: &[PathBuf], shallow: &[PathBuf]) {
        let wanted = deepest_wanted(recursive, shallow);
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
}

impl<W: Watcher> ArmedWatcher<W> {
    /// In one call, and again without the one refused where there is one. Answers those.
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

#[cfg(test)]
mod tests {
    use std::path::Path;

    use notify::{RecursiveMode, UpdatePathsError, WatcherKind};

    use super::*;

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

    #[test]
    fn a_folder_let_go_of_between_two_sets_is_watched_afresh() {
        let mut armed = counting_watcher();
        armed.watch_only(&folders(&["a", "b"]), &[]);

        armed.let_go(&folders(&["a"]));
        armed.watch_only(&folders(&["a", "b"]), &[]);

        assert_eq!(armed.watcher.calls, [2, 1, 1]);
        assert_eq!(armed.watched.len(), 2);
    }
}
