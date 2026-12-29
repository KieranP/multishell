//! One FSEvents stream over every folder. Why not through `notify`:
//! docs/develop/dependencies.md.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use jetbrains_fswatcher::backend::macos::FsEventStreamFlags;
use jetbrains_fswatcher::backend::macos::fs_event_stream::{
    FSEventStream, FSEventStreamEvent, fs_event_stream,
};
use multishell_core::process_log::log_error;
use tokio::sync::mpsc;

use super::{ArmedFolders, WatcherBatch, deepest_wanted};

/// How long FSEvents gathers a burst before reporting it.
const EVENT_LATENCY: Duration = Duration::from_millis(150);

/// `FSEvents.h`: must scan subdirectories, user dropped and kernel dropped.
const LOST_CHANGES: u32 = 0x1 | 0x2 | 0x4;

/// `FSEvents.h`: mounted, unmounted, created, removed, inode metadata, renamed,
/// modified, Finder information, owner and extended attributes.
const CHANGES: u32 =
    0x40 | 0x80 | 0x100 | 0x200 | 0x400 | 0x800 | 0x1000 | 0x2000 | 0x4000 | 0x8000;

pub(super) fn watching_nothing(
    batches: mpsc::UnboundedSender<WatcherBatch>,
) -> io::Result<StreamedFolders> {
    let roots = Arc::new(Mutex::new(Roots::default()));
    let reported = Arc::clone(&roots);
    // Never `WATCH_ROOT`, which holds every folder on the path to each one open.
    let flags = FsEventStreamFlags::FILE_EVENTS | FsEventStreamFlags::NO_DEFER;
    let stream = fs_event_stream(&[], EVENT_LATENCY, flags, move |events| {
        let batch = match events {
            Ok(events) => {
                let roots = reported.lock().unwrap_or_else(PoisonError::into_inner);
                roots.batch(&events)
            }
            Err(_) => Some(WatcherBatch::Everything),
        };
        if let Some(batch) = batch {
            let _watch_ended = batches.send(batch);
        }
    })
    .map_err(io::Error::other)?;
    Ok(StreamedFolders {
        stream,
        is_streaming: false,
        real_folders: HashMap::new(),
        roots,
    })
}

pub(super) struct StreamedFolders {
    stream: FSEventStream,
    /// Whether it was started over the roots, so one refused is tried again.
    is_streaming: bool,
    /// Each folder asked for, links resolved once: a mount that has since
    /// stopped answering would hold up every set after.
    real_folders: HashMap<PathBuf, PathBuf>,
    roots: Arc<Mutex<Roots>>,
}

impl ArmedFolders for StreamedFolders {
    fn watch_only(&mut self, recursive: &[PathBuf], shallow: &[PathBuf]) {
        let wanted = deepest_wanted(recursive, shallow);
        self.real_folders
            .retain(|folder, _| wanted.contains_key(folder));
        let mut roots = Roots::default();
        for (folder, is_recursive) in wanted {
            let known = self.real_folders.get(folder).cloned();
            if let Some(real_folder) = known.or_else(|| real_folder(folder)) {
                self.real_folders
                    .insert(folder.clone(), real_folder.clone());
                roots.add(real_folder, folder, is_recursive);
            } else if !is_recursive && let Some(place) = place_of_missing(folder) {
                // Not kept, as what comes there may be a link.
                roots.add(place, folder, is_recursive);
            }
        }
        let folders: Vec<PathBuf> = roots.0.keys().cloned().collect();
        let replaced = std::mem::replace(
            &mut *self.roots.lock().unwrap_or_else(PoisonError::into_inner),
            roots,
        );
        let is_same = folders.len() == replaced.0.len()
            && folders.iter().all(|it| replaced.0.contains_key(it));
        if self.is_streaming && is_same {
            return;
        }
        // It goes on from the last event the stream before it reported, so none is lost.
        let started = self.stream.set_paths(&folders);
        self.is_streaming = started.is_ok();
        if let Err(error) = started {
            log_error("watching folders for changes", &error);
        }
    }

    fn let_go(&mut self, paths: &[PathBuf]) {
        for path in paths {
            self.real_folders.remove(path);
        }
    }
}

/// `None` where it is gone, or its path is not one the stream's own calls take.
fn real_folder(folder: &Path) -> Option<PathBuf> {
    let real_folder = std::fs::canonicalize(folder).ok()?;
    real_folder.to_str().is_some().then_some(real_folder)
}

/// Where a folder not there would be made: a stream goes by path, and tells of it as it comes.
fn place_of_missing(folder: &Path) -> Option<PathBuf> {
    Some(real_folder(folder.parent()?)?.join(folder.file_name()?))
        .filter(|it| it.to_str().is_some())
}

struct Root {
    asked_for_as: PathBuf,
    is_recursive: bool,
}

/// By real folder, as FSEvents names `/private/tmp` where a caller may have
/// said `/tmp`.
#[derive(Default)]
struct Roots(HashMap<PathBuf, Root>);

impl Roots {
    fn add(&mut self, real_folder: PathBuf, asked_for_as: &Path, is_recursive: bool) {
        let is_covered = self
            .0
            .get(&real_folder)
            .is_some_and(|root| root.is_recursive);
        if !is_covered {
            let root = Root {
                asked_for_as: asked_for_as.to_path_buf(),
                is_recursive,
            };
            self.0.insert(real_folder, root);
        }
    }

