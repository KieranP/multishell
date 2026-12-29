//! Lines in the files git lists as untracked, which have no diff until they
//! are added; see docs/design/worktrees/line-count-badge.md.

use std::collections::HashMap;
use std::fs::Metadata;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use crate::binary_check::is_binary;
use crate::file_change::FileLines;

/// A read's share of the disk: how many files it opens, how big one may be, and
/// how much it reads in all, a file that would pass that being skipped.
pub(super) const FILE_LIMIT: usize = 500;
const PER_FILE_BYTE_LIMIT: u64 = 1 << 20;
const TOTAL_BYTE_LIMIT: u64 = 8 << 20;

#[derive(Clone, Copy, Debug)]
struct MemoEntry {
    size: u64,
    modified: SystemTime,
    /// `None` for a file with no line to show: binary or empty.
    lines: Option<usize>,
}

/// Each untracked file's count by size and date, so an unmoved tree is
/// stat'ed rather than read; per worktree, only the files the last count saw.
#[derive(Clone, Default)]
pub struct UntrackedLineMemo(Arc<Mutex<HashMap<PathBuf, HashMap<PathBuf, MemoEntry>>>>);

impl UntrackedLineMemo {
    fn entries(&self, directory: &Path) -> HashMap<PathBuf, MemoEntry> {
        self.locked().get(directory).cloned().unwrap_or_default()
    }

    fn replace(&self, entries: HashMap<PathBuf, MemoEntry>, directory: &Path) {
        self.locked().insert(directory.to_path_buf(), entries);
    }

    pub fn forget(&self, directory: &Path) {
        self.locked().remove(directory);
    }

    fn locked(&self) -> std::sync::MutexGuard<'_, HashMap<PathBuf, HashMap<PathBuf, MemoEntry>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Each path's lines in order, every line an insertion; a binary, empty or
/// unread file unscored, and every path past `FILE_LIMIT` not counted.
pub(crate) fn count_untracked_lines(
    paths: &[PathBuf],
    directory: &Path,
    memo: &UntrackedLineMemo,
) -> Vec<FileLines> {
    let known = memo.entries(directory);
    let mut seen = HashMap::new();
    let mut counts = Vec::with_capacity(paths.len());
    let mut bytes_charged = 0;
    for path in paths.iter().take(FILE_LIMIT) {
        let file = directory.join(path);
        // A symlink is no regular file, so it is never read: its own size is
        // not its target's and the read would follow it.
        let Some(metadata) = std::fs::symlink_metadata(&file)
            .ok()
            .filter(Metadata::is_file)
        else {
            counts.push(FileLines::Unscored);
            continue;
        };
        let size = metadata.len();
        if size > PER_FILE_BYTE_LIMIT || bytes_charged + size > TOTAL_BYTE_LIMIT {
            counts.push(FileLines::Unscored);
            continue;
        }
        let modified = metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        let counted = match known.get(path) {
            Some(entry) if entry.size == size && entry.modified == modified => entry.lines,
            _ => match read_whole(&file) {
                Some(bytes) => lines_in(&bytes),
                // Unread is not remembered: a file made readable keeps its date.
                None => {
                    counts.push(FileLines::Unscored);
                    continue;
                }
            },
        };
        // Charged whether read or remembered, so the budget skips what it did.
        bytes_charged += size;
        seen.insert(
            path.clone(),
            MemoEntry {
                size,
                modified,
                lines: counted,
            },
        );
        counts.push(
            counted.map_or(FileLines::Unscored, |insertions| FileLines::Counted {
                insertions,
                deletions: 0,
            }),
        );
    }
    memo.replace(seen, directory);
    counts.resize(paths.len(), FileLines::NotCounted);
    counts
}

/// Unmapped: a file another process truncates under a map faults past its end. `None` too for one
/// grown past the limit since its size was asked, such as a log being written.
fn read_whole(file: &Path) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    std::fs::File::open(file)
        .ok()?
        .take(PER_FILE_BYTE_LIMIT + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= PER_FILE_BYTE_LIMIT).then_some(bytes)
}

/// `None` for a binary or empty file.
fn lines_in(bytes: &[u8]) -> Option<usize> {
    let last = *bytes.last()?;
    if is_binary(bytes) {
        return None;
    }
    let newlines = bytes.iter().filter(|byte| **byte == b'\n').count();
    Some(if last == b'\n' {
        newlines
    } else {
        newlines + 1
    })
}

