use std::fs::{self, Permissions};
use std::io::{self, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

/// What `open` is asked for, less the umask, as a plain write and Swift's
/// atomic write both made it; a temporary file's own 0600 hid it from others.
const CREATED_FILE_MODE: u32 = 0o666;

/// Writes the whole file or nothing, making its folder first. A link at the
/// end of `path` is replaced, not written through: a caller writing the
/// user's own file passes `on_disk::link_target`, so a dotfiles repo keeps it.
pub(crate) fn write_atomically_creating_directory(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let directory = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(directory)?;
    let mut temporary = tempfile::Builder::new()
        .prefix(".multishell-write-")
        .permissions(Permissions::from_mode(CREATED_FILE_MODE))
        .tempfile_in(directory)?;
    // Swift's atomic write kept a file's own mode, so one made private stays so.
    if let Ok(existing) = fs::metadata(path) {
        temporary
            .as_file()
            .set_permissions(existing.permissions())?;
    }
    temporary.write_all(bytes)?;
    temporary.as_file().sync_all()?;
    temporary.persist(path).map_err(|error| error.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use multishell_test_support::scratch::scratch_dir;

    use super::*;

    #[test]
    fn a_write_makes_its_folder_and_leaves_nothing_else_beside_the_file() {
        let root = scratch_dir("atomic-write");
        let file = root.path().join("a/b/file.json");

        write_atomically_creating_directory(&file, b"{}").unwrap();

        assert_eq!(fs::read(&file).unwrap(), b"{}");
        assert_eq!(fs::read_dir(root.path().join("a/b")).unwrap().count(), 1);
    }

    #[test]
    fn a_link_at_the_path_is_replaced_and_what_it_led_to_is_untouched() {
        let root = scratch_dir("atomic-write-link");
        let mine = root.path().join("mine.json");
        fs::write(&mine, "mine").unwrap();
        let link = root.path().join("link.json");
        symlink(&mine, &link).unwrap();

        write_atomically_creating_directory(&link, b"new").unwrap();

        assert_eq!(fs::read_to_string(&mine).unwrap(), "mine");
        assert!(
            !fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(fs::read_to_string(&link).unwrap(), "new");
    }
}
