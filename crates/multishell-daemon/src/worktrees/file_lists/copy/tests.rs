use std::collections::HashSet;
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::os::unix::net::UnixListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use multishell_test_support::scratch::{
    mode_of, scratch_dir, set_mode, set_mode_until_dropped, short_scratch_dir,
};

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

#[test]
fn a_directory_is_copied_whole_its_links_kept_as_links_and_its_modes_last() {
    let scratch = scratch_dir("copy");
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
    thread::spawn(move || sender.send(work()));
    let limit = Duration::from_secs(10);
    receiver.recv_timeout(limit).expect("it waited at the FIFO")
}

#[test]
fn a_folder_holding_a_socket_and_a_fifo_is_copied_with_them() {
    let scratch = short_scratch_dir("copy");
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
    let scratch = short_scratch_dir("copy");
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
    let scratch = scratch_dir("copy");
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
    let scratch = scratch_dir("copy");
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
    let scratch = scratch_dir("copy");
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
    let scratch = scratch_dir("copy");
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
    let scratch = scratch_dir("copy");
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

#[test]
fn a_large_folder_is_copied_by_several_workers_at_once() {
    let scratch = scratch_dir("copy");
    let source = scratch.path().join("cache");
    for package in 0..3 {
        let package = source.join(format!("p{package}"));
        fs::create_dir_all(&package).unwrap();
        for file in 0..700 {
            fs::write(package.join(format!("f{file}")), "").unwrap();
        }
    }
    let destination = scratch.path().join("copy");
    let workers = Mutex::new(HashSet::new());
    let deadline = Instant::now() + Duration::from_secs(5);
    let wait_for_another_worker = || {
        if !destination.exists() {
            return false;
        }
        workers.lock().unwrap().insert(thread::current().id());
        while workers.lock().unwrap().len() < 2 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(1));
        }
        false
    };

    copy_as_listed(&source, &destination, &wait_for_another_worker).unwrap();

    assert!(workers.into_inner().unwrap().len() > 1);
    let copied = fs::read_dir(destination.join("p2")).unwrap().count();
    assert_eq!(copied, 700);
}

#[test]
fn a_copied_file_keeps_its_modification_time_though_it_is_read_only() {
    let scratch = scratch_dir("copy");
    let source = scratch.path().join("build");
    fs::create_dir(&source).unwrap();
    let output = source.join("out.o");
    fs::write(&output, "x").unwrap();
    let hour_ago = std::time::SystemTime::now() - Duration::from_secs(3600);
    let file = fs::File::options().write(true).open(&output).unwrap();
    file.set_modified(hour_ago).unwrap();
    fs::set_permissions(&output, fs::Permissions::from_mode(0o444)).unwrap();
    for (name, copy) in [
        ("copy", copy_as_listed as CopyFolder),
        ("walked", copy_by_walking),
    ] {
        let destination = scratch.path().join(name);
        copy(&source, &destination, &|| false).unwrap();
        let copied = fs::metadata(destination.join("out.o")).unwrap();
        assert_eq!(copied.modified().unwrap(), hour_ago, "{name}");
        assert_eq!(copied.permissions().mode() & 0o777, 0o444, "{name}");
        assert_eq!(fs::read(destination.join("out.o")).unwrap(), b"x", "{name}");
    }
}