#[cfg(test)]
mod tests {
    use multishell_test_support::scratch::{scratch_dir, set_mode};

    use super::*;
    use crate::status::file_lines::LineCounts;

    fn counted_in(paths: &[&str], root: &Path, memo: &UntrackedLineMemo) -> LineCounts {
        let paths: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
        LineCounts::summing(count_untracked_lines(&paths, root, memo))
    }

    fn write_lines(file: &Path, bytes: u64) {
        std::fs::write(file, "x\n".repeat(usize::try_from(bytes / 2).unwrap())).unwrap();
    }

    #[test]
    fn every_listed_files_lines_are_counted() {
        let root = scratch_dir("untracked");
        std::fs::write(root.path().join("one.txt"), "a\nb\nc\n").unwrap();
        std::fs::write(root.path().join("two.txt"), "d\ne").unwrap();

        let counted = counted_in(
            &["one.txt", "two.txt"],
            root.path(),
            &UntrackedLineMemo::default(),
        );

        assert_eq!((counted.insertions, counted.unscored_files), (5, 0));
    }

    #[test]
    fn a_file_unchanged_since_the_last_count_is_not_read_again() {
        let root = scratch_dir("untracked");
        let file = root.path().join("one.txt");
        std::fs::write(&file, "a\nb\n").unwrap();
        let memo = UntrackedLineMemo::default();
        counted_in(&["one.txt"], root.path(), &memo);
        set_mode(&file, 0);

        let counted = counted_in(&["one.txt"], root.path(), &memo);
        set_mode(&file, 0o644);

        assert_eq!((counted.insertions, counted.unscored_files), (2, 0));
    }

    #[test]
    fn a_file_rewritten_to_a_new_size_is_counted_again() {
        let root = scratch_dir("untracked");
        let file = root.path().join("one.txt");
        std::fs::write(&file, "a\n").unwrap();
        let memo = UntrackedLineMemo::default();
        counted_in(&["one.txt"], root.path(), &memo);
        std::fs::write(&file, "a\nb\nc\n").unwrap();

        assert_eq!(counted_in(&["one.txt"], root.path(), &memo).insertions, 3);
    }

    #[test]
    fn a_binary_file_and_a_missing_one_count_as_files_with_no_lines() {
        let root = scratch_dir("untracked");
        std::fs::write(root.path().join("icon.png"), [0x89, 0x50, 0, b'\n', b'\n']).unwrap();

        let counted = counted_in(
            &["icon.png", "gone.txt"],
            root.path(),
            &UntrackedLineMemo::default(),
        );

        assert_eq!((counted.insertions, counted.unscored_files), (0, 2));
    }

    #[test]
    fn an_empty_file_counts_no_line() {
        let root = scratch_dir("untracked");
        std::fs::write(root.path().join("empty.txt"), "").unwrap();

        let counted = counted_in(&["empty.txt"], root.path(), &UntrackedLineMemo::default());

        assert_eq!((counted.insertions, counted.unscored_files), (0, 1));
    }

    #[test]
    fn a_symlink_is_counted_as_a_file_and_never_followed() {
        let root = scratch_dir("untracked");
        let target = root.path().join("target.txt");
        std::fs::write(&target, "a\nb\nc\n").unwrap();
        std::os::unix::fs::symlink(&target, root.path().join("link.txt")).unwrap();

        let counted = counted_in(&["link.txt"], root.path(), &UntrackedLineMemo::default());

        assert_eq!((counted.insertions, counted.unscored_files), (0, 1));
    }

