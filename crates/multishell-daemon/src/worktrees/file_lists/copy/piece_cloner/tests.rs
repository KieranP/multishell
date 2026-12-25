use std::fs;
use std::io;
use std::os::unix::fs::{PermissionsExt as _, symlink};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use rustix::fs::{XattrFlags, getxattr, setxattr};

use multishell_test_support::scratch::{set_mode, set_mode_until_dropped};

use super::*;

const SMALL_PIECE: usize = 10;

struct Source {
    scratch: tempfile::TempDir,
    folder: PathBuf,
}

impl Source {
    fn of_packages(count: usize, files_each: usize) -> Source {
        let scratch = tempfile::tempdir().unwrap();
        let folder = scratch.path().join("modules");
        for package in 0..count {
            let package = folder.join(format!("p{package}"));
            fs::create_dir_all(&package).unwrap();
            for file in 0..files_each {
                fs::write(package.join(format!("f{file}")), format!("{file}")).unwrap();
            }
        }
        fs::write(folder.join("top.txt"), "top").unwrap();
        Source { scratch, folder }
    }

    fn destination(&self) -> PathBuf {
        self.scratch.path().join("copied")
    }

    fn copy(&self, clone: CloneOf) -> Result<(), CopyFailure> {
        self.copy_until(&|| false, clone)
    }

    fn copy_until(
        &self,
        is_stop_requested: &(dyn Fn() -> bool + Sync),
        clone: CloneOf,
    ) -> Result<(), CopyFailure> {
        let cloner = PieceCloner {
            piece_limit: SMALL_PIECE,
            clone,
            walk: FolderWalk {
                left_out: None,
                is_stop_requested,
            },
        };
        cloner.copy(&self.folder, &self.destination())
    }

    fn assert_copied_whole(&self) {
        assert_eq!(
            entries_under(&self.destination()),
            entries_under(&self.folder)
        );
    }
}

fn entries_under(folder: &Path) -> Vec<String> {
    let mut entries = Vec::new();
    let mut unread = vec![folder.to_path_buf()];
    while let Some(next) = unread.pop() {
        for entry in fs::read_dir(next).unwrap() {
            let entry = entry.unwrap();
            let relative = entry.path().strip_prefix(folder).unwrap().to_path_buf();
            entries.push(relative.to_str().unwrap().to_owned());
            if entry.file_type().unwrap().is_dir() {
                unread.push(entry.path());
            }
        }
    }
    entries.sort();
    entries
}

fn name_of(path: &Path) -> String {
    path.file_name().unwrap().to_str().unwrap().to_owned()
}

