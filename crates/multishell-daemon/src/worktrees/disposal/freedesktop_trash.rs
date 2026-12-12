//! The home trash of the freedesktop.org Trash specification, which file
//! managers on Linux restore from. A path on another volume is refused.

use std::io::{self, Write};
use std::os::unix::ffi::OsStrExt as _;
use std::path::{Path, PathBuf};

pub(super) fn move_to_home_trash(path: &Path) -> io::Result<()> {
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .filter(|it| !it.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
        .ok_or_else(|| io::Error::other("no home folder for the trash"))?;
    move_into_trash(path, &data_home.join("Trash"), &local_time_now())
}

/// Its info file first, claimed by `create_new` so two removals never share a name.
fn move_into_trash(path: &Path, trash: &Path, deleted_at: &str) -> io::Result<()> {
    let files = trash.join("files");
    let info = trash.join("info");
    std::fs::create_dir_all(&files)?;
    std::fs::create_dir_all(&info)?;
    let base = path
        .file_name()
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?
        .to_owned();
    let mut attempt = 1;
    let (name, info_path, mut record) = loop {
        let mut name = base.clone();
        if attempt > 1 {
            name.push(format!(".{attempt}"));
        }
        attempt += 1;
        if files.join(&name).symlink_metadata().is_ok() {
            continue;
        }
        let mut info_name = name.clone();
        info_name.push(".trashinfo");
        let info_path = info.join(info_name);
        match std::fs::File::create_new(&info_path) {
            Ok(record) => break (name, info_path, record),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    };
    let written = write!(
        record,
        "[Trash Info]\nPath={}\nDeletionDate={deleted_at}\n",
        percent_encoded(path.as_os_str().as_bytes())
    );
    let moved = written.and_then(|()| std::fs::rename(path, files.join(&name)));
    if moved.is_err() {
        let _ = std::fs::remove_file(&info_path);
    }
    moved
}

/// As a URL path: every byte but the unreserved ones and `/` escaped.
fn percent_encoded(path: &[u8]) -> String {
    path.iter()
        .map(|&byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                char::from(byte).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

/// `YYYY-MM-DDThh:mm:ss` in local time, as the specification asks.
fn local_time_now() -> String {
    jiff::Zoned::now().strftime("%Y-%m-%dT%H:%M:%S").to_string()
}

#[cfg(test)]
mod tests {
    use multishell_test_support::scratch::scratch_dir;

    use super::*;

    #[test]
    fn a_trashed_directory_goes_under_files_with_an_info_file_naming_where_it_was() {
        let scratch = scratch_dir("trash");
        let folder = scratch.path().join("my tree");
        std::fs::create_dir(&folder).unwrap();
        let trash = scratch.path().join("Trash");

        move_into_trash(&folder, &trash, "2026-12-11T09:30:00").unwrap();

        assert!(!folder.exists());
        assert!(trash.join("files/my tree").is_dir());
        let info = std::fs::read_to_string(trash.join("info/my tree.trashinfo")).unwrap();
        assert!(info.starts_with("[Trash Info]\n"));
        assert!(info.contains("/my%20tree\n"), "{info}");
        assert!(info.ends_with("DeletionDate=2026-12-11T09:30:00\n"));
    }

    #[test]
    fn a_second_directory_of_the_same_name_takes_the_next_free_one() {
        let scratch = scratch_dir("trash");
        let trash = scratch.path().join("Trash");
        for _ in 0..2 {
            let folder = scratch.path().join("feat");
            std::fs::create_dir(&folder).unwrap();
            move_into_trash(&folder, &trash, "2026-12-11T09:30:00").unwrap();
        }

        assert!(trash.join("files/feat").is_dir());
        assert!(trash.join("files/feat.2").is_dir());
        assert!(trash.join("info/feat.2.trashinfo").is_file());
    }

    #[test]
    fn a_name_whose_files_entry_has_no_info_file_is_passed_over() {
        let scratch = scratch_dir("trash");
        let trash = scratch.path().join("Trash");
        std::fs::create_dir_all(trash.join("files/feat/orphan")).unwrap();
        let folder = scratch.path().join("feat");
        std::fs::create_dir(&folder).unwrap();

        move_into_trash(&folder, &trash, "2026-12-11T09:30:00").unwrap();

        assert!(trash.join("files/feat/orphan").is_dir());
        assert!(trash.join("files/feat.2").is_dir());
        assert!(!trash.join("info/feat.trashinfo").exists());
    }

    #[test]
    fn a_directory_whose_name_is_not_utf8_keeps_its_name_in_the_trash() {
        use std::ffi::OsStr;
        let scratch = scratch_dir("trash");
        let name = OsStr::from_bytes(b"feat-\xff");
        let folder = scratch.path().join(name);
        std::fs::create_dir(&folder).unwrap();
        let trash = scratch.path().join("Trash");

        move_into_trash(&folder, &trash, "2026-12-11T09:30:00").unwrap();

        assert!(trash.join("files").join(name).is_dir());
        let mut info_name = name.to_owned();
        info_name.push(".trashinfo");
        let info = std::fs::read_to_string(trash.join("info").join(info_name)).unwrap();
        assert!(info.contains("/feat-%FF\n"), "{info}");
    }

    #[test]
    fn the_local_time_has_the_specifications_shape() {
        let now = local_time_now();
        assert_eq!(now.len(), 19, "{now}");
        assert_eq!(&now[10..11], "T");
    }
}