    #[test]
    fn a_file_that_would_cross_the_total_budget_is_skipped_and_the_rest_are_still_counted() {
        let root = scratch_dir("untracked");
        let full = TOTAL_BYTE_LIMIT / PER_FILE_BYTE_LIMIT - 1;
        let mut paths: Vec<PathBuf> = (0..full)
            .map(|index| PathBuf::from(format!("{index}.txt")))
            .collect();
        for path in &paths {
            write_lines(&root.path().join(path), PER_FILE_BYTE_LIMIT);
        }
        let headroom = TOTAL_BYTE_LIMIT - full * PER_FILE_BYTE_LIMIT;
        write_lines(&root.path().join("nearly-full.txt"), headroom - 2048);
        write_lines(&root.path().join("crosses.txt"), 4096);
        write_lines(&root.path().join("after.txt"), 4);
        paths.extend(["nearly-full.txt", "crosses.txt", "after.txt"].map(PathBuf::from));

        let counted = LineCounts::summing(count_untracked_lines(
            &paths,
            root.path(),
            &UntrackedLineMemo::default(),
        ));

        let counting = full * PER_FILE_BYTE_LIMIT + headroom - 2048 + 4;
        assert_eq!(counted.insertions as u64, counting / 2);
        assert_eq!(counted.unscored_files, 1);
    }

    #[test]
    fn a_file_that_could_not_be_read_leaves_the_budget_to_the_rest() {
        let root = scratch_dir("untracked");
        let full = TOTAL_BYTE_LIMIT / PER_FILE_BYTE_LIMIT;
        let mut paths: Vec<PathBuf> = (0..full)
            .map(|index| PathBuf::from(format!("locked{index}.txt")))
            .collect();
        for path in &paths {
            let file = root.path().join(path);
            write_lines(&file, PER_FILE_BYTE_LIMIT);
            set_mode(&file, 0);
        }
        std::fs::write(root.path().join("after.txt"), "a\nb\n").unwrap();
        paths.push(PathBuf::from("after.txt"));

        let counted = LineCounts::summing(count_untracked_lines(
            &paths,
            root.path(),
            &UntrackedLineMemo::default(),
        ));

        for path in &paths {
            set_mode(&root.path().join(path), 0o644);
        }
        assert_eq!(counted.insertions, 2);
        assert_eq!(counted.unscored_files as u64, full);
    }

    #[test]
    fn a_file_grown_past_the_limit_since_its_size_was_asked_is_given_up_on() {
        let root = scratch_dir("untracked");
        let file = root.path().join("grown.log");
        write_lines(&file, PER_FILE_BYTE_LIMIT);
        let at_the_limit = read_whole(&file).map(|bytes| bytes.len() as u64);
        write_lines(&file, PER_FILE_BYTE_LIMIT * 2);

        assert_eq!(at_the_limit, Some(PER_FILE_BYTE_LIMIT));
        assert_eq!(read_whole(&file).map(|bytes| bytes.len()), None);
    }

    #[test]
    fn the_files_past_the_file_cap_are_not_counted_at_all() {
        let root = scratch_dir("untracked");
        let paths: Vec<PathBuf> = (0..FILE_LIMIT + 20)
            .map(|index| PathBuf::from(format!("{index}.txt")))
            .collect();
        for path in &paths {
            std::fs::write(root.path().join(path), "a\n").unwrap();
        }

        let counted = LineCounts::summing(count_untracked_lines(
            &paths,
            root.path(),
            &UntrackedLineMemo::default(),
        ));

        assert_eq!(
            (counted.insertions, counted.unscored_files),
            (FILE_LIMIT, 0)
        );
    }

    #[test]
    fn each_path_gets_its_own_lines_in_the_order_given() {
        let root = scratch_dir("untracked");
        std::fs::write(root.path().join("two.txt"), "a\nb\n").unwrap();
        std::fs::write(root.path().join("blob.bin"), [0, 1]).unwrap();
        let paths = ["two.txt", "blob.bin", "gone.txt"].map(PathBuf::from);

        assert_eq!(
            count_untracked_lines(&paths, root.path(), &UntrackedLineMemo::default()),
            [
                FileLines::Counted {
                    insertions: 2,
                    deletions: 0
                },
                FileLines::Unscored,
                FileLines::Unscored
            ]
        );
    }

    #[test]
    fn a_path_past_the_file_cap_is_listed_as_not_counted() {
        let paths: Vec<PathBuf> = (0..=FILE_LIMIT)
            .map(|index| PathBuf::from(format!("{index}.txt")))
            .collect();

        let lines = count_untracked_lines(
            &paths,
            Path::new("/nonexistent"),
            &UntrackedLineMemo::default(),
        );

        assert_eq!(lines.len(), paths.len());
        assert_eq!(lines.last(), Some(&FileLines::NotCounted));
    }
}