fn mode_of(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

fn names_cloned(source: &Source) -> Vec<String> {
    let cloned = Mutex::new(Vec::new());
    source
        .copy(&|from, to| {
            cloned.lock().unwrap().push(name_of(from));
            clone_whole(from, to)
        })
        .unwrap();
    let mut cloned = cloned.into_inner().unwrap();
    cloned.sort();
    cloned
}

#[test]
fn a_folder_past_the_piece_limit_is_never_held_by_one_clone() {
    let source = Source::of_packages(6, 4);

    assert_eq!(
        names_cloned(&source),
        ["p0", "p1", "p2", "p3", "p4", "p5", "top.txt"]
    );
    source.assert_copied_whole();
}

#[test]
fn a_folder_within_the_piece_limit_is_one_clone() {
    let source = Source::of_packages(2, 1);

    assert_eq!(names_cloned(&source), ["modules"]);
    source.assert_copied_whole();
}

#[test]
fn a_folder_with_more_files_of_its_own_than_a_piece_holds_is_one_clone() {
    let source = Source::of_packages(1, 30);

    assert_eq!(names_cloned(&source), ["p0", "top.txt"]);
    source.assert_copied_whole();
}

#[test]
fn a_folder_holding_a_pipe_is_one_clone_whatever_its_size() {
    let source = Source::of_packages(6, 4);
    let made = Command::new("mkfifo")
        .arg(source.folder.join("pipe"))
        .status()
        .unwrap();
    assert!(made.success());

    assert_eq!(names_cloned(&source), ["modules"]);
    source.assert_copied_whole();
}

#[test]
fn at_most_two_pieces_are_cloned_at_once() {
    let source = Source::of_packages(40, 2);
    let (running, most) = (AtomicUsize::new(0), AtomicUsize::new(0));

    source
        .copy(&|from, to| {
            let now = running.fetch_add(1, Ordering::SeqCst) + 1;
            most.fetch_max(now, Ordering::SeqCst);
            let is_cloned = clone_whole(from, to);
            running.fetch_sub(1, Ordering::SeqCst);
            is_cloned
        })
        .unwrap();

    assert!((1..=2).contains(&most.into_inner()));
}

#[test]
fn a_cancel_between_pieces_takes_away_the_cloned_ones_read_only_folders_included() {
    let source = Source::of_packages(12, 2);
    let packages: Vec<PathBuf> = (0..12)
        .map(|it| source.folder.join(format!("p{it}")))
        .collect();
    let _restored: Vec<_> = packages
        .iter()
        .map(|it| set_mode_until_dropped(it, 0o555))
        .collect();
    let (cloned, is_stopped) = (AtomicUsize::new(0), AtomicBool::new(false));

    let copied = source.copy_until(&|| is_stopped.load(Ordering::SeqCst), &|from, to| {
        if cloned.fetch_add(1, Ordering::SeqCst) == 5 {
            is_stopped.store(true, Ordering::SeqCst);
        }
        clone_whole(from, to)
    });

    assert!(matches!(copied, Err(CopyFailure::Stopped)));
    assert!((6..12).contains(&cloned.into_inner()));
    assert!(!source.destination().exists());
}

fn set_lock(files: &[PathBuf], flag: &str) {
    let changed = Command::new("/usr/bin/chflags")
        .arg(flag)
        .args(files)
        .output()
        .unwrap();
    assert!(changed.status.success(), "{changed:?}");
}

#[test]
fn a_cancel_takes_away_the_cloned_files_that_are_locked() {
    let source = Source::of_packages(6, 4);
    let locked: Vec<PathBuf> = (0..6)
        .map(|it| source.folder.join(format!("p{it}/f0")))
        .collect();
    set_lock(&locked, "uchg");
    let is_package_cloned = AtomicBool::new(false);

    let copied = source.copy_until(&|| is_package_cloned.load(Ordering::SeqCst), &|from, to| {
        let is_cloned = clone_whole(from, to);
        if name_of(from) != "top.txt" {
            is_package_cloned.store(true, Ordering::SeqCst);
        }
        is_cloned
    });

    set_lock(&locked, "nouchg");
    assert!(matches!(copied, Err(CopyFailure::Stopped)));
    assert!(is_package_cloned.into_inner());
    assert!(!source.destination().exists());
}

#[test]
fn a_folder_taken_in_pieces_keeps_its_mode_its_times_and_its_extended_attributes() {
    let source = Source::of_packages(6, 4);
    setxattr(&source.folder, "user.kept", b"v", XattrFlags::empty()).unwrap();
    let _restored = set_mode_until_dropped(&source.folder, 0o555);
    let modified = |folder: &Path| fs::metadata(folder).unwrap().modified().unwrap();

    source.copy(&clone_whole).unwrap();

    let destination = source.destination();
    assert_eq!(mode_of(&destination), 0o555);
    set_mode(&destination, 0o755);
    assert_eq!(modified(&destination), modified(&source.folder));
    let mut value = [0; 8];
    let length = getxattr(&destination, "user.kept", &mut value[..]).unwrap();
    assert_eq!(&value[..length], b"v");
}

#[test]
fn a_piece_deleted_before_its_turn_is_passed_over() {
    let source = Source::of_packages(6, 4);

    source
        .copy(&|from, to| {
            if name_of(from) == "p3" {
                let _ = fs::remove_dir_all(from);
            }
            clone_whole(from, to)
        })
        .unwrap();

    assert!(!source.destination().join("p3").exists());
    source.assert_copied_whole();
}

#[test]
fn a_piece_the_clone_cannot_take_is_walked_and_the_rest_still_cloned() {
    let source = Source::of_packages(6, 4);

    source
        .copy(&|from, to| {
            !["p2", "top.txt"].contains(&name_of(from).as_str()) && clone_whole(from, to)
        })
        .unwrap();

    source.assert_copied_whole();
}

#[test]
fn a_folder_already_at_the_destination_is_left_as_it_was() {
    let source = Source::of_packages(6, 4);
    fs::create_dir(source.destination()).unwrap();
    fs::write(source.destination().join("theirs.txt"), "kept").unwrap();

    let copied = source.copy(&clone_whole);

    assert!(matches!(copied, Err(CopyFailure::Failed(_))));
    assert_eq!(entries_under(&source.destination()), ["theirs.txt"]);
}

#[test]
fn a_file_that_cannot_be_read_part_way_through_leaves_no_half_copy() {
    let source = Source::of_packages(6, 4);
    let unreadable = source.folder.join("p4/f1");
    let _restored = set_mode_until_dropped(&unreadable, 0o000);

    let copied = source.copy(&|from, to| name_of(from) != "p4" && clone_whole(from, to));

    let Err(CopyFailure::Failed(error)) = copied else {
        panic!("{copied:?}");
    };
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    assert!(!source.destination().exists());
}

#[test]
fn a_private_folder_is_never_open_to_others_while_its_copy_is_under_way() {
    let source = Source::of_packages(6, 4);
    set_mode(&source.folder, 0o755);
    let destination = source.destination();
    let modes = Mutex::new(Vec::new());

    source
        .copy_until(
            &|| {
                if destination.exists() {
                    modes.lock().unwrap().push(mode_of(&destination));
                }
                false
            },
            &clone_whole,
        )
        .unwrap();

    let modes = modes.into_inner().unwrap();
    assert!(!modes.is_empty());
    assert!(modes.iter().all(|it| *it == 0o700), "{modes:?}");
    assert_eq!(mode_of(&destination), 0o755);
}

#[test]
fn a_folder_whose_entries_cannot_be_reached_fails_rather_than_arriving_empty() {
    let source = Source::of_packages(12, 1);
    let _restored = set_mode_until_dropped(&source.folder, 0o444);

    let copied = source.copy(&clone_whole);

    assert!(matches!(copied, Err(CopyFailure::Failed(_))), "{copied:?}");
    assert!(!source.destination().exists());
}

#[test]
fn a_folder_swapped_for_a_link_once_listed_is_not_followed_out() {
    let source = Source::of_packages(12, 12);
    let outside = source.scratch.path().join("outside");
    fs::create_dir_all(outside.join("folder")).unwrap();
    for file in 0..8 {
        fs::write(outside.join(format!("s{file}")), "secret").unwrap();
        fs::write(outside.join(format!("folder/s{file}")), "secret").unwrap();
    }
    let swapped = source.folder.join("p3");

    source
        .copy(&|from, to| {
            if name_of(from) == "top.txt" {
                fs::remove_dir_all(&swapped).unwrap();
                symlink(&outside, &swapped).unwrap();
            }
            clone_whole(from, to)
        })
        .unwrap();

    let copied = source.destination().join("p3");
    assert_eq!(fs::read_link(copied).unwrap(), outside);
}

#[test]
fn a_folder_holding_the_worktree_it_is_copied_into_is_cloned_around_it() {
    let source = Source::of_packages(6, 4);
    let worktree = source.folder.join("p0/feature");
    fs::create_dir(&worktree).unwrap();
    let destination = worktree.join("modules");
    let cloned = Mutex::new(Vec::new());
    let clone = |from: &Path, to: &Path| {
        cloned.lock().unwrap().push(name_of(from));
        clone_whole(from, to)
    };
    let cloner = PieceCloner {
        piece_limit: 1000,
        clone: &clone,
        walk: FolderWalk {
            left_out: Some(worktree),
            is_stop_requested: &|| false,
        },
    };

    cloner.copy(&source.folder, &destination).unwrap();

    let mut cloned = cloned.into_inner().unwrap();
    cloned.sort();
    assert_eq!(
        cloned,
        [
            "f0", "f1", "f2", "f3", "p1", "p2", "p3", "p4", "p5", "top.txt"
        ]
    );
    assert_eq!(entries_under(&destination.join("p0")).len(), 4);
    assert_eq!(entries_under(&destination).len(), 6 + 6 * 4 + 1);
}
