use std::os::unix::fs::symlink;

use multishell_test_support::scratch::scratch_dir;
use rustix::fs::Mode;
use rustix::shm;
use tempfile::TempDir;

use super::*;

const LIMIT: u64 = 100;
const MARKED: &str = "tty-graphics-protocol-1";

fn keys(text: &str) -> NamedKeys {
    NamedKeys::parse(text.as_bytes()).unwrap()
}

fn folder_holding(name: &str, contents: &[u8]) -> (TempDir, PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join(name);
    fs::write(&path, contents).unwrap();
    (folder, path)
}

fn read_path(keys_text: &str, path: &Path) -> Option<Vec<u8>> {
    let read = read(&keys(keys_text), path.as_os_str().as_bytes(), LIMIT);
    read.map(|contents| contents.bytes)
}

#[test]
fn a_file_is_read_whole_or_from_an_offset_for_a_length_and_is_kept() {
    let (_folder, path) = folder_holding(MARKED, b"0123456789");

    assert_eq!(read_path("t=f", &path).unwrap(), b"0123456789");
    assert_eq!(read_path("t=f,O=4", &path).unwrap(), b"456789");
    assert_eq!(read_path("t=f,O=4,S=3", &path).unwrap(), b"456");
    assert_eq!(read_path("t=f,O=4,S=7", &path), None);
    assert_eq!(read_path("t=f,O=11", &path), None);
    assert!(path.exists());
}

#[test]
fn a_file_over_the_limit_is_not_read_but_a_small_part_of_it_is() {
    let (folder, path) = folder_holding("image", b"");
    let file = File::options().write(true).open(&path).unwrap();
    file.set_len(1 << 40).unwrap();

    assert_eq!(read_path("t=f", &path), None);
    assert_eq!(read_path("t=f,S=101", &path), None);
    assert_eq!(read_path("t=f,S=100", &path).unwrap().len(), 100);
    drop(folder);
}

#[test]
fn a_link_to_a_file_is_followed_and_one_to_a_device_is_not() {
    let (folder, path) = folder_holding("image", b"pixels");
    let to_file = folder.path().join("to-file");
    let to_device = folder.path().join("to-device");
    symlink(&path, &to_file).unwrap();
    symlink("/dev/zero", &to_device).unwrap();

    assert_eq!(read_path("t=f", &to_file).unwrap(), b"pixels");
    assert_eq!(read_path("t=f,S=10", &to_device), None);
}

#[test]
fn a_fifo_a_folder_and_a_device_are_refused_at_once() {
    let folder = tempfile::tempdir().unwrap();
    let fifo = folder.path().join("fifo");
    let made = std::process::Command::new("/usr/bin/mkfifo")
        .arg(&fifo)
        .status()
        .unwrap();
    assert!(made.success());

    for path in [fifo.as_path(), folder.path(), Path::new("/dev/zero")] {
        assert_eq!(read_path("t=f,S=10", path), None, "{path:?}");
    }
}

#[test]
fn a_path_from_no_root_or_with_a_zero_byte_in_it_is_refused() {
    assert_eq!(read_path("t=f", Path::new("Cargo.toml")), None);
    assert_eq!(read(&keys("t=f"), b"/etc/hosts\0", LIMIT), None);
}

#[test]
fn the_systems_own_folders_are_refused_apart_from_linuxs_shared_memory() {
    for path in ["/proc/self/environ", "/sys/kernel", "/dev/fd/0"] {
        assert!(is_of_the_system(Path::new(path)), "{path}");
    }
    assert!(!is_of_the_system(Path::new("/dev/shm/image")));
    assert!(!is_of_the_system(Path::new("/device/image")));
}

#[test]
fn a_temporary_file_is_deleted_once_read_even_where_it_is_too_long() {
    for contents in [&b"pixels"[..], &[0; 101]] {
        let (_folder, path) = folder_holding(MARKED, contents);

        let read = read_path("t=t", &path);

        assert_eq!(read.is_some(), contents.len() < 100);
        assert!(!path.exists());
    }
}

#[test]
fn a_temporary_file_without_kittys_mark_or_outside_a_temporary_folder_is_left_unread() {
    let (_folder, unmarked) = folder_holding("image", b"pixels");
    let (folder, marked) = folder_holding(MARKED, b"pixels");
    let elsewhere = [folder.path().join("temporary")];

    assert_eq!(read_path("t=t", &unmarked), None);
    assert_eq!(read_once(&marked, &keys("t=t"), LIMIT, &elsewhere), None);
    assert!(unmarked.exists() && marked.exists());
}

#[test]
fn a_link_in_a_temporary_folder_does_not_get_the_file_it_leads_to_deleted() {
    let (_outside, kept) = folder_holding("kept", b"pixels");
    let temporary = scratch_dir("images");
    let link = temporary.path().join(MARKED);
    symlink(&kept, &link).unwrap();
    let folders = [temporary.path().to_path_buf()];

    assert_eq!(read_once(&link, &keys("t=t"), LIMIT, &folders), None);
    assert!(kept.exists());
}

fn shared_memory(name: &str, length: u64) {
    let flags = shm::OFlags::CREATE | shm::OFlags::EXCL | shm::OFlags::RDWR;
    let memory = shm::open(name, flags, Mode::RUSR | Mode::WUSR).unwrap();
    rustix::fs::ftruncate(&memory, length).unwrap();
}

fn is_shared_memory(name: &str) -> bool {
    shm::open(name, shm::OFlags::RDONLY, Mode::empty()).is_ok()
}

#[test]
fn shared_memory_is_read_and_then_gone() {
    let name = format!("/ms-{}", std::process::id());
    shared_memory(&name, 3);

    let contents = read(&keys("t=s,f=24,s=1,v=1,S=3"), name.as_bytes(), LIMIT);

    assert_eq!(contents.unwrap().bytes, [0, 0, 0]);
    assert!(!is_shared_memory(&name));
}

#[test]
fn shared_memory_over_the_limit_is_not_read_and_is_gone_too() {
    let name = format!("/ms-long-{}", std::process::id());
    shared_memory(&name, 1 << 20);

    let read = read(&keys("t=s,f=24,s=1,v=1"), name.as_bytes(), LIMIT);

    assert_eq!(read, None);
    assert!(!is_shared_memory(&name));
}

#[test]
fn shared_memory_that_is_not_there_is_refused() {
    assert_eq!(read(&keys("t=s,f=24,s=1,v=1"), b"/ms-none", LIMIT), None);
}