    /// `None` where nothing in it is a change to report.
    fn batch(&self, events: &[FSEventStreamEvent]) -> Option<WatcherBatch> {
        if events.iter().any(|event| event.flags & LOST_CHANGES != 0) {
            return Some(WatcherBatch::Everything);
        }
        let changed: Vec<PathBuf> = events
            .iter()
            .filter(|event| event.flags & CHANGES != 0)
            .filter_map(|event| self.as_asked_for(&event.path))
            .collect();
        (!changed.is_empty()).then_some(WatcherBatch::Changed(changed))
    }

    /// The path in the caller's spelling of the deepest root watching it. The
    /// stream reports all below each, so what is deeper in a shallow one is left out.
    fn as_asked_for(&self, path: &Path) -> Option<PathBuf> {
        path.ancestors().enumerate().find_map(|(depth, folder)| {
            let root = self
                .0
                .get(folder)
                .filter(|root| root.is_recursive || depth <= 1)?;
            match depth {
                0 => Some(root.asked_for_as.clone()),
                _ => Some(root.asked_for_as.join(path.strip_prefix(folder).ok()?)),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use multishell_test_support::scratch::scratch_dir;

    use super::*;

    const CREATED_FILE: u32 = 0x10100;
    const DROPPED_BY_THE_USER_SIDE: u32 = 0x3;
    const ONLY_WHAT_IT_IS: u32 = 0x90000;

    fn event(path: &str, flags: u32) -> FSEventStreamEvent {
        FSEventStreamEvent {
            path: path.into(),
            id: 1,
            flags,
        }
    }

    fn roots() -> Roots {
        let mut roots = Roots::default();
        roots.add("/private/tmp/deep".into(), Path::new("/tmp/deep"), true);
        roots.add("/private/tmp".into(), Path::new("/tmp"), false);
        roots
    }

    fn reported(path: &str, flags: u32) -> Option<WatcherBatch> {
        roots().batch(&[event(path, flags)])
    }

    #[test]
    fn a_change_is_reported_as_asked_for_under_the_deepest_folder_watching_it() {
        for (path, named) in [
            ("/private/tmp/deep/a/b.txt", Some("/tmp/deep/a/b.txt")),
            ("/private/tmp/deep", Some("/tmp/deep")),
            ("/private/tmp/direct", Some("/tmp/direct")),
            ("/private/tmp", Some("/tmp")),
            ("/private/tmp/other/a.txt", None),
            ("/private", None),
        ] {
            let batch = named.map(|named| WatcherBatch::Changed(vec![named.into()]));
            assert_eq!(reported(path, CREATED_FILE), batch, "{path}");
        }
    }

    #[test]
    fn a_batch_that_lost_changes_is_everything_wherever_it_names() {
        assert_eq!(
            reported("/", DROPPED_BY_THE_USER_SIDE),
            Some(WatcherBatch::Everything)
        );
    }

    #[test]
    fn an_event_that_says_no_change_is_not_reported() {
        assert_eq!(reported("/private/tmp/deep/a.txt", ONLY_WHAT_IT_IS), None);
    }

    #[test]
    fn a_folder_asked_for_under_two_names_is_watched_with_its_subfolders_if_either_was() {
        for deep_first in [true, false] {
            let mut roots = Roots::default();
            for is_recursive in [deep_first, !deep_first] {
                roots.add("/real".into(), Path::new("/named"), is_recursive);
            }
            assert!(roots.as_asked_for(Path::new("/real/a/b")).is_some());
        }
    }

    /// One stream takes 4,096 at most.
    const MORE_THAN_A_STREAM_TAKES: usize = 4_200;

    #[tokio::test]
    async fn a_set_no_stream_takes_costs_the_next_one_nothing() {
        let scratch = scratch_dir("watch");
        let folders: Vec<PathBuf> = (0..MORE_THAN_A_STREAM_TAKES)
            .map(|it| scratch.path().join(it.to_string()))
            .collect();
        for folder in &folders {
            std::fs::create_dir(folder).unwrap();
        }
        let (sender, mut batches) = mpsc::unbounded_channel();
        let mut streamed = watching_nothing(sender).unwrap();

        streamed.watch_only(&folders, &[]);
        assert!(!streamed.is_streaming);
        streamed.watch_only(&folders[..1], &[]);
        assert!(streamed.is_streaming);

        let file = folders[0].join("a.txt");
        std::fs::write(&file, "a").unwrap();
        let sees_the_file = async {
            while let Some(batch) = batches.recv().await {
                if matches!(&batch, WatcherBatch::Changed(paths) if paths.contains(&file)) {
                    return;
                }
            }
        };
        let waited = tokio::time::timeout(Duration::from_secs(10), sees_the_file).await;
        assert!(waited.is_ok());
    }

    #[test]
    fn a_folder_let_go_of_has_its_links_resolved_again() {
        let scratch = scratch_dir("watch");
        let link = scratch.path().join("link");
        let (sender, _batches) = mpsc::unbounded_channel();
        let mut streamed = watching_nothing(sender).unwrap();

        for target in ["one", "two"] {
            std::fs::create_dir(scratch.path().join(target)).unwrap();
            let _none_yet = std::fs::remove_file(&link);
            std::os::unix::fs::symlink(target, &link).unwrap();
            streamed.let_go(std::slice::from_ref(&link));
            streamed.watch_only(std::slice::from_ref(&link), &[]);
            let real_folder = &streamed.real_folders[&link];
            assert_eq!(real_folder, &scratch.path().join(target));
        }
    }
}
