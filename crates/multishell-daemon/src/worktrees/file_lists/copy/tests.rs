use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::os::unix::net::UnixListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use multishell_test_support::scratch::{set_mode, set_mode_until_dropped};

use super::*;

const NO_WORKTREE: &str = "/none";

type CopyFolder = fn(&Path, &Path, StopRequest) -> Result<(), CopyFailure>;

fn copy_as_listed(source: &Path, destination: &Path, stop: StopRequest) -> Result<(), CopyFailure> {
    copy(source, destination, Path::new(NO_WORKTREE), stop)
}

fn copy_by_walking(
    source: &Path,
    destination: &Path,
    is_stop_requested: StopRequest,
) -> Result<(), CopyFailure> {
    let walk = FolderWalk {
        left_out: None,
        is_stop_requested,
    };
    walk.copy(source, destination)
}

fn mode_of(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn a_directory_is_copied_whole_its_links_kept_as_links_and_its_modes_last() {
    let scratch = tempfile::tempdir().unwrap();
    let source = scratch.path().join("cache");
    let locked = source.join("locked");
    fs::create_dir_all(&locked).unwrap();
    fs::write(locked.join("data"), "x").unwrap();
    symlink("locked/data", source.join("link")).unwrap();
    let _restored = set_mode_until_dropped(&locked, 0o555);
    for (name, copy) in [
        ("copy", copy_as_listed as CopyFolder),
        ("walked", copy_by_walking),
    ] {
        let destination = scratch.path().join(name);

        copy(&source, &destination, &|| false).unwrap();

        let locked = destination.join("locked");
        assert_eq!(fs::read_to_string(locked.join("data")).unwrap(), "x");
        assert_eq!(
            fs::read_link(destination.join("link")).unwrap(),
            Path::new("locked/data")
        );
        assert_eq!(mode_of(&locked), 0o555, "{name}");
        set_mode(&locked, 0o755);
    }
}

fn folder_with_a_socket_and_a_fifo(scratch: &Path) -> PathBuf {
    let source = scratch.join("cache");
    fs::create_dir(&source).unwrap();
    drop(UnixListener::bind(source.join("socket")).unwrap());
    let made = std::process::Command::new("mkfifo")
        .args(["-m", "640"])
        .arg(source.join("fifo"))
        .status()
        .unwrap();
    assert!(made.success());
    source
}

fn within_ten_seconds<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || sender.send(work()));
    let limit = Duration::from_secs(10);
    receiver.recv_timeout(limit).expect("it waited at the FIFO")
}

#[test]
fn a_folder_holding_a_socket_and_a_fifo_is_copied_with_them() {
    let scratch = tempfile::tempdir().unwrap();
    let source = folder_with_a_socket_and_a_fifo(scratch.path());
    let destination = scratch.path().join("copy");
    let target = destination.clone();

    within_ten_seconds(move || copy_as_listed(&source, &target, &|| false)).unwrap();

    let copied = |name| fs::symlink_metadata(destination.join(name)).unwrap();
    assert!(copied("socket").file_type().is_socket());
    assert!(copied("fifo").file_type().is_fifo());
    assert_eq!(copied("fifo").permissions().mode() & 0o777, 0o640);
}

#[cfg(target_os = "macos")]
#[test]
fn a_walk_refuses_a_socket_and_a_fifo_at_once_and_leaves_nothing() {
    let scratch = tempfile::tempdir().unwrap();
    let source = folder_with_a_socket_and_a_fifo(scratch.path());
    let destination = scratch.path().join("copy");
    for name in ["socket", "fifo"] {
        let refused = {
            let (entry, target) = (source.join(name), scratch.path().join(name));
            within_ten_seconds(move || copy_as_listed(&entry, &target, &|| false))
        };
        assert!(matches!(refused, Err(CopyFailure::Failed(_))), "{name}");
    }
    let target = destination.clone();

    let walked = within_ten_seconds(move || copy_by_walking(&source, &target, &|| false));

    assert!(matches!(walked, Err(CopyFailure::Failed(_))));
    assert!(!destination.exists());
}

fn folder_of_three_files(scratch: &Path) -> PathBuf {
    let source = scratch.join("cache");
    fs::create_dir(&source).unwrap();
    for name in ["a", "b", "c"] {
        fs::write(source.join(name), name).unwrap();
    }
    source
}

#[test]
fn a_copy_stopped_part_way_takes_away_what_it_had_copied() {
    let scratch = tempfile::tempdir().unwrap();
    let source = folder_of_three_files(scratch.path());
    let destination = scratch.path().join("copy");
    let asked = AtomicUsize::new(0);

    let copied = copy_by_walking(&source, &destination, &|| {
        asked.fetch_add(1, Ordering::Relaxed) > 0
    });

    assert!(matches!(copied, Err(CopyFailure::Stopped)));
    assert!(!destination.exists());
}

#[test]
fn a_file_cut_short_is_taken_away_and_its_failure_kept() {
    let scratch = tempfile::tempdir().unwrap();
    let source = scratch.path().join("big.bin");
    fs::write(&source, "the whole of it").unwrap();
    let destination = scratch.path().join("copy.bin");

    let copied = copy_file_by(
        |_, to| {
            fs::write(to, "the wh")?;
            Err(io::ErrorKind::StorageFull.into())
        },
        &source,
        &destination,
    );

    assert_eq!(copied.unwrap_err().kind(), io::ErrorKind::StorageFull);
    assert!(!destination.exists());
}

#[test]
fn a_walk_into_a_folder_already_there_leaves_it_as_it_was() {
    let scratch = tempfile::tempdir().unwrap();
    let source = folder_of_three_files(scratch.path());
    let destination = scratch.path().join("copy");
    fs::create_dir(&destination).unwrap();
    fs::write(destination.join("theirs.txt"), "kept").unwrap();

    let copied = copy_by_walking(&source, &destination, &|| false);

    assert!(matches!(copied, Err(CopyFailure::Failed(_))));
    assert_eq!(fs::read_dir(&destination).unwrap().count(), 1);
}

#[test]
fn an_entry_deleted_while_its_folder_is_walked_is_passed_over() {
    let scratch = tempfile::tempdir().unwrap();
    let source = folder_of_three_files(scratch.path());
    let destination = scratch.path().join("copy");
    let doomed = source.join("b");

    copy_by_walking(&source, &destination, &|| {
        let _ = fs::remove_file(&doomed);
        false
    })
    .unwrap();

    let mut copied: Vec<_> = fs::read_dir(&destination)
        .unwrap()
        .map(|it| it.unwrap().file_name())
        .collect();
    copied.sort();
    assert_eq!(copied, ["a", "c"]);
}

#[test]
fn a_walked_private_folder_is_never_open_to_others_while_its_copy_is_under_way() {
    let scratch = tempfile::tempdir().unwrap();
    let source = folder_of_three_files(scratch.path());
    fs::create_dir(source.join("inner")).unwrap();
    fs::write(source.join("inner/d"), "d").unwrap();
    set_mode(&source, 0o755);
    let destination = scratch.path().join("copy");
    let seen_open = AtomicUsize::new(0);
    let seen = AtomicUsize::new(0);

    copy_by_walking(&source, &destination, &|| {
        seen.fetch_add(1, Ordering::Relaxed);
        if mode_of(&destination) != 0o700 {
            seen_open.fetch_add(1, Ordering::Relaxed);
        }
        false
    })
    .unwrap();

    assert_eq!(seen.into_inner(), 5);
    assert_eq!(seen_open.into_inner(), 0);
    assert_eq!(mode_of(&destination), 0o755);
}
